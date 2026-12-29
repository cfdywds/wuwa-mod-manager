use crate::error::{AppError, AppResult};
use crate::mod_store::InstalledMod;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

/// 单个 Mod 解析出的游戏内切换快捷键（自动去重合并同一 Mod 下多个子 ini 的重复绑定）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModHotkey {
    pub id: String,
    pub section: String,
    pub label: String,
    pub raw_key: String,
    pub display_key: String,
    pub raw_back: String,
    pub display_back: String,
    pub action_type: String, // "cycle" | "hold" | "toggle" | "run"
    pub variable: String,
    pub values_count: usize,
    pub is_ui_control: bool,
    pub ini_paths: Vec<String>,
}

/// 全局快捷键总览条目（含所属 Mod 与冲突标记）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalHotkeyEntry {
    pub mod_raw_name: String,
    pub mod_name: String,
    pub group_key: String,
    pub role_label: String,
    pub hotkey: ModHotkey,
    pub conflict_with: Vec<String>,
}

/// 全局快捷键总览汇总
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyOverview {
    pub entries: Vec<GlobalHotkeyEntry>,
    pub conflict_count: usize,
    pub mods_with_keys: usize,
}

/// 常见变量名 / Section 名 -> 易读中文部位标签
fn beautify_label(section: &str, variable: &str, comment: &str) -> String {
    let clean_comment = comment.trim().trim_start_matches(';').trim();
    if !clean_comment.is_empty()
        && !clean_comment.to_lowercase().starts_with("condition")
        && !clean_comment.chars().all(|c| c == '-' || c == '=' || c == '_')
        && clean_comment.chars().count() <= 40
    {
        return clean_comment.to_string();
    }

    let raw_key_name = if !variable.is_empty() {
        variable.trim_start_matches('$').to_string()
    } else {
        section
            .strip_prefix("Key")
            .or_else(|| section.strip_prefix("key"))
            .unwrap_or(section)
            .trim()
            .to_string()
    };
    let low = raw_key_name.to_lowercase();

    let dict: &[(&str, &str)] = &[
        ("enable_mods", "Mod 总开关"),
        ("modactive", "面板显示开关"),
        ("jacket", "外套 / 夹克"),
        ("coat", "外套"),
        ("skirt", "裙子"),
        ("dress", "连衣裙 / 礼服"),
        ("panties", "内衣 / 胖次"),
        ("underwear", "内衣"),
        ("bra", "胸衣"),
        ("leotard", "连体衣"),
        ("bodysuit", "紧身衣"),
        ("bikini", "比基尼"),
        ("torso", "上身 / 躯干"),
        ("legs", "腿部"),
        ("stockings", "丝袜"),
        ("pantyhose", "裤袜"),
        ("socks", "袜子"),
        ("belt", "腰带"),
        ("face", "面部 / 表情"),
        ("hair", "发型"),
        ("hat", "帽子 / 头饰"),
        ("crown", "头冠"),
        ("veil", "头纱"),
        ("glasses", "眼镜"),
        ("mask", "面具"),
        ("gloves", "手套"),
        ("shoes", "鞋子"),
        ("boots", "靴子"),
        ("xiezi", "鞋子"),
        ("weiba", "尾巴"),
        ("tail", "尾巴"),
        ("xiuzi", "袖子"),
        ("sleeve", "袖子"),
        ("sujing", "素净 / 简化"),
        ("wing", "翅膀"),
        ("cape", "披风"),
        ("cloak", "斗篷"),
        ("collar", "项圈 / 衣领"),
        ("ribbon", "缎带"),
        ("weapon", "武器"),
        ("skeleton", "形态 / 骨骼"),
        ("small", "精简 / 尺寸切换"),
        ("nsfw", "NSFW 切换"),
        ("reset", "重置参数"),
        ("strength", "滑块微调"),
        ("boob", "身材比例切换"),
        ("butt", "臀部比例切换"),
        ("swapvar", "外观变体切换"),
        ("click", "面板点击交互"),
    ];

    for &(needle, zh) in dict {
        if low.contains(needle) {
            return format!("{zh} ({raw_key_name})");
        }
    }

    if raw_key_name.is_empty() {
        section.to_string()
    } else {
        raw_key_name
    }
}

