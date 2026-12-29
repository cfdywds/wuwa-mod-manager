use crate::config::CustomRoleEntry;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// 角色选项（用于前端下拉列表、手动归类与新角色管理）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleOption {
    pub en: String,
    pub zh: String,
    pub display: String,
    pub source: String, // "builtin" | "gamebanana" | "local_meta" | "user"
    pub aliases: Vec<String>,
    pub online_count: Option<u64>,
}

/// 角色识别结果
#[derive(Debug, Clone, Default)]
pub struct RoleMatch {
    pub en: String,
    pub zh: String,
}

/// 内置角色英文名 -> 中文名（1.0 ~ 3.0+ 全部角色映射）
pub fn builtin_char_zh() -> &'static HashMap<&'static str, &'static str> {
    static MAP: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    MAP.get_or_init(|| {
        HashMap::from([
            ("Yangyang", "秧秧"),
            ("Chixia", "炽霞"),
            ("Baizhi", "白芷"),
            ("Yuanwu", "渊武"),
            ("Taoqi", "桃祈"),
            ("Sanhua", "散华"),
            ("Danjin", "丹瑾"),
            ("Aalto", "秋水"),
            ("Mortefi", "莫特斐"),
            ("Encore", "安可"),
            ("Verina", "维里奈"),
            ("Calcharo", "卡卡罗"),
            ("Jianxin", "鉴心"),
            ("Lingyang", "凌阳"),
            ("Jiyan", "忌炎"),
            ("Yinlin", "吟霖"),
            ("Jinhsi", "今汐"),
            ("Changli", "长离"),
            ("Zhezhi", "折枝"),
            ("Xiangli Yao", "相里要"),
            ("Shorekeeper", "守岸人"),
            ("Youhu", "釉瑚"),
            ("Camellya", "椿"),
            ("Lumi", "灯灯"),
            ("Carlotta", "珂莱塔"),
            ("Roccia", "洛可可"),
            ("Brant", "布兰特"),
            ("Phoebe", "菲比"),
            ("Cantarella", "坎特蕾拉"),
            ("Zani", "赞妮"),
            ("Ciaccona", "恰空"),
            ("Cartethyia", "卡提希娅"),
            ("Lupa", "露帕"),
            ("Phrolova", "弗洛洛"),
            ("Augusta", "奥古斯塔"),
            ("Iuno", "尤诺"),
            ("Galbrena", "嘉贝莉娜"),
            ("Chisa", "千咲"),
            ("Qingxiao", "青霄"),
            ("Hiyuki", "绯雪"),
            ("Suisui", "穗穗"),
            ("Aemeath", "爱弥斯"),
            ("Rover Female", "漂泊者(女)"),
            ("Rover Male", "漂泊者(男)"),
            // 3.0+ 角色补齐
            ("Mornye", "莫宁"),
            ("Lynae", "琳奈"),
            ("Luuk Herssen", "陆·赫斯"),
            ("Sigrika", "西格莉卡"),
            ("Denia", "达妮娅"),
            ("Lucilla", "洛瑟菈"),
            ("Qiuyuan", "仇远"),
            ("Buling", "卜灵"),
            ("Yangyang: Xuanling", "秧秧·玄翎"),
            ("NPCs & Entities", "NPC 与实体"),
            ("Lucy", "露西"),
            ("Rebecca", "丽贝卡"),
            ("Jingran", "景燃"),
            ("Hsin", "心月狐"),
            ("Suoming", ""),
        ])
    })
}

