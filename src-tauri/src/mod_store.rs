use crate::classifier::{
    build_group_key, detect_style, normalize_mod_name, RoleClassifier,
};
use crate::config::{AppSettings, ModPreset};
use crate::error::{AppError, AppResult};
use crate::extractor::{extract_archive, install_extracted_dir};
use crate::hotkeys::{scan_mod_hotkeys, ModHotkey};
use crate::preview::{get_cached_previews, select_mod_previews};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

/// 写入 Mod 目录内的来源与归类元数据（兼容旧版 .wuwa-mod-meta.json，新增来源类型与原帖链接）
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModMeta {
    #[serde(default)]
    pub mod_id: Option<serde_json::Value>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub role_en: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub likes: Option<serde_json::Value>,
    #[serde(default)]
    pub installed_at: Option<String>,
    #[serde(default)]
    pub source_type: Option<String>, // "gamebanana" | "local_import" | "community" | "framework" | "manual"
    #[serde(default)]
    pub source_label: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

impl ModMeta {
    pub fn parsed_mod_id(&self) -> u64 {
        match &self.mod_id {
            Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
            Some(serde_json::Value::String(s)) => s.trim().parse().unwrap_or(0),
            _ => 0,
        }
    }

    pub fn parsed_likes(&self) -> String {
        match &self.likes {
            Some(serde_json::Value::Number(n)) => n.to_string(),
            Some(serde_json::Value::String(s)) => s.clone(),
            _ => String::new(),
        }
    }
}

/// 单个已安装 Mod 详情（含来源类型/链接 + 解析后的游戏内快捷键）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    pub path: String,
    pub raw_name: String,
    pub name: String,
    pub enabled: bool,
    pub group_key: String,
    pub role_zh: String,
    pub role_en: String,
    pub style: String,
    pub author: String,
    pub likes: String,
    pub size: u64,
    pub file_count: usize,
    pub ini_count: usize,
    pub tex_count: usize,
    pub mesh_count: usize,
    pub mod_id: u64,
    pub installed_at: String,
    pub source: String,
    pub source_type: String,
    pub source_url: String,
    pub previews: Vec<String>,
    pub preview_origin: String, // "local" | "cache" | ""
    pub hotkeys: Vec<ModHotkey>,
}

/// 角色分组（左栏数据结构）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleGroup {
    pub key: String,
    pub title: String,
    pub sub: String,
    pub count: usize,
    pub enabled: usize,
    pub is_global: bool,
    pub conflict: bool,
}

/// 扫描结果快照
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledSnapshot {
    pub mods: Vec<InstalledMod>,
    pub groups: Vec<RoleGroup>,
    pub total_size: u64,
    pub enabled_count: usize,
    pub conflict_count: usize,
    /// 从本地 .wuwa-mod-meta.json 反向自发现的新角色 (en, zh)
    pub discovered_local_roles: Vec<(String, String)>,
}

/// 根据元数据与命名规则智能推断 Mod 来源
fn infer_source(
    meta: Option<&ModMeta>,
    mod_id: u64,
    disp_name: &str,
) -> (String, String, String) {
    if let Some(m) = meta {
        if let Some(st) = &m.source_type {
            if !st.trim().is_empty() {
                let label = m
                    .source_label
                    .clone()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| match st.as_str() {
                        "gamebanana" => "GameBanana".into(),
                        "local_import" => "本地导入".into(),
                        "community" => "社区 / 搬运".into(),
                        "framework" => "基础框架 / 工具".into(),
                        _ => "手动放入".into(),
                    });
                let url = m.source_url.clone().unwrap_or_else(|| {
                    if mod_id > 0 {
                        format!("https://gamebanana.com/mods/{mod_id}")
                    } else {
                        String::new()
                    }
                });
                return (st.clone(), label, url);
            }
        }
    }

    if mod_id > 0 {
        return (
            "gamebanana".into(),
            "GameBanana".into(),
            format!("https://gamebanana.com/mods/{mod_id}"),
        );
    }

    let low = disp_name.to_lowercase();
    if low.contains("rabbitfx") || low.contains("orfix") || low.contains("tsp ui") {
        return ("framework".into(), "基础框架 / UI".into(), String::new());
    }
    if disp_name.contains("序列") || disp_name.contains("[DaisyMeow]") || low.contains("freev") {
        return ("community".into(), "社区 / 搬运".into(), String::new());
    }

    ("manual".into(), "手动放入".into(), String::new())
}

