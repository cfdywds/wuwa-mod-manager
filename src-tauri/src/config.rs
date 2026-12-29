use crate::error::AppResult;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// 角色搭配预设方案（记录一组应启用的 Mod 裸名称，不含 DISABLED_ 前缀）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModPreset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub enabled_mods: Vec<String>,
    pub updated_at: String,
}

/// 自动发现或用户自定义的角色扩展条目（持久化保存，离线也能识别新角色与别名）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomRoleEntry {
    pub en: String,
    #[serde(default)]
    pub zh: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default = "default_role_source")]
    pub source: String, // "gamebanana" | "local_meta" | "user"
    #[serde(default)]
    pub discovered_at: String,
}

fn default_role_source() -> String {
    "user".to_string()
}

/// 应用全局配置，保存在系统应用数据目录 WuWaModMgr/settings.json
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default = "default_proxy_mode")]
    pub proxy_mode: String, // "auto" | "manual" | "off" | "sub"
    #[serde(default)]
    pub proxy_manual: String,
    #[serde(default)]
    pub dl_proxy_sub: String,
    #[serde(default = "default_true")]
    pub auto_activate_on_install: bool,
    #[serde(default = "default_true")]
    pub single_per_role: bool,

    // 跨平台可配置路径（首次启动按系统自动探测，未命中时留空由用户在设置页选择）
    #[serde(default = "default_mods_path")]
    pub mods_path: String,
    #[serde(default = "default_launcher_exe")]
    pub launcher_exe: String,
    #[serde(default = "default_extractor_exe")]
    pub extractor_exe: String,
    #[serde(default = "default_mihomo_exe")]
    pub mihomo_exe: String,
    #[serde(default = "default_sub_profiles_dir")]
    pub sub_profiles_dir: String,

    #[serde(default)]
    pub presets: Vec<ModPreset>,
    #[serde(default)]
    pub custom_roles: Vec<CustomRoleEntry>,
}

fn default_proxy_mode() -> String {
    "auto".to_string()
}

fn default_true() -> bool {
    true
}

