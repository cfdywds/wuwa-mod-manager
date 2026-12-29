pub mod classifier;
pub mod config;
pub mod downloader;
pub mod error;
pub mod extractor;
pub mod gamebanana;
pub mod hotkeys;
pub mod launcher;
pub mod mod_store;
pub mod preview;
pub mod proxy;

use crate::classifier::{builtin_char_zh, RoleClassifier, RoleOption};
use crate::config::{load_settings, save_settings, AppSettings, CustomRoleEntry, ModPreset};
use crate::downloader::{
    DownloadManager, DownloadTaskSnapshot, EnqueueDownloadRequest, TempUsageInfo,
};
use crate::error::{AppError, AppResult};
use crate::gamebanana::{
    fetch_mod_files, fetch_mods_by_role, fetch_subfeed_pages, sync_online_categories, MarketMod,
    ModFileListResult, OnlineRoleCategory,
};
use crate::hotkeys::{build_hotkey_overview, update_mod_hotkey, HotkeyOverview};
use crate::launcher::launch_game_with_watch;
use crate::mod_store::{
    activate_mod, apply_preset, build_installed_lookup, disable_mod, import_local_archive,
    match_installed_folder, resolve_all_conflicts, scan_installed_mods, uninstall_mod,
    update_mod_metadata, InstalledSnapshot,
};
use crate::preview::{fetch_market_thumbnail, fetch_mod_previews_online};
use crate::proxy::{
    auto_detect_local_proxy, find_local_clash_controller, get_dedicated_real_node,
    list_subscription_profiles, normalize_proxy_address, query_exit_nodes,
    read_system_proxy, switch_exit_node, test_tcp_port, ExitNodeInfo, ProxyManager,
    ProxyStatus, SubscriptionProfile, DL_PROXY_PORT,
};
use chrono::Local;
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};

/// 应用全局共享状态
pub struct AppState {
    pub settings: Mutex<AppSettings>,
    pub online_roles: Mutex<Vec<String>>,
    pub online_categories: Mutex<HashMap<String, OnlineRoleCategory>>,
    pub classifier: Mutex<RoleClassifier>,
    pub proxy: Mutex<ProxyManager>,
    pub downloader: DownloadManager,
    pub launching: Arc<AtomicBool>,
}

