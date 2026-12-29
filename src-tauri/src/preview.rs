use crate::config::preview_cache_dir;
use crate::error::AppResult;
use crate::proxy::build_http_client;
use std::fs;
use std::path::{Path, PathBuf};

const BAD_DIRS: &[&str] = &[
    "texture", "buttonui", "menu", "interface", "material", "effect", "shader", "component",
];

const BAD_NAMES: &[&str] = &[
    "button", "icon", "cursor", "hsv", "progress", "arrow", "checkbox", "slider", "frame", "panel",
    "border", "shadow", "mask", "normal", "rough", "albedo",
];

/// 计算本地图片作为 Mod 预览图的可信度得分（过滤材质贴图与 UI 控件碎片）
fn score_preview(file_path: &Path, file_len: u64, root: &Path) -> i32 {
    let rel = file_path.strip_prefix(root).unwrap_or(file_path);
    let dir_str = rel
        .parent()
        .map(|p| p.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let base = file_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    let mut score = 0i32;
    let depth = rel.components().count().saturating_sub(1) as i32;
    if depth == 0 {
        score += 25;
    } else {
        score -= 6 * depth;
    }

    if BAD_DIRS.iter().any(|b| dir_str.contains(b)) {
        score -= 60;
    }
    if BAD_NAMES.iter().any(|b| base.contains(b)) {
        score -= 120;
    }

    if base.contains("preview") || base.contains("预览") {
        score += 150;
    } else if base.contains("cover") || base.contains("封面") {
        score += 130;
    } else if base.contains("screenshot") || base.contains("截图") || base.contains("screen") {
        score += 110;
    } else if base.contains("showcase") || base.contains("展示") || base.contains("display") {
        score += 90;
    } else if base.contains("title")
        || base.contains("splash")
        || base.contains("logo")
        || base.contains("portrait")
        || base.contains("立绘")
    {
        score += 70;
    }

    if !base.is_empty() && base.chars().all(|c| c.is_ascii_digit()) {
        score += 60;
    } else if base
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_digit())
        && base.contains([' ', '_', '-'])
    {
        score += 40;
    }

    if base.contains("感谢") || base.contains("thank") {
        score += 45;
    }

    if file_len < 12 * 1024 {
        score -= 60;
    } else if file_len >= 300 * 1024 {
        score += 10;
    }
    score
}

/// 从 Mod 文件夹的图片集合中挑出最多 6 张高可信预览图（使用 imagesize 只读文件头，毫秒级完成）
pub fn select_mod_previews(img_files: &[(PathBuf, u64)], root: &Path) -> Vec<String> {
    if img_files.is_empty() {
        return Vec::new();
    }

    let mut scored: Vec<(i32, &PathBuf)> = img_files
        .iter()
        .map(|(p, len)| (score_preview(p, *len, root), p))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0));

    let strict: Vec<&PathBuf> = scored
        .iter()
        .filter(|(s, _)| *s >= 60)
        .map(|(_, p)| *p)
        .collect();

    let pool: Vec<&PathBuf> = if !strict.is_empty() {
        strict
    } else {
        scored
            .iter()
            .filter(|(s, _)| *s >= 0)
            .map(|(_, p)| *p)
            .collect()
    };

    if pool.is_empty() {
        return Vec::new();
    }

    // 过滤极端宽高比素材（如横幅进度条）
    let mut keep = Vec::new();
    for path in pool.iter().take(10) {
        let mut ok = true;
        if let Ok(dim) = imagesize::size(path) {
            if dim.height > 0 {
                let ratio = dim.width as f64 / dim.height as f64;
                if !(0.33..=3.0).contains(&ratio) {
                    ok = false;
                }
            }
        }
        if ok {
            keep.push(path.to_string_lossy().to_string());
            if keep.len() >= 6 {
                break;
            }
        }
    }

    if keep.is_empty() {
        pool.iter()
            .take(3)
            .map(|p| p.to_string_lossy().to_string())
            .collect()
    } else {
        keep
    }
}