/// 扫描本地 Mods 目录并生成角色分组、快捷键与统计快照
pub fn scan_installed_mods(
    mods_path_str: &str,
    classifier: &RoleClassifier,
) -> InstalledSnapshot {
    let mods_path = Path::new(mods_path_str);
    let mut mods = Vec::new();
    let mut discovered_local_roles: Vec<(String, String)> = Vec::new();
    let mut seen_discovered: HashSet<String> = HashSet::new();

    if mods_path.exists() {
        let mut dirs: Vec<PathBuf> = fs::read_dir(mods_path)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|ft| ft.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        dirs.sort();

        for dir in dirs {
            let raw_name = dir
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if raw_name.is_empty() {
                continue;
            }
            let is_disabled = raw_name.starts_with("DISABLED_");
            let disp_name = raw_name
                .strip_prefix("DISABLED_")
                .unwrap_or(&raw_name)
                .to_string();

            let mut size = 0u64;
            let mut file_count = 0usize;
            let mut ini_count = 0usize;
            let mut tex_count = 0usize;
            let mut mesh_count = 0usize;
            let mut img_files = Vec::new();

            for entry in WalkDir::new(&dir).into_iter().filter_map(|e| e.ok()) {
                if !entry.file_type().is_file() {
                    continue;
                }
                file_count += 1;
                let flen = entry.metadata().map(|m| m.len()).unwrap_or(0);
                size += flen;
                let ext = entry
                    .path()
                    .extension()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                match ext.as_str() {
                    "ini" => ini_count += 1,
                    "dds" => tex_count += 1,
                    "jpg" | "jpeg" | "png" => {
                        tex_count += 1;
                        img_files.push((entry.path().to_path_buf(), flen));
                    }
                    "webp" | "bmp" => {
                        img_files.push((entry.path().to_path_buf(), flen));
                    }
                    "buf" | "ib" | "vb" => mesh_count += 1,
                    _ => {}
                }
            }

            // 读取 .wuwa-mod-meta.json
            let mut mod_id = 0u64;
            let mut installed_at = String::new();
            let mut role_zh = String::new();
            let mut role_en = String::new();
            let mut style = String::new();
            let mut author = String::new();
            let mut likes = String::new();
            let mut parsed_meta: Option<ModMeta> = None;

            let meta_file = dir.join(".wuwa-mod-meta.json");
            if let Ok(raw_meta) = fs::read_to_string(&meta_file) {
                let cleaned = raw_meta.trim_start_matches('\u{feff}');
                if let Ok(meta) = serde_json::from_str::<ModMeta>(cleaned) {
                    mod_id = meta.parsed_mod_id();
                    if let Some(t) = &meta.installed_at {
                        installed_at = t.replace('T', " ").chars().take(16).collect();
                    }
                    if let Some(r) = &meta.role {
                        role_zh = r.clone();
                    }
                    if let Some(re) = &meta.role_en {
                        role_en = re.clone();
                    }
                    if let Some(st) = &meta.style {
                        style = st.clone();
                    }
                    if let Some(au) = &meta.author {
                        author = au.clone();
                    }
                    likes = meta.parsed_likes();
                    parsed_meta = Some(meta);
                }
            }

            if installed_at.is_empty() {
                if let Ok(md) = fs::metadata(&dir) {
                    if let Ok(ct) = md.created().or_else(|_| md.modified()) {
                        let dt: DateTime<Local> = ct.into();
                        installed_at = dt.format("%Y-%m-%d %H:%M").to_string();
                    }
                }
            }

            // 元数据中若存在未知新角色英文名，记录下来供系统自动吸收进角色词典
            if !role_en.is_empty()
                && !classifier.is_known(&role_en)
                && seen_discovered.insert(role_en.to_lowercase())
            {
                discovered_local_roles.push((role_en.clone(), role_zh.clone()));
            }

            // 元数据缺失时按文件夹名推导
            if role_zh.is_empty() && role_en.is_empty() {
                let matched = classifier.detect_role(&disp_name);
                role_zh = matched.zh;
                role_en = matched.en;
            }
            if role_zh.is_empty() && !role_en.is_empty() {
                role_zh = classifier.lookup_zh(&role_en);
            }
            if style.is_empty() {
                style = detect_style(&disp_name, "");
            }
            if style.is_empty() || style == "未分类" {
                style = "角色 - 皮肤".to_string();
            }

            let (source_type, source, source_url) =
                infer_source(parsed_meta.as_ref(), mod_id, &disp_name);
            let group_key = build_group_key(&role_en, &role_zh, &raw_name);
            let local_previews = select_mod_previews(&img_files, &dir);
            let (previews, preview_origin) = if !local_previews.is_empty() {
                (local_previews, "local".to_string())
            } else if mod_id > 0 {
                let cached = get_cached_previews(mod_id);
                if !cached.is_empty() {
                    (cached, "cache".to_string())
                } else {
                    (Vec::new(), String::new())
                }
            } else {
                (Vec::new(), String::new())
            };

            let hotkeys = if ini_count > 0 {
                scan_mod_hotkeys(&dir)
            } else {
                Vec::new()
            };

            mods.push(InstalledMod {
                path: dir.to_string_lossy().to_string(),
                raw_name,
                name: disp_name,
                enabled: !is_disabled,
                group_key,
                role_zh,
                role_en,
                style,
                author,
                likes,
                size,
                file_count,
                ini_count,
                tex_count,
                mesh_count,
                mod_id,
                installed_at,
                source,
                source_type,
                source_url,
                previews,
                preview_origin,
                hotkeys,
            });
        }
    }

    build_snapshot(mods, discovered_local_roles)
}