impl Default for AppState {
    fn default() -> Self {
        let settings = load_settings();
        let classifier = RoleClassifier::build(&[], &settings.custom_roles);
        let mut pm = ProxyManager::default();
        pm.dl_proxy_sub = settings.dl_proxy_sub.clone();
        Self {
            settings: Mutex::new(settings),
            online_roles: Mutex::new(Vec::new()),
            online_categories: Mutex::new(HashMap::new()),
            classifier: Mutex::new(classifier),
            proxy: Mutex::new(pm),
            downloader: DownloadManager::default(),
            launching: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl AppState {
    fn rebuild_classifier(&self) -> RoleClassifier {
        let online = self.online_roles.lock().unwrap().clone();
        let custom = self.settings.lock().unwrap().custom_roles.clone();
        let next = RoleClassifier::build(&online, &custom);
        *self.classifier.lock().unwrap() = next.clone();
        next
    }

    fn enrich_role_options(&self, mut opts: Vec<RoleOption>) -> Vec<RoleOption> {
        let cats = self.online_categories.lock().unwrap();
        for o in &mut opts {
            if let Some(c) = cats.get(&o.en.to_lowercase()) {
                o.online_count = Some(c.item_count);
            }
        }
        opts
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModActionResult {
    pub snapshot: InstalledSnapshot,
    pub new_raw_name: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleSyncResult {
    pub online_count: usize,
    pub total_count: usize,
    pub newly_discovered: Vec<String>,
    pub options: Vec<RoleOption>,
    pub settings: AppSettings,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub snapshot: InstalledSnapshot,
    pub imported: Vec<String>,
    pub failed: Vec<String>,
    pub message: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearTempResult {
    pub freed_bytes: u64,
    pub remain_bytes: u64,
}

// ===================== 辅助函数 =====================

fn build_proxy_status_sync(
    settings: &AppSettings,
    pm: &ProxyManager,
    current_node: String,
    active_group: String,
    local_api_ready: bool,
) -> ProxyStatus {
    let dl_addr = format!("127.0.0.1:{DL_PROXY_PORT}");
    let is_dedicated_resolved = pm.resolved == dl_addr && settings.proxy_mode == "sub";
    let is_fallback =
        settings.proxy_mode == "sub" && !pm.resolved.is_empty() && !is_dedicated_resolved;
    let system_proxy = read_system_proxy();

    let label = if !pm.resolved.is_empty() {
        if is_dedicated_resolved {
            let nm = if pm.dl_proxy_name.is_empty() {
                dl_addr.clone()
            } else {
                pm.dl_proxy_name.clone()
            };
            if current_node.is_empty() {
                format!("独立订阅 {nm}")
            } else {
                format!("独立订阅 {nm} · {current_node}")
            }
        } else if is_fallback {
            if current_node.is_empty() {
                format!("回退本机代理 {}", pm.resolved)
            } else {
                format!("回退本机代理 {} · {current_node}", pm.resolved)
            }
        } else if current_node.is_empty() {
            format!("本机代理 {}", pm.resolved)
        } else {
            format!("本机代理 {} · {current_node}", pm.resolved)
        }
    } else {
        match settings.proxy_mode.as_str() {
            "off" => "直连（已手动关闭代理）".into(),
            "manual" => "直连（手动代理地址不可达）".into(),
            "sub" => match pm.dl_proxy_state.as_str() {
                "starting" => "独立订阅启动中…".into(),
                "failed" => "直连（独立订阅未就绪且未发现本机代理）".into(),
                _ => "直连（未选择订阅且未发现本机代理）".into(),
            },
            _ => "直连（未检测到本机活跃代理）".into(),
        }
    };

    let can_pick_node = if settings.proxy_mode == "sub" && is_dedicated_resolved {
        pm.dl_proxy_state == "ready"
    } else {
        local_api_ready
    };

    let has_sub_profiles = !settings.sub_profiles_dir.trim().is_empty()
        && Path::new(settings.sub_profiles_dir.trim()).exists();
    let mihomo_available = !settings.mihomo_exe.trim().is_empty()
        && Path::new(settings.mihomo_exe.trim()).exists();

    ProxyStatus {
        mode: settings.proxy_mode.clone(),
        resolved: pm.resolved.clone(),
        label,
        is_fallback,
        system_proxy,
        active_group,
        dl_proxy_state: pm.dl_proxy_state.clone(),
        dl_proxy_name: pm.dl_proxy_name.clone(),
        dl_proxy_sub: pm.dl_proxy_sub.clone(),
        current_node,
        can_pick_node,
        has_sub_profiles,
        mihomo_available,
    }
}

async fn resolve_proxy_internal(state: &AppState) -> ProxyStatus {
    let settings = state.settings.lock().unwrap().clone();
    let mode = settings.proxy_mode.clone();

    let resolved = match mode.as_str() {
        "off" => String::new(),
        "manual" => {
            let norm = normalize_proxy_address(&settings.proxy_manual);
            if !norm.is_empty() && test_tcp_port(&norm, 600).await {
                norm
            } else {
                String::new()
            }
        }
        "sub" => {
            let dl_addr = format!("127.0.0.1:{DL_PROXY_PORT}");
            let is_ready = {
                let mut pm = state.proxy.lock().unwrap();
                pm.is_dedicated_alive() && pm.dl_proxy_state == "ready"
            };
            if is_ready && test_tcp_port(&dl_addr, 300).await {
                dl_addr
            } else {
                auto_detect_local_proxy().await
            }
        }
        _ => auto_detect_local_proxy().await,
    };

    {
        let mut pm = state.proxy.lock().unwrap();
        pm.resolved = resolved;
    }

    build_full_proxy_status(state).await
}

async fn build_full_proxy_status(state: &AppState) -> ProxyStatus {
    let settings = state.settings.lock().unwrap().clone();
    let (dl_ready, dl_addr_matched) = {
        let pm = state.proxy.lock().unwrap();
        (
            pm.dl_proxy_state == "ready",
            pm.resolved == format!("127.0.0.1:{DL_PROXY_PORT}"),
        )
    };

    let (current_node, active_group, local_api_ready) =
        if settings.proxy_mode == "sub" && dl_ready && dl_addr_matched {
            (get_dedicated_real_node().await, "DL".to_string(), false)
        } else if let Some(ctl) = find_local_clash_controller().await {
            (ctl.real_node, ctl.primary_group, true)
        } else {
            (String::new(), String::new(), false)
        };

    let pm = state.proxy.lock().unwrap();
    build_proxy_status_sync(
        &settings,
        &pm,
        current_node,
        active_group,
        local_api_ready,
    )
}

fn annotate_market_installed(items: &mut [MarketMod], state: &AppState) {
    let mods_path = state.settings.lock().unwrap().mods_path.clone();
    let cls = state.classifier.lock().unwrap().clone();
    let snap = scan_installed_mods(&mods_path, &cls);
    let (by_id, by_norm) = build_installed_lookup(&snap);
    for m in items.iter_mut() {
        m.installed_folder = match_installed_folder(m.id, &m.name, &by_id, &by_norm);
    }
}

/// 将新发现的角色自动持久化到 settings.custom_roles
fn persist_discovered_roles(
    state: &AppState,
    candidates: &[(String, String)],
    source: &str,
) -> Vec<String> {
    if candidates.is_empty() {
        return Vec::new();
    }
    let builtin = builtin_char_zh();
    let mut newly = Vec::new();
    let now = Local::now().format("%Y-%m-%d").to_string();

    let mut settings = state.settings.lock().unwrap().clone();
    for (en, zh) in candidates {
        let trimmed = en.trim();
        if trimmed.is_empty() {
            continue;
        }
        let in_builtin = builtin.keys().any(|k| k.eq_ignore_ascii_case(trimmed));
        let in_custom = settings
            .custom_roles
            .iter()
            .any(|c| c.en.eq_ignore_ascii_case(trimmed));
        if !in_builtin && !in_custom {
            settings.custom_roles.push(CustomRoleEntry {
                en: trimmed.to_string(),
                zh: zh.trim().to_string(),
                aliases: Vec::new(),
                source: source.to_string(),
                discovered_at: now.clone(),
            });
            newly.push(trimmed.to_string());
        }
    }

    if !newly.is_empty() {
        let _ = save_settings(&settings);
        *state.settings.lock().unwrap() = settings;
        state.rebuild_classifier();
    }
    newly
}

// ===================== Tauri Commands =====================

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.settings.lock().unwrap().clone()
}

#[tauri::command]
fn update_settings(settings: AppSettings, state: State<'_, AppState>) -> AppResult<AppSettings> {
    save_settings(&settings)?;
    *state.settings.lock().unwrap() = settings.clone();
    state.rebuild_classifier();
    Ok(settings)
}

#[tauri::command]
fn get_role_options(state: State<'_, AppState>) -> Vec<RoleOption> {
    let opts = state.classifier.lock().unwrap().list_options();
    state.enrich_role_options(opts)
}

/// 同步线上 GameBanana Skins 角色分类，缓存精确分类 ID 并将新发现角色自动持久化到本地
#[tauri::command]
async fn sync_online_roles(state: State<'_, AppState>) -> AppResult<RoleSyncResult> {
    let proxy_opt = state.proxy.lock().unwrap().resolved_option();
    let cats = sync_online_categories(proxy_opt.as_deref())
        .await
        .unwrap_or_default();
    let online_count = cats.len();

    let mut names = Vec::new();
    let mut pairs = Vec::new();
    {
        let mut cat_map = state.online_categories.lock().unwrap();
        for c in &cats {
            names.push(c.name.clone());
            pairs.push((c.name.clone(), String::new()));
            cat_map.insert(c.name.to_lowercase(), c.clone());
        }
    }

    let newly_discovered = persist_discovered_roles(&state, &pairs, "gamebanana");

    if !names.is_empty() {
        *state.online_roles.lock().unwrap() = names;
    }
    let cls = state.rebuild_classifier();
    let options = state.enrich_role_options(cls.list_options());
    let settings = state.settings.lock().unwrap().clone();

    Ok(RoleSyncResult {
        online_count,
        total_count: options.len(),
        newly_discovered,
        options,
        settings,
    })
}

/// 新增或编辑自定义/自发现角色的中文译名与识别别名
#[tauri::command]
fn upsert_custom_role_cmd(
    en: String,
    zh: String,
    aliases: Vec<String>,
    state: State<'_, AppState>,
) -> AppResult<(AppSettings, Vec<RoleOption>)> {
    let en_trim = en.trim();
    if en_trim.is_empty() {
        return Err(AppError::Message("角色英文标识不能为空".into()));
    }
    let clean_aliases: Vec<String> = aliases
        .into_iter()
        .map(|a| a.trim().to_string())
        .filter(|a| !a.is_empty())
        .collect();

    let mut settings = state.settings.lock().unwrap().clone();
    if let Some(existing) = settings
        .custom_roles
        .iter_mut()
        .find(|r| r.en.eq_ignore_ascii_case(en_trim))
    {
        existing.zh = zh.trim().to_string();
        existing.aliases = clean_aliases;
    } else {
        settings.custom_roles.push(CustomRoleEntry {
            en: en_trim.to_string(),
            zh: zh.trim().to_string(),
            aliases: clean_aliases,
            source: "user".to_string(),
            discovered_at: Local::now().format("%Y-%m-%d").to_string(),
        });
    }
    save_settings(&settings)?;
    *state.settings.lock().unwrap() = settings.clone();
    let cls = state.rebuild_classifier();
    Ok((settings, cls.list_options()))
}

#[tauri::command]
fn delete_custom_role_cmd(
    en: String,
    state: State<'_, AppState>,
) -> AppResult<(AppSettings, Vec<RoleOption>)> {
    let mut settings = state.settings.lock().unwrap().clone();
    settings
        .custom_roles
        .retain(|r| !r.en.eq_ignore_ascii_case(en.trim()));
    save_settings(&settings)?;
    *state.settings.lock().unwrap() = settings.clone();
    let cls = state.rebuild_classifier();
    Ok((settings, cls.list_options()))
}

#[tauri::command]
async fn scan_installed(state: State<'_, AppState>) -> AppResult<InstalledSnapshot> {
    let mods_path = state.settings.lock().unwrap().mods_path.clone();
    let cls = state.classifier.lock().unwrap().clone();
    let snap = tokio::task::spawn_blocking(move || scan_installed_mods(&mods_path, &cls))
        .await
        .map_err(|e| AppError::Message(e.to_string()))?;

    // 将本地 Mod 元数据里出现的新角色反向吸收进持久化词典
    if !snap.discovered_local_roles.is_empty() {
        persist_discovered_roles(&state, &snap.discovered_local_roles, "local_meta");
    }
    Ok(snap)
}

#[tauri::command]
async fn activate_mod_cmd(raw_name: String, state: State<'_, AppState>) -> AppResult<ModActionResult> {
    let (mods_path, single) = {
        let s = state.settings.lock().unwrap();
        (s.mods_path.clone(), s.single_per_role)
    };
    let cls = state.classifier.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let (new_raw_name, message) = activate_mod(&mods_path, &raw_name, single, &cls)?;
        let snapshot = scan_installed_mods(&mods_path, &cls);
        Ok(ModActionResult {
            snapshot,
            new_raw_name,
            message,
        })
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))?
}

#[tauri::command]
async fn disable_mod_cmd(raw_name: String, state: State<'_, AppState>) -> AppResult<ModActionResult> {
    let mods_path = state.settings.lock().unwrap().mods_path.clone();
    let cls = state.classifier.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let (new_raw_name, message) = disable_mod(&mods_path, &raw_name)?;
        let snapshot = scan_installed_mods(&mods_path, &cls);
        Ok(ModActionResult {
            snapshot,
            new_raw_name,
            message,
        })
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))?
}

#[tauri::command]
async fn uninstall_mod_cmd(raw_name: String, state: State<'_, AppState>) -> AppResult<ModActionResult> {
    let mods_path = state.settings.lock().unwrap().mods_path.clone();
    let cls = state.classifier.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let message = uninstall_mod(&mods_path, &raw_name)?;
        let snapshot = scan_installed_mods(&mods_path, &cls);
        Ok(ModActionResult {
            snapshot,
            new_raw_name: String::new(),
            message,
        })
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))?
}