/// 获取指定市场 Mod ID 已经缓存在本地的预览图列表
pub fn get_cached_previews(mod_id: u64) -> Vec<String> {
    if mod_id == 0 {
        return Vec::new();
    }
    let dir = preview_cache_dir();
    let prefix = format!("{mod_id}_");
    let mut files = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(&prefix) && name.ends_with(".jpg") {
                if entry.metadata().map(|m| m.len() > 2048).unwrap_or(false) {
                    files.push(entry.path().to_string_lossy().to_string());
                }
            }
        }
    }
    files.sort();
    // 兼容市场页单张缓存 market_<id>.jpg
    if files.is_empty() {
        let mkt = dir.join(format!("market_{mod_id}.jpg"));
        if mkt.metadata().map(|m| m.len() > 2048).unwrap_or(false) {
            files.push(mkt.to_string_lossy().to_string());
        }
    }
    files
}

/// 按 modId 联网补拉 GameBanana 官方预览图（最多 6 张）并写入本地缓存
pub async fn fetch_mod_previews_online(mod_id: u64, proxy_url: Option<&str>) -> AppResult<Vec<String>> {
    if mod_id == 0 {
        return Ok(Vec::new());
    }
    let existing = get_cached_previews(mod_id);
    if !existing.is_empty() {
        return Ok(existing);
    }

    let dir = preview_cache_dir();
    let none_marker = dir.join(format!("{mod_id}.none"));
    if none_marker.exists() {
        return Ok(Vec::new());
    }

    let client = build_http_client(proxy_url, 25)?;
    let url = format!("https://gamebanana.com/apiv11/Mod/{mod_id}/ProfilePage");
    let json: serde_json::Value = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await?
        .json()
        .await?;

    let mut urls = Vec::new();
    if let Some(images) = json
        .pointer("/_aPreviewMedia/_aImages")
        .and_then(|v| v.as_array())
    {
        for img in images.iter().take(6) {
            let base = img.get("_sBaseUrl").and_then(|v| v.as_str()).unwrap_or("");
            let file = img
                .get("_sFile530")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| img.get("_sFile").and_then(|v| v.as_str()))
                .unwrap_or("");
            if !base.is_empty() && !file.is_empty() {
                urls.push(format!("{}/{}", base.trim_end_matches('/'), file));
            }
        }
    }

    if urls.is_empty() {
        let _ = fs::write(&none_marker, b"no-image");
        return Ok(Vec::new());
    }

    let mut saved = Vec::new();
    for (idx, img_url) in urls.iter().enumerate() {
        if let Ok(resp) = client.get(img_url).send().await {
            if let Ok(bytes) = resp.bytes().await {
                if bytes.len() > 2048 {
                    let out = dir.join(format!("{mod_id}_{idx}.jpg"));
                    if fs::write(&out, &bytes).is_ok() {
                        saved.push(out.to_string_lossy().to_string());
                    }
                }
            }
        }
    }

    if saved.is_empty() {
        let _ = fs::write(&none_marker, b"no-image");
    }
    Ok(saved)
}

/// 下载单张市场列表预览图到缓存并返回本地绝对路径
pub async fn fetch_market_thumbnail(
    mod_id: u64,
    image_url: &str,
    proxy_url: Option<&str>,
) -> AppResult<String> {
    let dir = preview_cache_dir();
    let cache_path = dir.join(format!("market_{mod_id}.jpg"));
    if cache_path.metadata().map(|m| m.len() > 2048).unwrap_or(false) {
        return Ok(cache_path.to_string_lossy().to_string());
    }
    let alt = dir.join(format!("{mod_id}_0.jpg"));
    if alt.metadata().map(|m| m.len() > 2048).unwrap_or(false) {
        return Ok(alt.to_string_lossy().to_string());
    }

    let client = build_http_client(proxy_url, 20)?;
    let bytes = client.get(image_url).send().await?.bytes().await?;
    if bytes.len() <= 2048 {
        return Err(crate::error::AppError::Message("预览图内容无效".into()));
    }
    let tmp = dir.join(format!("market_{mod_id}_{}.tmp", uuid::Uuid::new_v4()));
    fs::write(&tmp, &bytes)?;
    fs::rename(&tmp, &cache_path)?;
    Ok(cache_path.to_string_lossy().to_string())
}