/// 常见中文异写 / 简称 -> 英文角色名
const ZH_ALIASES: &[(&str, &str)] = &[
    ("清宵", "Qingxiao"),
    ("清霄", "Qingxiao"),
    ("心月狐", "Hsin"),
    ("绯雪", "Hiyuki"),
    ("穗穗", "Suisui"),
    ("今汐", "Jinhsi"),
    ("长离", "Changli"),
    ("椿", "Camellya"),
    ("守岸人", "Shorekeeper"),
    ("吟霖", "Yinlin"),
    ("珂莱塔", "Carlotta"),
    ("菲比", "Phoebe"),
    ("赞妮", "Zani"),
    ("卡提希娅", "Cartethyia"),
    ("尤诺", "Iuno"),
    ("爱弥斯", "Aemeath"),
    ("千咲", "Chisa"),
    ("弗洛洛", "Phrolova"),
    ("坎特蕾拉", "Cantarella"),
    ("莫宁", "Mornye"),
    ("琳奈", "Lynae"),
    ("西格莉卡", "Sigrika"),
    ("达妮娅", "Denia"),
    ("洛瑟菈", "Lucilla"),
    ("仇远", "Qiuyuan"),
    ("卜灵", "Buling"),
    ("陆赫斯", "Luuk Herssen"),
    ("陆•赫斯", "Luuk Herssen"),
    ("秧秧玄翎", "Yangyang: Xuanling"),
    ("玄翎", "Yangyang: Xuanling"),
    ("carthethyia", "Cartethyia"),
    ("femalerover", "Rover Female"),
    ("rovertfemale", "Rover Female"),
    ("rover f", "Rover Female"),
    ("malerover", "Rover Male"),
    ("rover m", "Rover Male"),
];

pub fn root_category_zh(root: &str) -> String {
    match root {
        "Skins" => "角色",
        "UI" => "界面",
        "Other/Misc" | "Other" | "Misc" => "其他",
        "Sounds" => "音效",
        "Music" => "音乐",
        "Maps" => "地图",
        "Backgrounds" => "背景",
        "Textures" => "贴图",
        "Weapons" => "武器",
        "Tools" => "工具",
        other => other,
    }
    .to_string()
}

pub const STYLE_RULES: &[(&str, &[&str])] = &[
    ("界面 - 指针", &["cursor", "pointer", "crosshair"]),
    (
        "界面 - 背景",
        &["wallpaper", "background", "loading", "splash", "mainmenu", "title screen"],
    ),
    (
        "界面 - UI",
        &[
            "ui", "menu", "backpack", "guidebook", "store", "team", "hud", "interface", "panel",
            "icon", "toggle hud",
        ],
    ),
    (
        "其他 / 工具",
        &[
            "tool", "shader", "texture pack", "remover", "remove transparency", "preset",
            "rabbitfx", "orfix",
        ],
    ),
    (
        "角色 - 成人向",
        &["nsfw", "lewd", "uncensored", "r18", "erotic", "nude", "naked", "pantsu", "hentai"],
    ),
    (
        "角色 - 身材调整",
        &[
            "thicc", "slider", "breast", "belly", "curvy", "chubby", "pregnant", "pregnancy",
            "body", "physic",
        ],
    ),
    (
        "角色 - 泳装夏日",
        &["swimsuit", "bikini", "summer", "beach", "pool", "swimwear", "vacation", "gala"],
    ),
    (
        "角色 - 制服",
        &[
            "uniform", "combat", "school", "nurse", "office", "military", "police", "suit",
            "bustier",
        ],
    ),
    (
        "角色 - 和风国风",
        &[
            "kimono", "yukata", "cheongsam", "hanfu", "qipao", "traditional", "national",
            "chinese", "china", "国韵", "含芳", "点绛唇",
        ],
    ),
    (
        "角色 - 女仆兔女郎",
        &["maid", "bunny", "servant", "catgirl", "foxgirl", "cat girl"],
    ),
    (
        "角色 - 礼服婚纱",
        &["dress", "gown", "wedding", "bride", "elegant", "formal", "evening", "礼服"],
    ),
    ("角色 - 哥特暗黑", &["gothic", "goth", "dark", "punk", "vampire", "恶堕"]),
    (
        "角色 - 幻想魔法",
        &["witch", "magic", "fantasy", "angel", "demon", "fairy", "elf", "devil", "succubus"],
    ),
    (
        "角色 - 休闲日常",
        &["casual", "daily", "simple", "home", "pajama", "sweater", "hoodie"],
    ),
];