/// 编辑单个 Mod 的角色、风格分类与来源信息
#[tauri::command]
async fn update_mod_meta_cmd(
    raw_name: String,
    role_en: String,
    role_zh: String,
    style: Option<String>,
    source_type: Option<String>,
    source_label: Option<String>,
    source_url: Option<String>,
    state: State<'_, AppState>,
) -> AppResult<ModActionResult> {
    let mods_path = state.settings.lock().unwrap().mods_path.clone();
    let cls = state.classifier.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let message = update_mod_metadata(
            &mods_path,
            &raw_name,
            &role_en,
            &role_zh,
            style.as_deref(),
            source_type.as_deref(),
            source_label.as_deref(),
            source_url.as_deref(),
        )?;
        let snapshot = scan_installed_mods(&mods_path, &cls);
        Ok(ModActionResult {
            snapshot,
            new_raw_name: raw_name,
            message,
        })
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))?
}

/// 修改某个 Mod 的游戏内切换快捷键（直接更新关联 .ini 并自动备份 .bak）
#[tauri::command]
async fn update_mod_hotkey_cmd(
    raw_name: String,
    section: String,
    ini_paths: Vec<String>,
    new_raw_key: String,
    state: State<'_, AppState>,
) -> AppResult<ModActionResult> {
    let mods_path = state.settings.lock().unwrap().mods_path.clone();
    let cls = state.classifier.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let message = update_mod_hotkey(
            Path::new(&mods_path),
            &raw_name,
            &section,
            &ini_paths,
            &new_raw_key,
        )?;
        let snapshot = scan_installed_mods(&mods_path, &cls);
        Ok(ModActionResult {
            snapshot,
            new_raw_name: raw_name,
            message,
        })
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))?
}