/// 将 3DMigoto 按键表达式（如 "NO_CTRL NO_ALT VK_UP" / "no_modifiers VK_RIGHT"）格式化为人类可读标签
pub fn format_migoto_key(raw: &str) -> String {
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if tokens.is_empty() {
        return String::new();
    }

    let mut mods = Vec::new();
    let mut main_keys = Vec::new();

    for tok in tokens {
        let up = tok.to_uppercase();
        if up.starts_with("NO_") {
            continue;
        }
        match up.as_str() {
            "CTRL" | "VK_CONTROL" | "LCTRL" | "RCTRL" => {
                if !mods.contains(&"Ctrl") {
                    mods.push("Ctrl");
                }
            }
            "ALT" | "VK_MENU" | "LALT" | "RALT" => {
                if !mods.contains(&"Alt") {
                    mods.push("Alt");
                }
            }
            "SHIFT" | "VK_SHIFT" | "LSHIFT" | "RSHIFT" => {
                if !mods.contains(&"Shift") {
                    mods.push("Shift");
                }
            }
            "VK_UP" | "UP" => main_keys.push("↑".to_string()),
            "VK_DOWN" | "DOWN" => main_keys.push("↓".to_string()),
            "VK_LEFT" | "LEFT" => main_keys.push("←".to_string()),
            "VK_RIGHT" | "RIGHT" => main_keys.push("→".to_string()),
            "VK_LBUTTON" => main_keys.push("鼠标左键".to_string()),
            "VK_RBUTTON" => main_keys.push("鼠标右键".to_string()),
            "VK_MBUTTON" => main_keys.push("鼠标中键".to_string()),
            "VK_SPACE" | "SPACE" => main_keys.push("Space".to_string()),
            "VK_TAB" | "TAB" => main_keys.push("Tab".to_string()),
            "VK_RETURN" | "ENTER" => main_keys.push("Enter".to_string()),
            "VK_BACK" | "BACKSPACE" => main_keys.push("Backspace".to_string()),
            "VK_ESCAPE" | "ESC" => main_keys.push("Esc".to_string()),
            "VK_OEM_4" => main_keys.push("[".to_string()),
            "VK_OEM_6" => main_keys.push("]".to_string()),
            "VK_OEM_1" => main_keys.push(";".to_string()),
            "VK_OEM_7" => main_keys.push("'".to_string()),
            "VK_OEM_COMMA" => main_keys.push(",".to_string()),
            "VK_OEM_PERIOD" => main_keys.push(".".to_string()),
            "VK_OEM_2" => main_keys.push("/".to_string()),
            "VK_OEM_3" => main_keys.push("`".to_string()),
            "VK_OEM_MINUS" => main_keys.push("-".to_string()),
            "VK_OEM_PLUS" => main_keys.push("=".to_string()),
            other => {
                if let Some(num) = other.strip_prefix("VK_NUMPAD") {
                    main_keys.push(format!("Num{num}"));
                } else if let Some(rest) = other.strip_prefix("VK_") {
                    main_keys.push(rest.to_string());
                } else if other.len() == 1 {
                    main_keys.push(other.to_string());
                } else {
                    main_keys.push(tok.to_uppercase());
                }
            }
        }
    }

    let mut parts: Vec<String> = mods.into_iter().map(|s| s.to_string()).collect();
    parts.extend(main_keys);
    parts.join(" + ")
}

fn is_ui_key(ini_rel: &str, raw_key: &str, section: &str) -> bool {
    let low_ini = ini_rel.to_lowercase();
    let low_key = raw_key.to_lowercase();
    let low_sec = section.to_lowercase();
    low_key.contains("lbutton")
        || low_key.contains("rbutton")
        || low_key.contains("mbutton")
        || low_ini.contains("out ui")
        || low_ini.ends_with("ui.ini")
        || low_sec.starts_with("keyclick")
}

/// 扫描单个 Mod 目录下所有活跃 `.ini` 中的 `[Key...]` 快捷键定义
pub fn scan_mod_hotkeys(mod_dir: &Path) -> Vec<ModHotkey> {
    if !mod_dir.exists() {
        return Vec::new();
    }

    // 按 (section_lower, display_key, variable) 合并同 Mod 下多份子 ini 的相同按键定义
    let mut merged: BTreeMap<(String, String, String), ModHotkey> = BTreeMap::new();

    for entry in WalkDir::new(mod_dir).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        if !ext.eq_ignore_ascii_case("ini") {
            continue;
        }
        let fname = path
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if fname.starts_with("disabled") || fname.ends_with(".bak") {
            continue;
        }

        let Ok(content) = fs::read_to_string(path) else {
            continue;
        };
        let rel = path
            .strip_prefix(mod_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");

        parse_ini_hotkeys(&content, &rel, &mut merged);
    }

    let mut list: Vec<ModHotkey> = merged.into_values().collect();
    // 服装/形态切换键排前面，UI 鼠标交互键排后面
    list.sort_by(|a, b| {
        a.is_ui_control
            .cmp(&b.is_ui_control)
            .then_with(|| a.display_key.cmp(&b.display_key))
            .then_with(|| a.section.cmp(&b.section))
    });
    list
}