/// 在系统 PATH 中查找首个存在的可执行文件
pub fn find_in_path(candidates: &[&str]) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for &bin in candidates {
            let full = dir.join(bin);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

fn default_mods_path() -> String {
    #[cfg(target_os = "windows")]
    {
        let mut cands = vec![
            PathBuf::from(r"C:\XXMI Launcher\WWMI\Mods"),
            PathBuf::from(r"D:\XXMI Launcher\WWMI\Mods"),
            PathBuf::from(r"E:\XXMI Launcher\WWMI\Mods"),
        ];
        if let Some(local) = dirs::data_local_dir() {
            cands.push(local.join("XXMI Launcher").join("WWMI").join("Mods"));
        }
        for p in cands {
            if p.exists() {
                return p.to_string_lossy().to_string();
            }
        }
        String::new()
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(data) = dirs::data_local_dir() {
            let p = data.join("xxmi").join("WWMI").join("Mods");
            if p.exists() {
                return p.to_string_lossy().to_string();
            }
        }
        String::new()
    }
}

fn default_launcher_exe() -> String {
    #[cfg(target_os = "windows")]
    {
        let mut cands = vec![
            PathBuf::from(r"C:\XXMI Launcher\Resources\Bin\XXMI Launcher.exe"),
            PathBuf::from(r"D:\XXMI Launcher\Resources\Bin\XXMI Launcher.exe"),
            PathBuf::from(r"E:\XXMI Launcher\Resources\Bin\XXMI Launcher.exe"),
        ];
        if let Some(local) = dirs::data_local_dir() {
            cands.push(
                local
                    .join("XXMI Launcher")
                    .join("Resources")
                    .join("Bin")
                    .join("XXMI Launcher.exe"),
            );
        }
        for p in cands {
            if p.exists() {
                return p.to_string_lossy().to_string();
            }
        }
        String::new()
    }
    #[cfg(not(target_os = "windows"))]
    {
        String::new()
    }
}

fn default_extractor_exe() -> String {
    #[cfg(target_os = "windows")]
    {
        for cand in [
            r"C:\Program Files\7-Zip\7z.exe",
            r"C:\Program Files\Bandizip\bz.exe",
            r"D:\Bandizip\bz.exe",
            r"D:\7-Zip\7z.exe",
        ] {
            if Path::new(cand).exists() {
                return cand.to_string();
            }
        }
        if let Some(found) = find_in_path(&["7z.exe", "bz.exe", "7za.exe"]) {
            return found.to_string_lossy().to_string();
        }
        String::new()
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(found) = find_in_path(&["7zz", "7z", "7za", "unar", "unrar"]) {
            return found.to_string_lossy().to_string();
        }
        String::new()
    }
}

fn default_mihomo_exe() -> String {
    #[cfg(target_os = "windows")]
    {
        if let Some(found) = find_in_path(&["mihomo.exe", "clash-meta.exe"]) {
            return found.to_string_lossy().to_string();
        }
        if Path::new(r"C:\Program Files\mihomo\mihomo.exe").exists() {
            return r"C:\Program Files\mihomo\mihomo.exe".to_string();
        }
        String::new()
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(found) = find_in_path(&["mihomo", "clash-meta"]) {
            return found.to_string_lossy().to_string();
        }
        String::new()
    }
}

fn default_sub_profiles_dir() -> String {
    if let Some(cfg) = dirs::config_dir() {
        for rel in [
            &["io.github.clash-verge-rev.clash-verge-rev", "profiles"][..],
            &["mihomo-party", "profiles"][..],
            &["com.follow", "FastClient", "profiles"][..],
        ] {
            let mut p = cfg.clone();
            for seg in rel {
                p.push(seg);
            }
            if p.exists() {
                return p.to_string_lossy().to_string();
            }
        }
    }
    String::new()
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            proxy_mode: default_proxy_mode(),
            proxy_manual: String::new(),
            dl_proxy_sub: String::new(),
            auto_activate_on_install: true,
            single_per_role: true,
            mods_path: default_mods_path(),
            launcher_exe: default_launcher_exe(),
            extractor_exe: default_extractor_exe(),
            mihomo_exe: default_mihomo_exe(),
            sub_profiles_dir: default_sub_profiles_dir(),
            presets: Vec::new(),
            custom_roles: Vec::new(),
        }
    }
}

/// 统一数据根目录（Windows: %LOCALAPPDATA%\WuWaModMgr, macOS: ~/Library/Application Support/WuWaModMgr, Linux: ~/.local/share/WuWaModMgr）
pub fn app_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("WuWaModMgr")
}

/// 预览图缓存目录
pub fn preview_cache_dir() -> PathBuf {
    let dir = app_data_dir().join("preview");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// 独立订阅 mihomo 运行目录
pub fn dl_proxy_dir() -> PathBuf {
    let dir = app_data_dir().join("dlproxy");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// 临时下载与解压目录
pub fn temp_root_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("WuWaModMgr");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// 配置文件路径
pub fn settings_file_path() -> PathBuf {
    app_data_dir().join("settings.json")
}

/// 读取设置；若文件不存在或损坏则回退默认配置
pub fn load_settings() -> AppSettings {
    let path = settings_file_path();
    if let Ok(content) = fs::read_to_string(&path) {
        if let Ok(mut s) = serde_json::from_str::<AppSettings>(&content) {
            if !matches!(s.proxy_mode.as_str(), "sub" | "auto" | "off" | "manual") {
                s.proxy_mode = "auto".to_string();
            }
            if s.mods_path.trim().is_empty() {
                s.mods_path = default_mods_path();
            }
            if s.launcher_exe.trim().is_empty() {
                s.launcher_exe = default_launcher_exe();
            }
            return s;
        }
    }
    AppSettings::default()
}

/// 保存设置（原子写入）
pub fn save_settings(settings: &AppSettings) -> AppResult<()> {
    let path = settings_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(settings)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes())?;
    fs::rename(&tmp, &path)?;
    Ok(())
}