/// 获取当前所有已启用 Mod 的游戏内快捷键总览与冲突检测
#[tauri::command]
async fn get_hotkey_overview_cmd(state: State<'_, AppState>) -> AppResult<HotkeyOverview> {
    let mods_path = state.settings.lock().unwrap().mods_path.clone();
    let cls = state.classifier.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let snap = scan_installed_mods(&mods_path, &cls);
        build_hotkey_overview(&snap.mods)
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))
}

#[tauri::command]
async fn resolve_conflicts_cmd(state: State<'_, AppState>) -> AppResult<ModActionResult> {
    let mods_path = state.settings.lock().unwrap().mods_path.clone();
    let cls = state.classifier.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let message = resolve_all_conflicts(&mods_path, &cls)?;
        let snapshot = scan_installed_mods(&mods_path, &cls);
        Ok(ModActionResult {
            snapshot,
            new_raw_name: String::new(),
            message,
        })
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))?
}

#[tauri::command]
async fn import_local_archives_cmd(
    paths: Vec<String>,
    state: State<'_, AppState>,
) -> AppResult<ImportResult> {
    let settings = state.settings.lock().unwrap().clone();
    let cls = state.classifier.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let mut imported = Vec::new();
        let mut failed = Vec::new();
        for p in paths {
            match import_local_archive(&p, &settings, &cls) {
                Ok((folder, _)) => imported.push(folder),
                Err(e) => failed.push(format!("{p}: {e}")),
            }
        }
        let snapshot = scan_installed_mods(&settings.mods_path, &cls);
        let message = if failed.is_empty() {
            format!("成功导入 {} 个本地 Mod", imported.len())
        } else {
            format!(
                "导入完成：成功 {} 个，失败 {} 个（{}）",
                imported.len(),
                failed.len(),
                failed.join("；")
            )
        };
        Ok(ImportResult {
            snapshot,
            imported,
            failed,
            message,
        })
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))?
}

