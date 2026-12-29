use crate::config::find_in_path;
use crate::error::{AppError, AppResult};
use crate::mod_store::ModMeta;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

/// 解压压缩包至目标临时目录：.zip 优先原生解压，.7z/.rar 自动调用外部解压工具（7-Zip / Bandizip / unar / unrar）
pub fn extract_archive(archive_path: &Path, out_dir: &Path, extractor_exe: &str) -> AppResult<()> {
    if out_dir.exists() {
        let _ = fs::remove_dir_all(out_dir);
    }
    fs::create_dir_all(out_dir)?;

    let ext = archive_path
        .extension()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();

    // 1) .zip 优先用 Rust 原生解压（跨平台零外部依赖，且防止路径穿越）
    if ext == "zip" && extract_zip_native(archive_path, out_dir).is_ok() {
        if has_extracted_entries(out_dir) {
            return Ok(());
        }
    }

    // 2) 回退外部解压工具以兼容 .7z / .rar / 特殊编码 zip
    let tool = resolve_extractor(extractor_exe).ok_or_else(|| {
        AppError::Message(format!(
            "无法解压 .{ext} 压缩包：未检测到外部解压工具（7z / 7zz / bz / unar），请在「设置」页配置路径"
        ))
    })?;

    let tool_name = tool
        .file_name()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut cmd = Command::new(&tool);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    if tool_name.starts_with("bz") {
        // Bandizip CLI
        cmd.arg("x")
            .arg("-y")
            .arg(format!("-o:{}", out_dir.display()))
            .arg(archive_path);
    } else if tool_name.starts_with("unar") {
        // macOS / Linux unar
        cmd.arg("-f").arg("-o").arg(out_dir).arg(archive_path);
    } else if tool_name.starts_with("unrar") {
        let mut dst = out_dir.to_string_lossy().to_string();
        if !dst.ends_with(std::path::MAIN_SEPARATOR) {
            dst.push(std::path::MAIN_SEPARATOR);
        }
        cmd.arg("x").arg("-y").arg(archive_path).arg(dst);
    } else {
        // 7z / 7zz / 7za
        cmd.arg("x")
            .arg("-y")
            .arg(format!("-o{}", out_dir.display()))
            .arg(archive_path);
    }

    let status = cmd.status()?;
    if !status.success() && !has_extracted_entries(out_dir) {
        return Err(AppError::Message(format!(
            "外部解压工具返回失败状态（退出码 {:?}），压缩包可能损坏或需要密码",
            status.code()
        )));
    }
    if !has_extracted_entries(out_dir) {
        return Err(AppError::Message("解压后没有文件（压缩包可能损坏）".into()));
    }
    Ok(())
}

fn extract_zip_native(archive_path: &Path, out_dir: &Path) -> AppResult<()> {
    let file = File::open(archive_path)?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| AppError::Message(format!("ZIP 读取失败: {e}")))?;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::Message(format!("ZIP 条目失败: {e}")))?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let target = out_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&target)?;
            io::copy(&mut entry, &mut out)?;
        }
    }
    Ok(())
}

fn has_extracted_entries(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|mut rd| rd.next().is_some())
        .unwrap_or(false)
}

fn resolve_extractor(configured: &str) -> Option<PathBuf> {
    if !configured.trim().is_empty() {
        let p = PathBuf::from(configured.trim());
        if p.exists() {
            return Some(p);
        }
    }

    #[cfg(target_os = "windows")]
    {
        for cand in [
            r"C:\Program Files\7-Zip\7z.exe",
            r"C:\Program Files\Bandizip\bz.exe",
            r"D:\Bandizip\bz.exe",
            r"D:\7-Zip\7z.exe",
        ] {
            let p = PathBuf::from(cand);
            if p.exists() {
                return Some(p);
            }
        }
        find_in_path(&["7z.exe", "bz.exe", "7za.exe"])
    }

    #[cfg(not(target_os = "windows"))]
    {
        find_in_path(&["7zz", "7z", "7za", "unar", "unrar"])
    }
}

/// 清理跨平台非法路径字符
fn sanitize_folder_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        "Unnamed_Mod".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 把解压好的目录安装进 ModsPath（自动剥离单层外壳、处理重名、写入 .wuwa-mod-meta.json）
pub fn install_extracted_dir(
    extract_dir: &Path,
    fallback_name: &str,
    mods_path: &Path,
    meta: Option<&ModMeta>,
) -> AppResult<String> {
    fs::create_dir_all(mods_path)?;

    let entries: Vec<PathBuf> = fs::read_dir(extract_dir)?
        .filter_map(|e| e.ok().map(|x| x.path()))
        .collect();

    if entries.is_empty() {
        return Err(AppError::Message("解压目录为空".into()));
    }

    // 单层目录脱壳
    let (src_dir, raw_dest_name) = if entries.len() == 1 && entries[0].is_dir() {
        let inner = &entries[0];
        let name = inner
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| fallback_name.to_string());
        (inner.clone(), name)
    } else {
        (extract_dir.to_path_buf(), fallback_name.to_string())
    };

    let base_name = sanitize_folder_name(&raw_dest_name);
    let mut final_name = base_name.clone();
    let mut dest_dir = mods_path.join(&final_name);
    let mut n = 2u32;
    while dest_dir.exists() {
        final_name = format!("{base_name}_{n}");
        dest_dir = mods_path.join(&final_name);
        n += 1;
    }

    // 优先同盘 rename，跨盘则递归复制
    if fs::rename(&src_dir, &dest_dir).is_err() {
        copy_dir_recursive(&src_dir, &dest_dir)?;
    }

    if let Some(m) = meta {
        let meta_path = dest_dir.join(".wuwa-mod-meta.json");
        if let Ok(json) = serde_json::to_string(m) {
            let _ = fs::write(meta_path, json.as_bytes());
        }
    }

    Ok(final_name)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> AppResult<()> {
    fs::create_dir_all(dst)?;
    for entry in walkdir::WalkDir::new(src) {
        let entry = entry.map_err(|e| AppError::Message(e.to_string()))?;
        let rel = entry.path().strip_prefix(src).unwrap_or(entry.path());
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            fs::create_dir_all(&target)?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}