const WORD_ZH: &[(&str, &str)] = &[
    ("Summer", "夏日"), ("Winter", "冬季"), ("Spring", "春日"), ("Autumn", "秋日"), ("Fall", "秋季"),
    ("Lunar", "月"), ("Eve", "前夕"), ("Night", "夜"), ("Morning", "清晨"), ("Evening", "傍晚"),
    ("New", "新"), ("Year", "年"), ("Day", "日"), ("Dawn", "黎明"), ("Dusk", "黄昏"),
    ("Party", "派对"), ("Gala", "盛会"), ("Festival", "节日"), ("Carnival", "嘉年华"),
    ("Christmas", "圣诞"), ("Halloween", "万圣节"), ("Valentine", "情人节"),
    ("Beach", "海滩"), ("Pool", "泳池"), ("Resort", "度假"), ("Vacation", "假期"), ("Holiday", "假日"),
    ("Wedding", "婚礼"), ("Birthday", "生日"), ("Anniversary", "周年"),
    ("Swimsuit", "泳装"), ("Bikini", "比基尼"), ("Apron", "围裙"),
    ("Dress", "连衣裙"), ("Gown", "礼服"), ("Skirt", "短裙"), ("Shirt", "衬衫"), ("Blouse", "女衬衫"),
    ("Uniform", "制服"), ("Combat", "战斗"), ("Suit", "西装"), ("Outfit", "服装"), ("Costume", "服装"),
    ("Clothes", "衣服"), ("Clothing", "服装"), ("Jacket", "夹克"), ("Coat", "外套"),
    ("Sweater", "毛衣"), ("Hoodie", "连帽衫"), ("Pajama", "睡衣"), ("Pajamas", "睡衣"),
    ("Lingerie", "内衣"), ("Underwear", "内衣"), ("Bra", "胸罩"), ("Panties", "内裤"), ("Panty", "内裤"),
    ("Stockings", "丝袜"), ("Socks", "袜子"), ("Sock", "袜子"), ("Garter", "吊带"),
    ("Kimono", "和服"), ("Yukata", "浴衣"), ("Cheongsam", "旗袍"), ("Qipao", "旗袍"), ("Hanfu", "汉服"),
    ("Maid", "女仆"), ("Nurse", "护士"), ("Office", "办公"), ("School", "校服"),
    ("Gym", "健身"), ("Sport", "运动"), ("Sports", "运动"), ("Sporty", "运动"),
    ("Casual", "休闲"), ("Formal", "正装"), ("Elegant", "优雅"), ("Vintage", "复古"),
    ("Traditional", "传统"), ("National", "国风"), ("Modern", "现代"), ("Classic", "经典"),
    ("Bride", "新娘"), ("Swimwear", "泳装"), ("Bodysuit", "紧身衣"), ("Corset", "束腰"),
    ("Gothic", "哥特"), ("Goth", "哥特"), ("Punk", "朋克"), ("Cyber", "赛博"), ("Steampunk", "蒸汽朋克"),
    ("Witch", "女巫"), ("Succubus", "魅魔"), ("Angel", "天使"), ("Demon", "恶魔"), ("Devil", "恶魔"),
    ("Ninja", "忍者"), ("Samurai", "武士"), ("Knight", "骑士"), ("Pirate", "海盗"),
    ("Bunny", "兔女郎"), ("Cat", "猫娘"), ("Fox", "狐"), ("Wolf", "狼"), ("Dragon", "龙"),
    ("Fairy", "精灵"), ("Elf", "精灵"), ("Vampire", "吸血鬼"), ("Ghost", "幽灵"),
    ("Magic", "魔法"), ("Fantasy", "奇幻"), ("Future", "未来"), ("Retro", "复古"),
    ("Black", "黑"), ("White", "白"), ("Red", "红"), ("Blue", "蓝"), ("Green", "绿"),
    ("Yellow", "黄"), ("Pink", "粉"), ("Purple", "紫"), ("Orange", "橙"), ("Gray", "灰"),
    ("Grey", "灰"), ("Gold", "金"), ("Silver", "银"), ("Brown", "棕"), ("Cyan", "青"),
    ("Sexy", "性感"), ("Cute", "可爱"), ("Beautiful", "美丽"), ("Hot", "热辣"), ("Cool", "酷"),
    ("Noble", "高贵"), ("Simple", "简约"), ("Thicc", "丰满"), ("Curvy", "曲线"), ("Chubby", "微胖"),
    ("Transparent", "透明"), ("Translucent", "半透明"), ("Glossy", "光泽"), ("Shiny", "闪亮"),
    ("Dark", "暗"), ("Light", "浅"), ("Bright", "亮"), ("Long", "长"), ("Short", "短"),
    ("Skin", "皮肤"), ("Set", "套装"), ("Pack", "包"), ("Version", "版本"), ("Ver", "版"),
    ("Mod", "模组"), ("Fix", "修复"), ("Fixed", "修复"), ("Update", "更新"), ("Updated", "更新"),
    ("Beta", "测试版"), ("Demo", "演示版"), ("Final", "最终版"), ("Full", "完整版"),
    ("Toggle", "可切换"), ("Switch", "切换"), ("Switching", "切换"), ("Animated", "动画"),
    ("Custom", "自定义"), ("Extra", "额外"), ("Alternative", "替换"), ("Alt", "替换"),
    ("NSFW", "成人"), ("SFW", "全年龄"),
    ("Weapon", "武器"), ("Sword", "剑"), ("Bow", "弓"), ("Staff", "法杖"),
    ("Hair", "发型"), ("Face", "脸型"), ("Makeup", "妆容"), ("Eye", "眼睛"),
    ("UI", "界面"), ("Cursor", "指针"), ("Backpack", "背包"), ("Guidebook", "图鉴"),
    ("Loading", "加载"), ("Screen", "画面"), ("Title", "标题"), ("Portrait", "立绘"),
    ("Remake", "重制"), ("Remaster", "重制"), ("Redux", "重制"), ("Port", "移植"),
    ("Male", "男"), ("Female", "女"), ("Boy", "男孩"), ("Girl", "女孩"),
    ("Floral", "花卉"), ("Lewd", "色情"), ("Order", "风格"), ("OG", "原版"), ("Waves", "波浪"),
    ("Scarf", "围巾"), ("Gloves", "手套"), ("Boots", "靴子"), ("Shoes", "鞋"), ("Heels", "高跟鞋"),
    ("Ribbon", "缎带"), ("Lace", "蕾丝"), ("Frill", "荷叶边"), ("Silk", "丝绸"), ("Satin", "缎面"),
    ("Leather", "皮革"), ("Denim", "牛仔"), ("Mesh", "网纱"), ("Veil", "头纱"), ("Bloomers", "灯笼裤"),
    ("Crown", "王冠"), ("Tiara", "头冠"), ("Earring", "耳环"), ("Necklace", "项链"), ("Ring", "戒指"),
    ("Choker", "项圈"), ("Collar", "衣领"), ("Tail", "尾巴"), ("Wing", "翅膀"), ("Horn", "角"),
    ("Flower", "花"), ("Rose", "玫瑰"), ("Lily", "百合"), ("Sakura", "樱花"), ("Cherry", "樱花"),
    ("Star", "星"), ("Moon", "月"), ("Sun", "日"), ("Sky", "天空"), ("Sea", "海"), ("Ocean", "海洋"),
    ("Fire", "火"), ("Ice", "冰"), ("Snow", "雪"), ("Rain", "雨"), ("Wind", "风"), ("Thunder", "雷"),
    ("Shadow", "影"), ("Blood", "血"), ("Death", "死亡"), ("Life", "生命"), ("Soul", "灵魂"),
    ("Queen", "女王"), ("Princess", "公主"), ("Lady", "女士"), ("Miss", "小姐"), ("Lord", "领主"),
    ("Deluxe", "豪华"), ("Premium", "高级"), ("Ultimate", "终极"), ("Special", "特别"),
    ("Exclusive", "限定"), ("Limited", "限定"), ("Rare", "稀有"), ("Legend", "传说"),
    ("Collection", "合集"), ("Complete", "完整"), ("Fullset", "全套"), ("Bundle", "合集"),
    ("Removable", "可移除"), ("Optional", "可选"), ("Variants", "变体"), ("Variant", "变体"),
    ("Beauty", "美人"), ("Style", "风格"), ("Theme", "主题"), ("Look", "造型"),
    ("Dancer", "舞者"), ("Dance", "舞蹈"), ("Song", "歌"), ("Music", "音乐"),
];