fn build_snapshot(
    mut mods: Vec<InstalledMod>,
    discovered_local_roles: Vec<(String, String)>,
) -> InstalledSnapshot {
    mods.sort_by(|a, b| {
        b.enabled
            .cmp(&a.enabled)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let mut group_map: BTreeMap<String, Vec<&InstalledMod>> = BTreeMap::new();
    for m in &mods {
        group_map.entry(m.group_key.clone()).or_default().push(m);
    }

    let mut groups = Vec::new();
    for (key, list) in group_map {
        let is_global = key == "misc";
        let (title, sub) = if key.starts_with("char:") {
            let mut zh = list
                .iter()
                .find(|m| !m.role_zh.is_empty())
                .map(|m| m.role_zh.clone())
                .unwrap_or_default();
            let mut en = list
                .iter()
                .find(|m| !m.role_en.is_empty())
                .map(|m| m.role_en.clone())
                .unwrap_or_else(|| {
                    key.trim_start_matches("char:")
                        .split(':')
                        .next()
                        .unwrap_or("")
                        .to_string()
                });
            if zh.is_empty() {
                zh = en.clone();
            }
            if key.ends_with(":mecha") {
                zh.push_str(" (机兵/机甲)");
                en.push_str(" (MECHA)");
            } else if key.ends_with(":weapon") {
                zh.push_str(" (武器)");
                en.push_str(" (Weapon)");
            }
            (zh, en)
        } else {
            ("全局 / 未识别".to_string(), String::new())
        };

        let enabled = list.iter().filter(|m| m.enabled).count();
        let conflict = !is_global && enabled > 1;
        groups.push(RoleGroup {
            key,
            title,
            sub,
            count: list.len(),
            enabled,
            is_global,
            conflict,
        });
    }

    groups.sort_by(|a, b| {
        a.is_global
            .cmp(&b.is_global)
            .then_with(|| b.conflict.cmp(&a.conflict))
            .then_with(|| (b.enabled > 0).cmp(&(a.enabled > 0)))
            .then_with(|| b.count.cmp(&a.count))
            .then_with(|| a.title.cmp(&b.title))
    });

    let total_size = mods.iter().map(|m| m.size).sum();
    let enabled_count = mods.iter().filter(|m| m.enabled).count();
    let conflict_count = groups.iter().filter(|g| g.conflict).count();

    InstalledSnapshot {
        mods,
        groups,
        total_size,
        enabled_count,
        conflict_count,
        discovered_local_roles,
    }
}

pub fn set_folder_enabled(mods_path: &Path, raw_name: &str, enable: bool) -> AppResult<String> {
    let currently_enabled = !raw_name.starts_with("DISABLED_");
    if currently_enabled == enable {
        return Ok(raw_name.to_string());
    }
    let new_name = if enable {
        raw_name.strip_prefix("DISABLED_").unwrap_or(raw_name).to_string()
    } else {
        format!("DISABLED_{raw_name}")
    };

    let src = mods_path.join(raw_name);
    let dst = mods_path.join(&new_name);
    if !src.exists() {
        return Err(AppError::Message(format!("找不到 Mod 文件夹：{raw_name}")));
    }
    if dst.exists() {
        return Err(AppError::Message(format!(
            "目标名称已存在冲突：{new_name}，请手动检查目录"
        )));
    }
    fs::rename(&src, &dst).map_err(|e| {
        AppError::Message(format!(
            "重命名失败（文件夹可能被游戏占用，请先退出游戏或按 F10 后重试）: {e}"
        ))
    })?;
    Ok(new_name)
}

pub fn activate_mod(
    mods_path_str: &str,
    raw_name: &str,
    single_per_role: bool,
    classifier: &RoleClassifier,
) -> AppResult<(String, String)> {
    let snap = scan_installed_mods(mods_path_str, classifier);
    let target = snap
        .mods
        .iter()
        .find(|m| m.raw_name == raw_name)
        .ok_or_else(|| AppError::Message(format!("未找到 Mod：{raw_name}")))?;

    let mods_path = Path::new(mods_path_str);
    let new_raw = set_folder_enabled(mods_path, &target.raw_name, true)?;

    let exclusive = single_per_role && target.group_key != "misc" && !target.group_key.is_empty();
    let mut failed = Vec::new();
    if exclusive {
        for other in &snap.mods {
            if other.raw_name == target.raw_name || !other.enabled {
                continue;
            }
            if other.group_key == target.group_key {
                if set_folder_enabled(mods_path, &other.raw_name, false).is_err() {
                    failed.push(other.name.clone());
                }
            }
        }
    }

    let mut msg = format!("已生效「{}」", target.name);
    if exclusive {
        msg.push_str("（同角色其它 Mod 已自动禁用）");
    }
    if !failed.is_empty() {
        msg.push_str(&format!("；以下禁用失败：{}", failed.join("、")));
    }
    msg.push_str(" —— 回游戏切走角色后按 F10 重载");
    Ok((new_raw, msg))
}

pub fn disable_mod(mods_path_str: &str, raw_name: &str) -> AppResult<(String, String)> {
    let mods_path = Path::new(mods_path_str);
    let new_raw = set_folder_enabled(mods_path, raw_name, false)?;
    let disp = raw_name.strip_prefix("DISABLED_").unwrap_or(raw_name);
    Ok((
        new_raw,
        format!("已禁用「{disp}」 —— 回游戏按 F10 重载"),
    ))
}

pub fn uninstall_mod(mods_path_str: &str, raw_name: &str) -> AppResult<String> {
    let mods_path = fs::canonicalize(mods_path_str)
        .map_err(|_| AppError::Message("Mods 目录不存在或无法访问".into()))?;
    let target = mods_path.join(raw_name);
    if !target.exists() {
        return Err(AppError::Message("找不到指定的 Mod 文件夹".into()));
    }
    let canon_target = fs::canonicalize(&target)?;
    if !canon_target.starts_with(&mods_path) || canon_target == mods_path {
        return Err(AppError::Security(format!(
            "目标路径不在 Mods 目录内：{}",
            canon_target.display()
        )));
    }

    let disp = raw_name.strip_prefix("DISABLED_").unwrap_or(raw_name);
    trash::delete(&canon_target).map_err(|e| {
        AppError::Message(format!(
            "移至回收站失败（文件夹可能被游戏占用，请退出游戏后重试）：{e}"
        ))
    })?;
    Ok(format!("已成功卸载「{disp}」（已移至回收站）"))
}

/// 更新单个 Mod 的归属元数据（支持同时修改角色、细分风格、来源标签与原帖 URL）
pub fn update_mod_metadata(
    mods_path_str: &str,
    raw_name: &str,
    role_en: &str,
    role_zh: &str,
    style: Option<&str>,
    source_type: Option<&str>,
    source_label: Option<&str>,
    source_url: Option<&str>,
) -> AppResult<String> {
    let dir = Path::new(mods_path_str).join(raw_name);
    if !dir.exists() {
        return Err(AppError::Message("找不到指定的 Mod 文件夹".into()));
    }
    let meta_path = dir.join(".wuwa-mod-meta.json");
    let mut meta = fs::read_to_string(&meta_path)
        .ok()
        .and_then(|s| serde_json::from_str::<ModMeta>(s.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default();

    meta.role_en = Some(role_en.to_string());
    meta.role = Some(role_zh.to_string());
    if let Some(st) = style {
        meta.style = Some(st.to_string());
    }
    if let Some(st_type) = source_type {
        meta.source_type = Some(st_type.to_string());
    }
    if let Some(st_lbl) = source_label {
        meta.source_label = Some(st_lbl.to_string());
    }
    if let Some(url) = source_url {
        meta.source_url = Some(url.to_string());
    }

    let json = serde_json::to_string_pretty(&meta)?;
    fs::write(&meta_path, json.as_bytes())?;

    let label = if !role_zh.is_empty() {
        role_zh
    } else if !role_en.is_empty() {
        role_en
    } else {
        "全局 / 未识别"
    };
    Ok(format!("已更新分类与来源信息（角色：{label}）"))
}

pub fn resolve_all_conflicts(
    mods_path_str: &str,
    classifier: &RoleClassifier,
) -> AppResult<String> {
    let snap = scan_installed_mods(mods_path_str, classifier);
    let mods_path = Path::new(mods_path_str);
    let mut disabled_count = 0usize;

    for grp in snap.groups.iter().filter(|g| g.conflict) {
        let mut kept_one = false;
        for m in snap.mods.iter().filter(|m| m.group_key == grp.key && m.enabled) {
            if !kept_one {
                kept_one = true;
                continue;
            }
            if set_folder_enabled(mods_path, &m.raw_name, false).is_ok() {
                disabled_count += 1;
            }
        }
    }

    if disabled_count == 0 {
        Ok("当前没有发现同角色多开冲突".into())
    } else {
        Ok(format!(
            "已自动禁用 {disabled_count} 个冲突 Mod，所有角色现已保持单一生效"
        ))
    }
}

pub fn import_local_archive(
    archive_path_str: &str,
    settings: &AppSettings,
    classifier: &RoleClassifier,
) -> AppResult<(String, String)> {
    let archive_path = Path::new(archive_path_str);
    if !archive_path.exists() {
        return Err(AppError::Message("找不到指定的压缩包文件".into()));
    }

    let stem = archive_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Imported_Mod".to_string());

    let extract_dir = crate::config::temp_root_dir()
        .join(format!("import_{}", uuid::Uuid::new_v4()));

    extract_archive(archive_path, &extract_dir, &settings.extractor_exe)?;

    let role = classifier.detect_role(&stem);
    let style = detect_style(&stem, "");
    let meta = ModMeta {
        mod_id: None,
        name: Some(stem.clone()),
        role: if role.zh.is_empty() { None } else { Some(role.zh) },
        role_en: if role.en.is_empty() { None } else { Some(role.en) },
        style: Some(if style == "未分类" {
            "角色 - 皮肤".into()
        } else {
            style
        }),
        author: None,
        likes: None,
        installed_at: Some(Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()),
        source_type: Some("local_import".into()),
        source_label: Some("本地导入".into()),
        source_url: None,
    };

    let mods_path = Path::new(&settings.mods_path);
    let installed_name = install_extracted_dir(&extract_dir, &stem, mods_path, Some(&meta))?;
    let _ = fs::remove_dir_all(&extract_dir);

    if settings.auto_activate_on_install {
        let (final_raw, msg) = activate_mod(
            &settings.mods_path,
            &installed_name,
            settings.single_per_role,
            classifier,
        )?;
        Ok((final_raw, format!("本地导入成功：{msg}")))
    } else {
        Ok((
            installed_name.clone(),
            format!("已导入「{installed_name}」"),
        ))
    }
}

pub fn apply_preset(
    mods_path_str: &str,
    preset: &ModPreset,
    classifier: &RoleClassifier,
) -> AppResult<String> {
    let snap = scan_installed_mods(mods_path_str, classifier);
    let mods_path = Path::new(mods_path_str);
    let wanted: HashSet<&str> = preset.enabled_mods.iter().map(|s| s.as_str()).collect();

    let mut enabled_n = 0usize;
    let mut disabled_n = 0usize;
    let mut failed = 0usize;

    for m in &snap.mods {
        let should_enable = wanted.contains(m.name.as_str());
        if m.enabled != should_enable {
            match set_folder_enabled(mods_path, &m.raw_name, should_enable) {
                Ok(_) => {
                    if should_enable {
                        enabled_n += 1;
                    } else {
                        disabled_n += 1;
                    }
                }
                Err(_) => failed += 1,
            }
        }
    }

    let mut msg = format!(
        "已应用预设「{}」（启用 {enabled_n} 个，禁用 {disabled_n} 个）—— 回游戏按 F10 重载",
        preset.name
    );
    if failed > 0 {
        msg.push_str(&format!("；有 {failed} 个切换失败（可能被游戏占用）"));
    }
    Ok(msg)
}

pub fn build_installed_lookup(
    snap: &InstalledSnapshot,
) -> (HashMap<u64, String>, HashMap<String, String>) {
    let mut by_id = HashMap::new();
    let mut by_norm = HashMap::new();
    for m in &snap.mods {
        if m.mod_id > 0 {
            by_id.insert(m.mod_id, m.raw_name.clone());
        }
        let norm = normalize_mod_name(&m.name);
        if norm.len() >= 6 {
            by_norm.insert(norm, m.raw_name.clone());
        }
    }
    (by_id, by_norm)
}

pub fn match_installed_folder(
    mod_id: u64,
    mod_name: &str,
    by_id: &HashMap<u64, String>,
    by_norm: &HashMap<String, String>,
) -> Option<String> {
    if let Some(folder) = by_id.get(&mod_id) {
        return Some(folder.clone());
    }
    let norm = normalize_mod_name(mod_name);
    if norm.len() < 6 {
        return None;
    }
    if let Some(folder) = by_norm.get(&norm) {
        return Some(folder.clone());
    }
    for (k, folder) in by_norm {
        if k.len() < 6 {
            continue;
        }
        if k.len().abs_diff(norm.len()) > 6 {
            continue;
        }
        if k.starts_with(&norm) || norm.starts_with(k) {
            return Some(folder.clone());
        }
    }
    None
}
