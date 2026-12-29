use crate::classifier::RoleClassifier;
use crate::config::{temp_root_dir, AppSettings};
use crate::error::{AppError, AppResult};
use crate::extractor::{extract_archive, install_extracted_dir};
use crate::gamebanana::fetch_mod_files;
use crate::mod_store::{activate_mod, ModMeta};
use crate::proxy::build_http_client;
use chrono::Local;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use walkdir::WalkDir;

pub const MAX_CONCURRENT: usize = 3;
const CHUNK_THREADS: usize = 8;
const MAX_PATCH_ROUNDS: usize = 25;

/// 前端提交下载任务请求
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueDownloadRequest {
    pub mod_id: u64,
    pub mod_name: String,
    pub role_zh: String,
    pub role_en: String,
    pub style: String,
    pub author: String,
    pub likes: u64,
    // 可选：多文件选择弹窗指定具体文件
    pub file_id: Option<u64>,
    pub file_name: Option<String>,
    pub download_url: Option<String>,
    pub file_size: Option<u64>,
}

/// 单个下载任务对外状态快照
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTaskSnapshot {
    pub key: String,
    pub mod_id: u64,
    pub file_id: Option<u64>,
    pub name: String,
    pub file_name: String,
    pub state: String, // "queued" | "downloading" | "done" | "failed" | "cancelled"
    pub progress: f64,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub message: String,
    pub error: String,
    pub installed_folder: String,
}