fn compiled_word_regexes() -> &'static Vec<(Regex, &'static str)> {
    static REGS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    REGS.get_or_init(|| {
        WORD_ZH
            .iter()
            .filter_map(|&(en, zh)| {
                let pat = format!(r"(?i)\b{}\b", regex::escape(en));
                Regex::new(&pat).ok().map(|r| (r, zh))
            })
            .collect()
    })
}

fn contains_ascii_word(haystack_lower: &str, needle_lower: &str) -> bool {
    let bytes = haystack_lower.as_bytes();
    let nlen = needle_lower.len();
    if nlen == 0 || bytes.len() < nlen {
        return false;
    }
    let mut start = 0;
    while let Some(pos) = haystack_lower[start..].find(needle_lower) {
        let abs = start + pos;
        let left_ok = abs == 0 || !bytes[abs - 1].is_ascii_alphabetic();
        let right_idx = abs + nlen;
        let right_ok = right_idx >= bytes.len() || !bytes[right_idx].is_ascii_alphabetic();
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

/// 动态维护：内置角色表 ∪ 持久化自发现/用户角色表 ∪ 线上同步分类
#[derive(Debug, Clone)]
pub struct RoleClassifier {
    zh_map: HashMap<String, String>,
    source_map: HashMap<String, String>,
    aliases_map: HashMap<String, Vec<String>>,
    all_en: Vec<String>,
    all_en_by_len: Vec<String>,
    zh_by_len: Vec<(String, String)>,
    custom_aliases: Vec<(String, String)>, // (alias, en)
}

impl Default for RoleClassifier {
    fn default() -> Self {
        Self::build(&[], &[])
    }
}

impl RoleClassifier {
    pub fn build(online_chars: &[String], custom_roles: &[CustomRoleEntry]) -> Self {
        let builtin = builtin_char_zh();
        let mut zh_map: HashMap<String, String> = HashMap::new();
        let mut source_map: HashMap<String, String> = HashMap::new();
        let mut aliases_map: HashMap<String, Vec<String>> = HashMap::new();
        let mut seen = HashSet::new();
        let mut all_en = Vec::new();

        // 1) 内置角色表
        for (&en, &zh) in builtin {
            let k = en.to_string();
            zh_map.insert(k.clone(), zh.to_string());
            source_map.insert(k.clone(), "builtin".to_string());
            if seen.insert(k.clone()) {
                all_en.push(k);
            }
        }

        // 2) 持久化自发现 / 用户自定义角色（可覆写中文译名并追加别名）
        for cr in custom_roles {
            let en = cr.en.trim();
            if en.is_empty() {
                continue;
            }
            let k = en.to_string();
            if !cr.zh.trim().is_empty() || !zh_map.contains_key(&k) {
                zh_map.insert(k.clone(), cr.zh.trim().to_string());
            }
            if !source_map.contains_key(&k) {
                source_map.insert(k.clone(), cr.source.clone());
            }
            if !cr.aliases.is_empty() {
                aliases_map.insert(k.clone(), cr.aliases.clone());
            }
            if seen.insert(k.clone()) {
                all_en.push(k);
            }
        }

        // 3) 线上同步的最新分类
        for en in online_chars {
            let trimmed = en.trim();
            if trimmed.is_empty() {
                continue;
            }
            let k = trimmed.to_string();
            zh_map.entry(k.clone()).or_default();
            source_map
                .entry(k.clone())
                .or_insert_with(|| "gamebanana".to_string());
            if seen.insert(k.clone()) {
                all_en.push(k);
            }
        }

        let mut all_en_by_len = all_en.clone();
        all_en_by_len.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));

        let mut zh_by_len: Vec<(String, String)> = zh_map
            .iter()
            .filter(|(_, zh)| zh.chars().count() >= 2)
            .map(|(en, zh)| (en.clone(), zh.clone()))
            .collect();
        zh_by_len.sort_by(|a, b| b.1.chars().count().cmp(&a.1.chars().count()));

        let mut custom_aliases = Vec::new();
        for (en, list) in &aliases_map {
            for a in list {
                let at = a.trim();
                if !at.is_empty() {
                    custom_aliases.push((at.to_string(), en.clone()));
                }
            }
        }
        custom_aliases.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));

        Self {
            zh_map,
            source_map,
            aliases_map,
            all_en,
            all_en_by_len,
            zh_by_len,
            custom_aliases,
        }
    }

    pub fn is_known(&self, en: &str) -> bool {
        self.all_en.iter().any(|x| x.eq_ignore_ascii_case(en))
    }

    pub fn lookup_zh(&self, en: &str) -> String {
        self.zh_map.get(en).cloned().unwrap_or_default()
    }

    pub fn list_options(&self) -> Vec<RoleOption> {
        let mut sorted = self.all_en.clone();
        sorted.sort();
        sorted
            .into_iter()
            .map(|en| {
                let zh = self.lookup_zh(&en);
                let display = if zh.is_empty() {
                    en.clone()
                } else {
                    format!("{zh} ({en})")
                };
                let source = self
                    .source_map
                    .get(&en)
                    .cloned()
                    .unwrap_or_else(|| "builtin".into());
                let aliases = self.aliases_map.get(&en).cloned().unwrap_or_default();
                RoleOption {
                    en,
                    zh,
                    display,
                    source,
                    aliases,
                    online_count: None,
                }
            })
            .collect()
    }

    pub fn detect_role(&self, name: &str) -> RoleMatch {
        if name.trim().is_empty() {
            return RoleMatch::default();
        }
        let lower = name.to_lowercase();
        let no_space: String = lower.chars().filter(|c| !c.is_whitespace()).collect();

        // 0) 用户自定义别名最优先
        for (alias, en) in &self.custom_aliases {
            if name.contains(alias.as_str()) || lower.contains(&alias.to_lowercase()) {
                let zh = self.lookup_zh(en);
                return RoleMatch {
                    en: en.clone(),
                    zh: if zh.is_empty() { alias.clone() } else { zh },
                };
            }
        }

        // 1) 英文角色名（长名优先，含自发现新角色）
        for en in &self.all_en_by_len {
            let k = en.to_lowercase();
            let zh = self.lookup_zh(en);
            if contains_ascii_word(&lower, &k) {
                return RoleMatch { en: en.clone(), zh };
            }
            let k_no_space: String = k.chars().filter(|c| !c.is_whitespace()).collect();
            if k_no_space.len() >= 4 && no_space.contains(&k_no_space) {
                return RoleMatch { en: en.clone(), zh };
            }
        }

        // 2) 内置中文异写与常见拼写别名
        for &(alias, en) in ZH_ALIASES {
            if name.contains(alias) || lower.contains(alias) {
                let zh = self.lookup_zh(en);
                return RoleMatch {
                    en: en.to_string(),
                    zh: if zh.is_empty() { alias.to_string() } else { zh },
                };
            }
        }

        // 3) 标准中文角色名（按长度降序）
        for (en, zh) in &self.zh_by_len {
            if name.contains(zh.as_str()) {
                return RoleMatch {
                    en: en.clone(),
                    zh: zh.clone(),
                };
            }
        }

        RoleMatch::default()
    }
}