fn parse_ini_hotkeys(
    content: &str,
    rel_path: &str,
    merged: &mut BTreeMap<(String, String, String), ModHotkey>,
) {
    struct Draft {
        section: String,
        comment: String,
        raw_key: String,
        raw_back: String,
        action_type: String,
        variable: String,
        values_count: usize,
    }

    let flush = |draft: Option<Draft>,
                 merged: &mut BTreeMap<(String, String, String), ModHotkey>| {
        let Some(d) = draft else { return };
        if d.raw_key.trim().is_empty() {
            return;
        }
        let disp_key = format_migoto_key(&d.raw_key);
        if disp_key.is_empty() {
            return;
        }
        let disp_back = format_migoto_key(&d.raw_back);
        let dedup_key = (
            d.section.to_lowercase(),
            disp_key.clone(),
            d.variable.to_lowercase(),
        );

        if let Some(existing) = merged.get_mut(&dedup_key) {
            if !existing.ini_paths.contains(&rel_path.to_string()) {
                existing.ini_paths.push(rel_path.to_string());
            }
            return;
        }

        let ui_ctrl = is_ui_key(rel_path, &d.raw_key, &d.section);
        let label = beautify_label(&d.section, &d.variable, &d.comment);
        let id = format!("{}::{}", d.section, disp_key);
        merged.insert(
            dedup_key,
            ModHotkey {
                id,
                section: d.section,
                label,
                raw_key: d.raw_key,
                display_key: disp_key,
                raw_back: d.raw_back,
                display_back: disp_back,
                action_type: if d.action_type.is_empty() {
                    "cycle".into()
                } else {
                    d.action_type
                },
                variable: d.variable,
                values_count: d.values_count,
                is_ui_control: ui_ctrl,
                ini_paths: vec![rel_path.to_string()],
            },
        );
    };

    let mut cur: Option<Draft> = None;
    let mut prev_comment = String::new();

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            prev_comment.clear();
            continue;
        }
        if line.starts_with(';') {
            if let Some(d) = cur.as_mut() {
                if d.comment.is_empty() {
                    let c = line.trim_start_matches(';').trim();
                    if !c.to_lowercase().starts_with("condition")
                        && !c.chars().all(|ch| ch == '-' || ch == '=')
                    {
                        d.comment = c.to_string();
                    }
                }
            } else {
                prev_comment = line.trim_start_matches(';').trim().to_string();
            }
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') {
            flush(cur.take(), merged);
            let sec = line[1..line.len() - 1].trim();
            if sec
                .as_bytes()
                .get(..3)
                .is_some_and(|b| b.eq_ignore_ascii_case(b"key"))
            {
                cur = Some(Draft {
                    section: sec.to_string(),
                    comment: prev_comment.clone(),
                    raw_key: String::new(),
                    raw_back: String::new(),
                    action_type: String::new(),
                    variable: String::new(),
                    values_count: 0,
                });
            }
            prev_comment.clear();
            continue;
        }

        prev_comment.clear();
        let Some(d) = cur.as_mut() else { continue };

        // 剥离行尾注释
        let clean = line.split(';').next().unwrap_or(line).trim();
        let Some((lhs, rhs)) = clean.split_once('=') else {
            continue;
        };
        let k = lhs.trim();
        let v = rhs.trim();
        let k_low = k.to_lowercase();

        match k_low.as_str() {
            "key" => d.raw_key = v.to_string(),
            "back" => d.raw_back = v.to_string(),
            "type" => d.action_type = v.to_lowercase(),
            "run" => {
                if d.action_type.is_empty() {
                    d.action_type = "run".into();
                }
                if d.variable.is_empty() {
                    d.variable = v.to_string();
                }
            }
            "condition" | "wrap" | "delay" | "release_delay" | "smart" => {}
            _ => {
                if k.starts_with('$') && d.variable.is_empty() {
                    d.variable = k.to_string();
                    d.values_count = v.split(',').filter(|s| !s.trim().is_empty()).count();
                }
            }
        }
    }

    flush(cur.take(), merged);
}