/// 临时目录占用摘要
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TempUsageInfo {
    pub total_bytes: u64,
    pub cleanable_bytes: u64,
    pub active_part_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModInstalledEvent {
    pub task_key: String,
    pub mod_name: String,
    pub installed_folder: String,
    pub message: String,
}

struct TaskRecord {
    snapshot: DownloadTaskSnapshot,
    req: EnqueueDownloadRequest,
    cancel_flag: Arc<AtomicBool>,
}

/// 全局下载队列调度器（支持并发限制、8线程分片续传、安全清理与实时事件推送）
pub struct DownloadManager {
    tasks: Arc<Mutex<Vec<TaskRecord>>>,
}

impl Default for DownloadManager {
    fn default() -> Self {
        Self {
            tasks: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl DownloadManager {
    pub fn list_tasks(&self) -> Vec<DownloadTaskSnapshot> {
        self.tasks
            .lock()
            .unwrap()
            .iter()
            .map(|t| t.snapshot.clone())
            .collect()
    }

    pub fn active_part_dir_names(&self) -> HashSet<String> {
        let mut set = HashSet::new();
        for t in self.tasks.lock().unwrap().iter() {
            if t.snapshot.state == "downloading" || t.snapshot.state == "queued" {
                set.insert(part_dir_name(t.snapshot.mod_id, t.snapshot.file_id));
            }
        }
        set
    }

    pub fn enqueue(
        &self,
        req: EnqueueDownloadRequest,
        app: AppHandle,
        settings: AppSettings,
        proxy_url: Option<String>,
        classifier: RoleClassifier,
    ) -> AppResult<DownloadTaskSnapshot> {
        let snap = {
            let mut guard = self.tasks.lock().unwrap();
            if guard.iter().any(|t| {
                t.snapshot.mod_id == req.mod_id
                    && t.snapshot.file_id == req.file_id
                    && (t.snapshot.state == "queued" || t.snapshot.state == "downloading")
            }) {
                return Err(AppError::Message(format!(
                    "「{}」已在下载队列中",
                    req.mod_name
                )));
            }

            let key = uuid::Uuid::new_v4().to_string()[..8].to_string();
            let snapshot = DownloadTaskSnapshot {
                key,
                mod_id: req.mod_id,
                file_id: req.file_id,
                name: req.mod_name.clone(),
                file_name: req.file_name.clone().unwrap_or_default(),
                state: "queued".to_string(),
                progress: 0.0,
                downloaded_bytes: 0,
                total_bytes: req.file_size.unwrap_or(0),
                speed_bps: 0,
                message: "排队等待中…".to_string(),
                error: String::new(),
                installed_folder: String::new(),
            };
            let ret = snapshot.clone();
            guard.push(TaskRecord {
                snapshot,
                req,
                cancel_flag: Arc::new(AtomicBool::new(false)),
            });
            ret
        };

        self.emit_update(&app);
        self.schedule_pending(app, settings, proxy_url, classifier);
        Ok(snap)
    }

    pub fn cancel_task(&self, key: &str, app: &AppHandle) {
        {
            let mut guard = self.tasks.lock().unwrap();
            if let Some(t) = guard.iter_mut().find(|x| x.snapshot.key == key) {
                if t.snapshot.state == "downloading" || t.snapshot.state == "queued" {
                    t.cancel_flag.store(true, Ordering::SeqCst);
                    t.snapshot.state = "cancelled".to_string();
                    t.snapshot.speed_bps = 0;
                    t.snapshot.message = "用户已取消（已下分片保留以备续传）".to_string();
                }
            }
        }
        self.emit_update(app);
    }

    pub fn clear_finished(&self, app: &AppHandle) {
        {
            let mut guard = self.tasks.lock().unwrap();
            guard.retain(|t| t.snapshot.state == "downloading" || t.snapshot.state == "queued");
        }
        self.emit_update(app);
    }

    pub fn clear_all(&self, app: &AppHandle) {
        {
            let mut guard = self.tasks.lock().unwrap();
            for t in guard.iter_mut() {
                t.cancel_flag.store(true, Ordering::SeqCst);
            }
            guard.clear();
        }
        self.emit_update(app);
    }

    pub fn cancel_all_on_exit(&self) {
        let guard = self.tasks.lock().unwrap();
        for t in guard.iter() {
            t.cancel_flag.store(true, Ordering::SeqCst);
        }
    }

    fn emit_update(&self, app: &AppHandle) {
        let list = self.list_tasks();
        let _ = app.emit("download-queue-updated", list);
    }

    pub fn schedule_pending(
        &self,
        app: AppHandle,
        settings: AppSettings,
        proxy_url: Option<String>,
        classifier: RoleClassifier,
    ) {
        let to_start: Vec<(String, EnqueueDownloadRequest, Arc<AtomicBool>)> = {
            let mut guard = self.tasks.lock().unwrap();
            let mut running = guard
                .iter()
                .filter(|t| t.snapshot.state == "downloading")
                .count();
            let mut batch = Vec::new();

            for t in guard.iter_mut() {
                if running >= MAX_CONCURRENT {
                    break;
                }
                if t.snapshot.state == "queued" {
                    t.snapshot.state = "downloading".to_string();
                    t.snapshot.message = "准备启动下载…".to_string();
                    running += 1;
                    batch.push((t.snapshot.key.clone(), t.req.clone(), t.cancel_flag.clone()));
                }
            }
            batch
        };

        if !to_start.is_empty() {
            self.emit_update(&app);
        }

        for (key, req, cancel_flag) in to_start {
            let tasks_arc = self.tasks.clone();
            let app_c = app.clone();
            let settings_c = settings.clone();
            let proxy_c = proxy_url.clone();
            let classifier_c = classifier.clone();

            tauri::async_runtime::spawn(async move {
                let res = run_single_download(
                    &key,
                    &req,
                    &tasks_arc,
                    &cancel_flag,
                    &app_c,
                    &settings_c,
                    proxy_c.as_deref(),
                    &classifier_c,
                )
                .await;

                match res {
                    Ok((folder, msg)) => {
                        {
                            let mut guard = tasks_arc.lock().unwrap();
                            if let Some(t) = guard.iter_mut().find(|x| x.snapshot.key == key) {
                                if !cancel_flag.load(Ordering::SeqCst) {
                                    t.snapshot.state = "done".to_string();
                                    t.snapshot.progress = 100.0;
                                    t.snapshot.speed_bps = 0;
                                    t.snapshot.installed_folder = folder.clone();
                                    t.snapshot.message = msg.clone();
                                }
                            }
                        }
                        let _ = app_c.emit(
                            "mod-installed",
                            ModInstalledEvent {
                                task_key: key.clone(),
                                mod_name: req.mod_name.clone(),
                                installed_folder: folder,
                                message: msg,
                            },
                        );
                    }
                    Err(e) => {
                        let cancelled = cancel_flag.load(Ordering::SeqCst);
                        let mut guard = tasks_arc.lock().unwrap();
                        if let Some(t) = guard.iter_mut().find(|x| x.snapshot.key == key) {
                            t.snapshot.speed_bps = 0;
                            if cancelled {
                                t.snapshot.state = "cancelled".to_string();
                                t.snapshot.message = "已取消".to_string();
                            } else {
                                t.snapshot.state = "failed".to_string();
                                t.snapshot.error = e.to_string();
                                t.snapshot.message = format!("失败：{}", e);
                            }
                        }
                    }
                }

                // 推送更新并尝试拉起队列中的下一个等待任务
                let snapshot_list: Vec<DownloadTaskSnapshot> = tasks_arc
                    .lock()
                    .unwrap()
                    .iter()
                    .map(|t| t.snapshot.clone())
                    .collect();
                let _ = app_c.emit("download-queue-updated", snapshot_list);

                let mgr = DownloadManager {
                    tasks: tasks_arc.clone(),
                };
                mgr.schedule_pending(app_c, settings_c, proxy_c, classifier_c);
            });
        }
    }

    pub fn get_temp_usage(&self) -> TempUsageInfo {
        let root = temp_root_dir();
        let active = self.active_part_dir_names();
        let mut total = 0u64;
        let mut cleanable = 0u64;

        if let Ok(rd) = fs::read_dir(&root) {
            for entry in rd.flatten() {
                let sz = item_disk_size(&entry.path());
                total += sz;
                let name = entry.file_name().to_string_lossy().to_string();
                if !active.contains(&name) {
                    cleanable += sz;
                }
            }
        }

        TempUsageInfo {
            total_bytes: total,
            cleanable_bytes: cleanable,
            active_part_count: active.len(),
        }
    }

    pub fn clear_temp_files(&self) -> (u64, u64) {
        let root = temp_root_dir();
        let active = self.active_part_dir_names();
        let mut freed = 0u64;

        if let Ok(rd) = fs::read_dir(&root) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if active.contains(&name) {
                    continue;
                }
                let p = entry.path();
                let sz = item_disk_size(&p);
                let ok = if p.is_dir() {
                    fs::remove_dir_all(&p).is_ok()
                } else {
                    fs::remove_file(&p).is_ok()
                };
                if ok {
                    freed += sz;
                }
            }
        }
        let remain = self.get_temp_usage().total_bytes;
        (freed, remain)
    }
}

fn part_dir_name(mod_id: u64, file_id: Option<u64>) -> String {
    match file_id {
        Some(fid) if fid > 0 => format!("parts_{mod_id}_{fid}"),
        _ => format!("parts_{mod_id}"),
    }
}

fn item_disk_size(path: &Path) -> u64 {
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    WalkDir::new(path)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
        .sum()
}

fn update_task_ui(
    tasks: &Arc<Mutex<Vec<TaskRecord>>>,
    key: &str,
    app: &AppHandle,
    f: impl FnOnce(&mut DownloadTaskSnapshot),
) {
    let list = {
        let mut guard = tasks.lock().unwrap();
        if let Some(t) = guard.iter_mut().find(|x| x.snapshot.key == key) {
            f(&mut t.snapshot);
        }
        guard.iter().map(|t| t.snapshot.clone()).collect::<Vec<_>>()
    };
    let _ = app.emit("download-queue-updated", list);
}

fn check_cancelled(flag: &AtomicBool) -> AppResult<()> {
    if flag.load(Ordering::SeqCst) {
        Err(AppError::Message("已取消".into()))
    } else {
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_single_download(
    key: &str,
    req: &EnqueueDownloadRequest,
    tasks: &Arc<Mutex<Vec<TaskRecord>>>,
    cancel_flag: &Arc<AtomicBool>,
    app: &AppHandle,
    settings: &AppSettings,
    proxy_url: Option<&str>,
    classifier: &RoleClassifier,
) -> AppResult<(String, String)> {
    check_cancelled(cancel_flag)?;

    // 1) 获取目标下载文件信息（多文件已指定则直接用，否则拉取 ProfilePage 默认首文件）
    let (dl_url, file_name, mut total_size) =
        if let (Some(u), Some(fnm)) = (&req.download_url, &req.file_name) {
            (u.clone(), fnm.clone(), req.file_size.unwrap_or(0))
        } else {
            update_task_ui(tasks, key, app, |s| {
                s.message = "获取 Mod 文件信息…".into();
                s.progress = 2.0;
            });
            let info = fetch_mod_files(req.mod_id, proxy_url).await?;
            let first = info
                .files
                .into_iter()
                .next()
                .ok_or_else(|| AppError::Message("该 Mod 没有可下载的文件".into()))?;
            (first.download_url, first.file_name, first.file_size)
        };

    check_cancelled(cancel_flag)?;
    update_task_ui(tasks, key, app, |s| {
        s.file_name = file_name.clone();
        s.message = "解析真实下载地址…".into();
        s.progress = 4.0;
    });

    // 2) 解析重定向地址与精确 Content-Length（若 CDN 拒绝 HEAD 则优雅回退到 ProfilePage 给出的大小）
    let head_client = build_http_client(proxy_url, 45)?;
    let (final_url, supports_range) = match head_client.head(&dl_url).send().await {
        Ok(head_resp) if head_resp.status().is_success() => {
            let final_u = head_resp.url().to_string();
            if let Some(cl) = head_resp
                .headers()
                .get(reqwest::header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
            {
                if cl > 0 {
                    total_size = cl;
                }
            }
            let sr = head_resp
                .headers()
                .get(reqwest::header::ACCEPT_RANGES)
                .and_then(|v| v.to_str().ok())
                .map(|s| !s.eq_ignore_ascii_case("none"))
                .unwrap_or(true);
            (final_u, sr)
        }
        _ => (dl_url.clone(), true),
    };
    if total_size == 0 {
        return Err(AppError::Message("无法获取远程文件大小".into()));
    }

    update_task_ui(tasks, key, app, |s| {
        s.total_bytes = total_size;
    });

    // 3) 规划 8 线程分片区间（保留未完成分片支持断点续传）
    let temp_root = temp_root_dir();
    let part_dir = temp_root.join(part_dir_name(req.mod_id, req.file_id));
    fs::create_dir_all(&part_dir)?;

    let threads = if supports_range && total_size >= 512 * 1024 {
        CHUNK_THREADS
    } else {
        1
    };
    let chunk = total_size.div_ceil(threads as u64);

    #[derive(Clone)]
    struct RangeSpec {
        index: usize,
        start: u64,
        end: u64,
        path: PathBuf,
    }

    let mut ranges = Vec::new();
    let mut initial_got = 0u64;
    for i in 0..threads {
        let s = (i as u64) * chunk;
        if s >= total_size {
            break;
        }
        let e = (((i as u64) + 1) * chunk - 1).min(total_size - 1);
        let p = part_dir.join(format!("part_{i:03}"));
        let expect = e - s + 1;
        let existing = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        if existing > expect {
            let _ = fs::remove_file(&p);
        } else {
            initial_got += existing;
        }
        ranges.push(RangeSpec {
            index: i,
            start: s,
            end: e,
            path: p,
        });
    }

    let downloaded_counter = Arc::new(AtomicU64::new(initial_got));
    if initial_got > 0 {
        update_task_ui(tasks, key, app, |s| {
            s.downloaded_bytes = initial_got;
            s.progress = 5.0 + 80.0 * (initial_got as f64 / total_size as f64);
            s.message = format!(
                "检测到断点，已复用 {:.1} MB…",
                initial_got as f64 / (1024.0 * 1024.0)
            );
        });
    }

    // 4) 进度/速度汇报后台协程（每 300ms 刷新一次前端，替代旧版 400ms 重绘）
    let reporter_done = Arc::new(AtomicBool::new(false));
    let rep_done_c = reporter_done.clone();
    let rep_counter = downloaded_counter.clone();
    let rep_tasks = tasks.clone();
    let rep_key = key.to_string();
    let rep_app = app.clone();
    let rep_cancel = cancel_flag.clone();
    let rep_handle = tokio::spawn(async move {
        let mut last_bytes = rep_counter.load(Ordering::Relaxed);
        let mut last_tick = Instant::now();
        while !rep_done_c.load(Ordering::Relaxed) && !rep_cancel.load(Ordering::Relaxed) {
            tokio::time::sleep(Duration::from_millis(320)).await;
            let now_bytes = rep_counter.load(Ordering::Relaxed).min(total_size);
            let elapsed = last_tick.elapsed().as_secs_f64().max(0.05);
            let speed = ((now_bytes.saturating_sub(last_bytes)) as f64 / elapsed) as u64;
            last_bytes = now_bytes;
            last_tick = Instant::now();

            let pct = 5.0 + 82.0 * (now_bytes as f64 / total_size as f64);
            let mb_got = now_bytes as f64 / (1024.0 * 1024.0);
            let mb_tot = total_size as f64 / (1024.0 * 1024.0);
            let speed_kb = speed as f64 / 1024.0;
            let speed_str = if speed_kb >= 1024.0 {
                format!("{:.2} MB/s", speed_kb / 1024.0)
            } else {
                format!("{:.0} KB/s", speed_kb)
            };

            update_task_ui(&rep_tasks, &rep_key, &rep_app, |s| {
                if s.state == "downloading" {
                    s.downloaded_bytes = now_bytes;
                    s.progress = pct.min(88.0);
                    s.speed_bps = speed;
                    s.message = format!("下载中 {mb_got:.1} / {mb_tot:.1} MB · {speed_str}");
                }
            });
        }
    });

    // 5) 并发分片下载 + 最多 25 轮残片补齐（应对 GameBanana 单连接 ~6MB 静默断流）
    let dl_client = build_http_client(proxy_url, 180)?;
    for round in 0..=MAX_PATCH_ROUNDS {
        check_cancelled(cancel_flag)?;
        let pending: Vec<(RangeSpec, u64)> = ranges
            .iter()
            .filter_map(|r| {
                let expect = r.end - r.start + 1;
                let got = fs::metadata(&r.path).map(|m| m.len()).unwrap_or(0);
                if got < expect {
                    Some((r.clone(), got))
                } else {
                    None
                }
            })
            .collect();

        if pending.is_empty() {
            break;
        }
        if round > 0 {
            let cnt = pending.len();
            update_task_ui(tasks, key, app, |s| {
                s.message = format!("自动断点续传补齐第 {round} 轮（剩余 {cnt} 个分片）…");
            });
        }

        let mut joins = Vec::new();
        for (spec, got) in pending {
            let c = dl_client.clone();
            let u = final_url.clone();
            let counter = downloaded_counter.clone();
            let cancel = cancel_flag.clone();
            joins.push(tokio::spawn(async move {
                download_chunk_segment(&c, &u, &spec.path, spec.start + got, spec.end, &counter, &cancel).await
            }));
        }
        for j in joins {
            let _ = j.await;
        }
    }

    reporter_done.store(true, Ordering::Relaxed);
    let _ = rep_handle.await;
    check_cancelled(cancel_flag)?;

    // 6) 校验分片完整性
    for r in &ranges {
        let expect = r.end - r.start + 1;
        let got = fs::metadata(&r.path).map(|m| m.len()).unwrap_or(0);
        if got != expect {
            return Err(AppError::Message(format!(
                "分片 {} 不完整（{got}/{expect} 字节），请检查网络或切换代理节点后重试",
                r.index
            )));
        }
    }

    // 7) 合并分片 -> 解压 -> 安装 -> 写入元数据
    update_task_ui(tasks, key, app, |s| {
        s.progress = 89.0;
        s.speed_bps = 0;
        s.message = "合并分片文件…".into();
    });

    let safe_file_name = file_name.replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");
    let archive_path = temp_root.join(format!("{}_{}", key, safe_file_name));
    {
        let mut out_file = File::create(&archive_path)?;
        for r in &ranges {
            let mut in_file = File::open(&r.path)?;
            io::copy(&mut in_file, &mut out_file)?;
        }
    }

    update_task_ui(tasks, key, app, |s| {
        s.progress = 92.0;
        s.message = "正在解压压缩包…".into();
    });

    let extract_dir = temp_root.join(format!("extract_{}_{}", req.mod_id, key));
    let archive_c = archive_path.clone();
    let extract_c = extract_dir.clone();
    let extractor_exe = settings.extractor_exe.clone();
    tokio::task::spawn_blocking(move || extract_archive(&archive_c, &extract_c, &extractor_exe))
        .await
        .map_err(|e| AppError::Message(e.to_string()))??;

    update_task_ui(tasks, key, app, |s| {
        s.progress = 96.0;
        s.message = "正在安装到 Mods 目录…".into();
    });

    let meta = ModMeta {
        mod_id: Some(serde_json::Value::Number(req.mod_id.into())),
        name: Some(req.mod_name.clone()),
        role: Some(req.role_zh.clone()),
        role_en: Some(req.role_en.clone()),
        style: Some(req.style.clone()),
        author: Some(req.author.clone()),
        likes: Some(serde_json::Value::Number(req.likes.into())),
        installed_at: Some(Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()),
        source_type: Some("gamebanana".into()),
        source_label: Some("GameBanana".into()),
        source_url: Some(format!("https://gamebanana.com/mods/{}", req.mod_id)),
    };

    let mods_path = PathBuf::from(&settings.mods_path);
    let mod_name_c = req.mod_name.clone();
    let extract_c2 = extract_dir.clone();
    let installed_folder = tokio::task::spawn_blocking(move || {
        install_extracted_dir(&extract_c2, &mod_name_c, &mods_path, Some(&meta))
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))??;

    // 清理临时文件
    let _ = fs::remove_file(&archive_path);
    let _ = fs::remove_dir_all(&part_dir);
    let _ = fs::remove_dir_all(&extract_dir);

    // 8) 下载完成后可选自动独占生效
    let mut final_msg = format!("安装完成：{installed_folder}");
    if settings.auto_activate_on_install {
        let mods_path_s = settings.mods_path.clone();
        let folder_c = installed_folder.clone();
        let single = settings.single_per_role;
        let cls = classifier.clone();
        if let Ok(Ok((_, act_msg))) =
            tokio::task::spawn_blocking(move || activate_mod(&mods_path_s, &folder_c, single, &cls))
                .await
        {
            final_msg = format!("已下载并生效：{act_msg}");
        }
    }

    Ok((installed_folder, final_msg))
}

/// 下载单个分片区间并追加写入对应 part 文件
async fn download_chunk_segment(
    client: &reqwest::Client,
    url: &str,
    part_path: &Path,
    from: u64,
    to: u64,
    counter: &AtomicU64,
    cancel: &AtomicBool,
) -> AppResult<()> {
    if from > to || cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    let resp = client
        .get(url)
        .header(reqwest::header::RANGE, format!("bytes={from}-{to}"))
        .send()
        .await?;

    if !resp.status().is_success() {
        return Err(AppError::Message(format!("HTTP {}", resp.status())));
    }

    // 若服务端无视 Range 返回了 200 全量内容，仅在从头写时允许覆写
    let mut file = if resp.status() == reqwest::StatusCode::PARTIAL_CONTENT {
        OpenOptions::new().create(true).append(true).open(part_path)?
    } else if from == 0 {
        File::create(part_path)?
    } else {
        return Err(AppError::Message("服务端拒绝 Range 续传请求".into()));
    };

    let mut remain = to - from + 1;
    let mut stream = resp.bytes_stream();
    while let Some(item) = tokio::time::timeout(Duration::from_secs(25), stream.next())
        .await
        .ok()
        .flatten()
    {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let chunk = item?;
        let take = (chunk.len() as u64).min(remain) as usize;
        if take > 0 {
            file.write_all(&chunk[..take])?;
            counter.fetch_add(take as u64, Ordering::Relaxed);
            remain -= take as u64;
        }
        if remain == 0 {
            break;
        }
    }
    file.flush()?;
    Ok(())
}

/// 仅供外部引用，避免未用警告
#[allow(dead_code)]
pub fn _dummy_map_ref(_: &HashMap<String, String>) {}