pub fn build_group_key(role_en: &str, role_zh: &str, raw_name: &str) -> String {
    let base = if !role_en.is_empty() {
        format!("char:{role_en}")
    } else if !role_zh.is_empty() {
        format!("char:{role_zh}")
    } else {
        return "misc".to_string();
    };

    let low = raw_name.to_lowercase();
    if low.contains("mecha") || raw_name.contains("机兵") || raw_name.contains("机甲") {
        return format!("{base}:mecha");
    }
    if contains_ascii_word(&low, "weapon")
        || contains_ascii_word(&low, "spear")
        || contains_ascii_word(&low, "sword")
        || contains_ascii_word(&low, "gun")
        || raw_name.contains("武器")
        || raw_name.contains("长枪")
        || raw_name.contains("迅刀")
    {
        return format!("{base}:weapon");
    }
    base
}

pub fn detect_style(name: &str, root_cat: &str) -> String {
    let low = name.to_lowercase();
    for &(style, keywords) in STYLE_RULES {
        for &kw in keywords {
            if kw.is_ascii() {
                if contains_ascii_word(&low, kw) {
                    return style.to_string();
                }
            } else if name.contains(kw) {
                return style.to_string();
            }
        }
    }
    match root_cat {
        "Skins" => "角色 - 皮肤",
        "UI" => "界面 - UI",
        "Other/Misc" => "其他 / 工具",
        _ => "未分类",
    }
    .to_string()
}