#[tauri::command]
async fn fetch_mod_previews_cmd(mod_id: u64, state: State<'_, AppState>) -> AppResult<Vec<String>> {
    let proxy_opt = state.proxy.lock().unwrap().resolved_option();
    fetch_mod_previews_online(mod_id, proxy_opt.as_deref()).await
}

// ---- 预设方案 ----

#[tauri::command]
async fn save_preset_cmd(
    name: String,
    description: String,
    state: State<'_, AppState>,
) -> AppResult<AppSettings> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(AppError::Message("预设名称不能为空".into()));
    }
    let mods_path = state.settings.lock().unwrap().mods_path.clone();
    let cls = state.classifier.lock().unwrap().clone();
    let snap = tokio::task::spawn_blocking(move || scan_installed_mods(&mods_path, &cls))
        .await
        .map_err(|e| AppError::Message(e.to_string()))?;

    let enabled_mods: Vec<String> = snap
        .mods
        .into_iter()
        .filter(|m| m.enabled)
        .map(|m| m.name)
        .collect();

    let mut settings = state.settings.lock().unwrap().clone();
    let now = Local::now().format("%Y-%m-%d %H:%M").to_string();
    if let Some(existing) = settings.presets.iter_mut().find(|p| p.name == trimmed) {
        existing.description = description;
        existing.enabled_mods = enabled_mods;
        existing.updated_at = now;
    } else {
        settings.presets.push(ModPreset {
            id: uuid::Uuid::new_v4().to_string()[..8].to_string(),
            name: trimmed.to_string(),
            description,
            enabled_mods,
            updated_at: now,
        });
    }
    save_settings(&settings)?;
    *state.settings.lock().unwrap() = settings.clone();
    Ok(settings)
}