/// 在线修改指定 Mod 对应 Section 的快捷键（自动创建 .ini.bak 备份，原子更新所有关联子 ini）
pub fn update_mod_hotkey(
    mods_path: &Path,
    raw_name: &str,
    section: &str,
    ini_paths: &[String],
    new_raw_key: &str,
) -> AppResult<String> {
    let trimmed_key = new_raw_key.trim();
    if trimmed_key.is_empty() {
        return Err(AppError::Message("新快捷键不能为空".into()));
    }
    let mod_dir = mods_path.join(raw_name);
    if !mod_dir.exists() {
        return Err(AppError::Message("找不到对应的 Mod 目录".into()));
    }

    let mut updated_files = 0usize;
    let target_header = format!("[{}]", section.to_lowercase());

    for rel in ini_paths {
        let full = mod_dir.join(rel);
        if !full.exists() {
            continue;
        }
        let original = fs::read_to_string(&full)?;
        let line_ending = if original.contains("\r\n") { "\r\n" } else { "\n" };

        let mut in_target = false;
        let mut changed = false;
        let mut out_lines = Vec::new();

        for line in original.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                in_target = trimmed.to_lowercase() == target_header;
                out_lines.push(line.to_string());
                continue;
            }
            if in_target {
                if let Some((lhs, _)) = trimmed.split_once('=') {
                    if lhs.trim().eq_ignore_ascii_case("key") && !changed {
                        out_lines.push(format!("key = {trimmed_key}"));
                        changed = true;
                        continue;
                    }
                }
            }
            out_lines.push(line.to_string());
        }

        if changed {
            // 首次修改前自动备份原始 .ini，方便随时还原
            let bak = full.with_extension("ini.bak");
            if !bak.exists() {
                let _ = fs::write(&bak, original.as_bytes());
            }
            let mut next_content = out_lines.join(line_ending);
            if original.ends_with('\n') {
                next_content.push_str(line_ending);
            }
            fs::write(&full, next_content.as_bytes())?;
            updated_files += 1;
        }
    }

    if updated_files == 0 {
        return Err(AppError::Message(format!(
            "未在 .ini 文件中找到 [{section}] 的 key 定义"
        )));
    }

    Ok(format!(
        "已将 [{section}] 快捷键修改为「{}」（已同步更新 {updated_files} 个 ini，首次已自动备份 .bak）—— 回游戏按 F10 重载生效",
        format_migoto_key(trimmed_key)
    ))
}

/// 汇总所有当前“已生效” Mod 的游戏内快捷键，并自动检测同角色或全局撞车按键
pub fn build_hotkey_overview(mods: &[InstalledMod]) -> HotkeyOverview {
    let mut raw_entries: Vec<GlobalHotkeyEntry> = Vec::new();
    let mut mods_with_keys = 0usize;

    // 统计非 UI 控制键的按键占用，用于冲突检测
    let mut key_users: HashMap<String, Vec<(String, String)>> = HashMap::new(); // normalizedKey -> [(groupKey, modName)]

    for m in mods.iter().filter(|m| m.enabled) {
        if m.hotkeys.is_empty() {
            continue;
        }
        mods_with_keys += 1;
        let role_label = if !m.role_zh.is_empty() {
            m.role_zh.clone()
        } else if !m.role_en.is_empty() {
            m.role_en.clone()
        } else {
            "全局".to_string()
        };

        for hk in &m.hotkeys {
            if !hk.is_ui_control {
                key_users
                    .entry(hk.display_key.to_uppercase())
                    .or_default()
                    .push((m.group_key.clone(), m.name.clone()));
            }
            raw_entries.push(GlobalHotkeyEntry {
                mod_raw_name: m.raw_name.clone(),
                mod_name: m.name.clone(),
                group_key: m.group_key.clone(),
                role_label: role_label.clone(),
                hotkey: hk.clone(),
                conflict_with: Vec::new(),
            });
        }
    }

    // 判定冲突：同一按键在全局 Mod 与其它 Mod 之间，或同一角色的两个不同 Mod 之间撞车
    let mut conflict_count = 0usize;
    for entry in &mut raw_entries {
        if entry.hotkey.is_ui_control {
            continue;
        }
        if let Some(users) = key_users.get(&entry.hotkey.display_key.to_uppercase()) {
            let mut others = Vec::new();
            for (gkey, mname) in users {
                if mname == &entry.mod_name {
                    continue;
                }
                let overlaps = gkey == "misc"
                    || entry.group_key == "misc"
                    || gkey == &entry.group_key;
                if overlaps && !others.contains(mname) {
                    others.push(mname.clone());
                }
            }
            if !others.is_empty() {
                conflict_count += 1;
                entry.conflict_with = others;
            }
        }
    }

    HotkeyOverview {
        entries: raw_entries,
        conflict_count,
        mods_with_keys,
    }
}