pub fn has_chinese(s: &str) -> bool {
    s.chars().any(|c| ('\u{4e00}'..='\u{9fa5}').contains(&c))
}

pub fn translate_mod_name(name: &str, cat: &str, cat_zh: &str) -> String {
    if name.trim().is_empty() || has_chinese(name) {
        return String::new();
    }

    let mut t = name.replace(['_', '.'], " ");

    if !cat_zh.is_empty() && !cat.is_empty() {
        let loose = cat
            .chars()
            .map(|c| regex::escape(&c.to_string()))
            .collect::<Vec<_>>()
            .join(r"\s*");
        if let Ok(re) = Regex::new(&format!("(?i){loose}")) {
            t = re.replace_all(&t, cat_zh).into_owned();
        }
    }

    for (re, zh) in compiled_word_regexes() {
        t = re.replace_all(&t, *zh).into_owned();
    }

    static RE_BANG: OnceLock<Regex> = OnceLock::new();
    static RE_SPACES: OnceLock<Regex> = OnceLock::new();
    static RE_EDGE_DASH: OnceLock<Regex> = OnceLock::new();

    let re_bang = RE_BANG.get_or_init(|| Regex::new(r"[!！]+").unwrap());
    let re_spaces = RE_SPACES.get_or_init(|| Regex::new(r"\s{2,}").unwrap());
    let re_edge = RE_EDGE_DASH.get_or_init(|| Regex::new(r"(^\s*[-–—]\s*|\s*[-–—]\s*$)").unwrap());

    t = re_bang.replace_all(&t, " ").into_owned();
    t = re_spaces.replace_all(&t, " ").into_owned();
    t = re_edge.replace_all(&t, "").into_owned();
    let t = t.trim_matches(|c: char| matches!(c, ' ' | '-' | '_' | '·' | '.' | ','));

    if t.is_empty() || t == name {
        String::new()
    } else {
        t.to_string()
    }
}

pub fn normalize_mod_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}