#[tauri::command]
async fn apply_preset_cmd(
    preset_id: String,
    state: State<'_, AppState>,
) -> AppResult<ModActionResult> {
    let (mods_path, preset) = {
        let s = state.settings.lock().unwrap();
        let p = s
            .presets
            .iter()
            .find(|x| x.id == preset_id)
            .cloned()
            .ok_or_else(|| AppError::Message("找不到指定的预设方案".into()))?;
        (s.mods_path.clone(), p)
    };
    let cls = state.classifier.lock().unwrap().clone();
    tokio::task::spawn_blocking(move || {
        let message = apply_preset(&mods_path, &preset, &cls)?;
        let snapshot = scan_installed_mods(&mods_path, &cls);
        Ok(ModActionResult {
            snapshot,
            new_raw_name: String::new(),
            message,
        })
    })
    .await
    .map_err(|e| AppError::Message(e.to_string()))?
}

#[tauri::command]
fn delete_preset_cmd(preset_id: String, state: State<'_, AppState>) -> AppResult<AppSettings> {
    let mut settings = state.settings.lock().unwrap().clone();
    settings.presets.retain(|p| p.id != preset_id);
    save_settings(&settings)?;
    *state.settings.lock().unwrap() = settings.clone();
    Ok(settings)
}

// ---- Mod 市场 ----

#[tauri::command]
async fn fetch_market_subfeed(
    start_page: u32,
    count: u32,
    state: State<'_, AppState>,
) -> AppResult<Vec<MarketMod>> {
    let proxy_opt = state.proxy.lock().unwrap().resolved_option();
    let cls = state.classifier.lock().unwrap().clone();
    let mut items = fetch_subfeed_pages(start_page, count, proxy_opt.as_deref(), &cls).await?;
    annotate_market_installed(&mut items, &state);
    Ok(items)
}

#[tauri::command]
async fn fetch_market_by_role_cmd(
    role_en: String,
    state: State<'_, AppState>,
) -> AppResult<Vec<MarketMod>> {
    let proxy_opt = state.proxy.lock().unwrap().resolved_option();
    let cls = state.classifier.lock().unwrap().clone();
    let known_cat_id = state
        .online_categories
        .lock()
        .unwrap()
        .get(&role_en.to_lowercase())
        .map(|c| c.category_id);

    let mut items =
        fetch_mods_by_role(&role_en, known_cat_id, proxy_opt.as_deref(), &cls).await?;
    annotate_market_installed(&mut items, &state);
    Ok(items)
}

#[tauri::command]
async fn fetch_mod_files_cmd(
    mod_id: u64,
    state: State<'_, AppState>,
) -> AppResult<ModFileListResult> {
    let proxy_opt = state.proxy.lock().unwrap().resolved_option();
    fetch_mod_files(mod_id, proxy_opt.as_deref()).await
}

#[tauri::command]
async fn fetch_market_thumbnail_cmd(
    mod_id: u64,
    image_url: String,
    state: State<'_, AppState>,
) -> AppResult<String> {
    let proxy_opt = state.proxy.lock().unwrap().resolved_option();
    fetch_market_thumbnail(mod_id, &image_url, proxy_opt.as_deref()).await
}

// ---- 下载队列 ----

#[tauri::command]
fn list_downloads(state: State<'_, AppState>) -> Vec<DownloadTaskSnapshot> {
    state.downloader.list_tasks()
}

#[tauri::command]
async fn enqueue_download(
    req: EnqueueDownloadRequest,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<DownloadTaskSnapshot> {
    let settings = state.settings.lock().unwrap().clone();
    let proxy_opt = state.proxy.lock().unwrap().resolved_option();
    let cls = state.classifier.lock().unwrap().clone();
    state
        .downloader
        .enqueue(req, app, settings, proxy_opt, cls)
}

#[tauri::command]
async fn cancel_download(key: String, app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    state.downloader.cancel_task(&key, &app);
    let settings = state.settings.lock().unwrap().clone();
    let proxy_opt = state.proxy.lock().unwrap().resolved_option();
    let cls = state.classifier.lock().unwrap().clone();
    state
        .downloader
        .schedule_pending(app, settings, proxy_opt, cls);
    Ok(())
}

#[tauri::command]
fn clear_finished_downloads(app: AppHandle, state: State<'_, AppState>) {
    state.downloader.clear_finished(&app);
}

#[tauri::command]
fn clear_all_downloads(app: AppHandle, state: State<'_, AppState>) {
    state.downloader.clear_all(&app);
}

#[tauri::command]
fn get_temp_usage_cmd(state: State<'_, AppState>) -> TempUsageInfo {
    state.downloader.get_temp_usage()
}

#[tauri::command]
fn clear_temp_files_cmd(state: State<'_, AppState>) -> ClearTempResult {
    let (freed_bytes, remain_bytes) = state.downloader.clear_temp_files();
    ClearTempResult {
        freed_bytes,
        remain_bytes,
    }
}

// ---- 代理与订阅 ----

#[tauri::command]
async fn resolve_proxy_cmd(state: State<'_, AppState>) -> AppResult<ProxyStatus> {
    Ok(resolve_proxy_internal(&state).await)
}

#[tauri::command]
async fn get_proxy_status_cmd(state: State<'_, AppState>) -> AppResult<ProxyStatus> {
    Ok(build_full_proxy_status(&state).await)
}

#[tauri::command]
fn list_subscriptions_cmd(state: State<'_, AppState>) -> Vec<SubscriptionProfile> {
    let dir = state.settings.lock().unwrap().sub_profiles_dir.clone();
    list_subscription_profiles(&dir)
}

#[tauri::command]
async fn start_subscription_proxy_cmd(
    sub_file: String,
    sub_name: String,
    state: State<'_, AppState>,
) -> AppResult<ProxyStatus> {
    let settings = state.settings.lock().unwrap().clone();
    {
        let mut pm = state.proxy.lock().unwrap();
        pm.spawn_dedicated(&settings, &sub_file, &sub_name)?;
    }

    let dl_addr = format!("127.0.0.1:{DL_PROXY_PORT}");
    let mut ready = false;
    for _ in 0..56 {
        let alive = state.proxy.lock().unwrap().is_dedicated_alive();
        if !alive {
            break;
        }
        if test_tcp_port(&dl_addr, 250).await {
            let node = get_dedicated_real_node().await;
            if !node.is_empty() {
                ready = true;
                break;
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    }

    if ready {
        {
            let mut pm = state.proxy.lock().unwrap();
            pm.dl_proxy_state = "ready".into();
            pm.resolved = dl_addr;
        }
        let mut new_settings = settings;
        new_settings.proxy_mode = "sub".into();
        new_settings.dl_proxy_sub = sub_file;
        let _ = save_settings(&new_settings);
        *state.settings.lock().unwrap() = new_settings;
        Ok(build_full_proxy_status(&state).await)
    } else {
        {
            let mut pm = state.proxy.lock().unwrap();
            pm.stop_dedicated();
            pm.dl_proxy_state = "failed".into();
        }
        Err(AppError::Message(
            "独立订阅实例未能在预期时间内就绪（节点可能全部不可达），已自动停止，请换一个订阅重试"
                .into(),
        ))
    }
}

#[tauri::command]
async fn stop_subscription_proxy_cmd(state: State<'_, AppState>) -> AppResult<ProxyStatus> {
    {
        let mut pm = state.proxy.lock().unwrap();
        pm.stop_dedicated();
    }
    Ok(resolve_proxy_internal(&state).await)
}

#[tauri::command]
async fn get_exit_nodes_cmd(
    for_dedicated: bool,
    group_name: Option<String>,
) -> AppResult<ExitNodeInfo> {
    query_exit_nodes(for_dedicated, group_name.as_deref()).await
}

#[tauri::command]
async fn set_exit_node_cmd(
    for_dedicated: bool,
    group_name: Option<String>,
    node_name: String,
    state: State<'_, AppState>,
) -> AppResult<ProxyStatus> {
    switch_exit_node(for_dedicated, group_name.as_deref(), &node_name).await?;
    Ok(build_full_proxy_status(&state).await)
}

// ---- 游戏启动 & 系统工具 ----

#[tauri::command]
async fn launch_game_cmd(app: AppHandle, state: State<'_, AppState>) -> AppResult<String> {
    let exe = state.settings.lock().unwrap().launcher_exe.clone();
    launch_game_with_watch(exe, app, state.launching.clone())
}

#[tauri::command]
fn open_path_in_explorer(path: String) -> AppResult<()> {
    let p = Path::new(&path);
    if !p.exists() {
        return Err(AppError::Message(format!("路径不存在：{path}")));
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(&path)
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(&path).spawn()?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open").arg(&path).spawn()?;
    }
    Ok(())
}

// ===================== 应用入口 =====================

pub fn run() {
    // 兜底捕获未预期 panic 并记录到 crash.log，便于快速诊断问题
    std::panic::set_hook(Box::new(|info| {
        let log_path = crate::config::app_data_dir().join("crash.log");
        let ts = Local::now().format("%Y-%m-%d %H:%M:%S");
        let msg = format!("[{ts}] PANIC: {info}\n");
        let _ = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, msg.as_bytes()));
    }));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            get_role_options,
            sync_online_roles,
            upsert_custom_role_cmd,
            delete_custom_role_cmd,
            scan_installed,
            activate_mod_cmd,
            disable_mod_cmd,
            uninstall_mod_cmd,
            update_mod_meta_cmd,
            update_mod_hotkey_cmd,
            get_hotkey_overview_cmd,
            resolve_conflicts_cmd,
            import_local_archives_cmd,
            fetch_mod_previews_cmd,
            save_preset_cmd,
            apply_preset_cmd,
            delete_preset_cmd,
            fetch_market_subfeed,
            fetch_market_by_role_cmd,
            fetch_mod_files_cmd,
            fetch_market_thumbnail_cmd,
            list_downloads,
            enqueue_download,
            cancel_download,
            clear_finished_downloads,
            clear_all_downloads,
            get_temp_usage_cmd,
            clear_temp_files_cmd,
            resolve_proxy_cmd,
            get_proxy_status_cmd,
            list_subscriptions_cmd,
            start_subscription_proxy_cmd,
            stop_subscription_proxy_cmd,
            get_exit_nodes_cmd,
            set_exit_node_cmd,
            launch_game_cmd,
            open_path_in_explorer,
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Destroyed = event {
                let state = window.state::<AppState>();
                state.downloader.cancel_all_on_exit();
                state.proxy.lock().unwrap().stop_dedicated();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classifier_custom_roles_and_hotkeys() {
        let custom = vec![CustomRoleEntry {
            en: "NewChar34".into(),
            zh: "新角色测试".into(),
            aliases: vec!["测试别称".into()],
            source: "gamebanana".into(),
            discovered_at: "2026-12-24".into(),
        }];
        let cls = RoleClassifier::build(&[], &custom);
        let m = cls.detect_role("某个测试别称皮肤");
        assert_eq!(m.en, "NewChar34");
        assert_eq!(m.zh, "新角色测试");

        assert_eq!(hotkeys::format_migoto_key("NO_CTRL NO_ALT VK_UP"), "↑");
        assert_eq!(
            hotkeys::format_migoto_key("CTRL VK_NUMPAD1"),
            "Ctrl + Num1"
        );
        assert_eq!(
            hotkeys::format_migoto_key("no_ctrl no_shift alt VK_LBUTTON"),
            "Alt + 鼠标左键"
        );
    }

    #[test]
    fn test_temp_dir_mod_scan_and_hotkeys() {
        let tmp = std::env::temp_dir().join(format!("wuwa_test_{}", uuid::Uuid::new_v4()));
        let mod_dir = tmp.join("Aemeath_Test_Skin");
        std::fs::create_dir_all(&mod_dir).unwrap();
        std::fs::write(
            mod_dir.join("mod.ini"),
            "[KeyJacket]\nkey = no_modifiers VK_RIGHT\ntype = cycle\n$jacket = 0,1\n[中文Section]\nfoo = bar\n",
        )
        .unwrap();

        let cls = RoleClassifier::default();
        let snap = scan_installed_mods(tmp.to_str().unwrap(), &cls);
        assert_eq!(snap.mods.len(), 1);
        assert_eq!(snap.mods[0].role_en, "Aemeath");
        assert_eq!(snap.mods[0].hotkeys.len(), 1);
        assert_eq!(snap.mods[0].hotkeys[0].display_key, "→");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_category_id_url_parser() {
        assert_eq!(
            gamebanana::parse_category_id_from_url("https://gamebanana.com/mods/cats/43048"),
            Some(43048)
        );
        assert_eq!(
            gamebanana::parse_category_id_from_url("https://gamebanana.com/mods/cats/30250/"),
            Some(30250)
        );
    }
}
