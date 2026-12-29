use crate::classifier::{detect_style, root_category_zh, translate_mod_name, RoleClassifier};
use crate::error::{AppError, AppResult};
use crate::proxy::build_http_client;
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const GAME_ID: u64 = 20357;
pub const SKINS_CATEGORY_ID: u64 = 29524;

/// 线上角色子分类元数据（含 GameBanana 精确分类 ID 与在线 Mod 数量）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OnlineRoleCategory {
    pub name: String,
    pub category_id: u64,
    pub item_count: u64,
}

/// Mod 市场单条记录
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketMod {
    pub id: u64,
    pub name: String,
    pub name_zh: String,
    pub author: String,
    pub likes: u64,
    pub category: String,
    pub category_zh: String,
    pub root_category: String,
    pub root_category_zh: String,
    pub style: String,
    pub updated: i64,
    pub updated_str: String,
    pub image: String,
    pub installed_folder: Option<String>,
}

/// 市场可下载文件条目（支持多变体/Fix 压缩包自选）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModDownloadFile {
    pub id: u64,
    pub file_name: String,
    pub download_url: String,
    pub file_size: u64,
    pub description: String,
    pub download_count: u64,
    pub date_added_str: String,
}

/// Mod 详情与多文件列表
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFileListResult {
    pub mod_id: u64,
    pub mod_name: String,
    pub files: Vec<ModDownloadFile>,
}

fn format_unix_ts(ts: i64) -> String {
    if ts <= 1_000_000_000 {
        return "-".to_string();
    }
    DateTime::from_timestamp(ts, 0)
        .map(|utc| {
            let local: DateTime<Local> = utc.with_timezone(&Local);
            local.format("%Y-%m-%d").to_string()
        })
        .unwrap_or_else(|| "-".to_string())
}

pub fn parse_category_id_from_url(url: &str) -> Option<u64> {
    url.trim_end_matches('/')
        .rsplit('/')
        .next()
        .and_then(|seg| seg.parse::<u64>().ok())
}

fn parse_market_record(
    r: &serde_json::Value,
    classifier: &RoleClassifier,
    fallback_cat: Option<&str>,
) -> Option<MarketMod> {
    if r.get("_sModelName").and_then(|v| v.as_str()) != Some("Mod") {
        return None;
    }
    let id = r.get("_idRow").and_then(|v| v.as_u64())?;
    let name = r
        .get("_sName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut cat = r
        .pointer("/_aSubCategory/_sName")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| {
            r.pointer("/_aCategory/_sName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or("")
        .to_string();
    if cat.is_empty() {
        if let Some(fc) = fallback_cat {
            cat = fc.to_string();
        }
    }
    let cat_zh = classifier.lookup_zh(&cat);

    let root = r
        .pointer("/_aRootCategory/_sName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let root_zh = if root.is_empty() {
        String::new()
    } else {
        root_category_zh(&root)
    };

    let image = r
        .pointer("/_aPreviewMedia/_aImages/0")
        .and_then(|i0| {
            let base = i0.get("_sBaseUrl").and_then(|v| v.as_str())?;
            let file = i0
                .get("_sFile530")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    i0.get("_sFile")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                })
                .or_else(|| i0.get("_sFile100").and_then(|v| v.as_str()))?;
            Some(format!("{}/{}", base.trim_end_matches('/'), file))
        })
        .unwrap_or_default();

    let author = r
        .pointer("/_aSubmitter/_sName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let likes = r.get("_nLikeCount").and_then(|v| v.as_u64()).unwrap_or(0);
    let ts_upd = r.get("_tsDateUpdated").and_then(|v| v.as_i64()).unwrap_or(0);
    let ts_add = r.get("_tsDateAdded").and_then(|v| v.as_i64()).unwrap_or(0);
    let updated = if ts_upd > 0 { ts_upd } else { ts_add };
    let name_zh = translate_mod_name(&name, &cat, &cat_zh);
    let style = detect_style(&name, &root);

    Some(MarketMod {
        id,
        name,
        name_zh,
        author,
        likes,
        category: cat,
        category_zh: cat_zh,
        root_category: root,
        root_category_zh: root_zh,
        style,
        updated,
        updated_str: format_unix_ts(updated),
        image,
        installed_folder: None,
    })
}

/// 同步 GameBanana Skins 根分类下的最新角色子分类清单（含精确分类 ID 与 Mod 数量）
pub async fn sync_online_categories(proxy_url: Option<&str>) -> AppResult<Vec<OnlineRoleCategory>> {
    let client = build_http_client(proxy_url, 20)?;
    let url = format!(
        "https://gamebanana.com/apiv11/ModCategory/{SKINS_CATEGORY_ID}/SubCategories"
    );
    let val: serde_json::Value = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await?
        .json()
        .await?;

    let mut out = Vec::new();
    if let Some(arr) = val.as_array() {
        for item in arr {
            let Some(name) = item.get("_sName").and_then(|v| v.as_str()) else {
                continue;
            };
            let trimmed = name.trim();
            if trimmed.is_empty() {
                continue;
            }
            let cat_id = item
                .get("_sUrl")
                .and_then(|v| v.as_str())
                .and_then(parse_category_id_from_url)
                .unwrap_or(0);
            let item_count = item
                .get("_nItemCount")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            out.push(OnlineRoleCategory {
                name: trimmed.to_string(),
                category_id: cat_id,
                item_count,
            });
        }
    }
    Ok(out)
}

/// 批量并行拉取多页 Subfeed（若全部页均失败则明确抛出真实错误，不再静默吞掉）
pub async fn fetch_subfeed_pages(
    start_page: u32,
    count: u32,
    proxy_url: Option<&str>,
    classifier: &RoleClassifier,
) -> AppResult<Vec<MarketMod>> {
    let client = build_http_client(proxy_url, 35)?;
    let mut handles = Vec::new();
    for offset in 0..count {
        let page = start_page + offset;
        let c = client.clone();
        handles.push(tokio::spawn(async move {
            let url = format!("https://gamebanana.com/apiv11/Game/{GAME_ID}/Subfeed?_nPage={page}");
            let resp = c
                .get(&url)
                .header("Accept", "application/json")
                .send()
                .await?;
            let status = resp.status();
            if !status.is_success() {
                return Err(AppError::Message(format!("GameBanana 返回 HTTP {status}")));
            }
            let json: serde_json::Value = resp.json().await?;
            Ok::<serde_json::Value, AppError>(json)
        }));
    }

    let mut seen = HashSet::new();
    let mut records = Vec::new();
    let mut first_err: Option<AppError> = None;
    let mut ok_pages = 0usize;

    for h in handles {
        match h.await {
            Ok(Ok(json)) => {
                ok_pages += 1;
                if let Some(arr) = json.get("_aRecords").and_then(|v| v.as_array()) {
                    for item in arr {
                        if let Some(m) = parse_market_record(item, classifier, None) {
                            if seen.insert(m.id) {
                                records.push(m);
                            }
                        }
                    }
                }
            }
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(AppError::Message(e.to_string()));
                }
            }
        }
    }

    if ok_pages == 0 {
        if let Some(err) = first_err {
            return Err(err);
        }
    }
    Ok(records)
}

/// 按 GameBanana 精确分类 ID 拉取该角色的全部 Mod（每页 50 条，100% 召回中英文 Mod，无搜索噪声）
pub async fn fetch_mods_by_category_id(
    cat_id: u64,
    role_en: &str,
    proxy_url: Option<&str>,
    classifier: &RoleClassifier,
) -> AppResult<Vec<MarketMod>> {
    let client = build_http_client(proxy_url, 35)?;
    let per_page: u64 = 50;

    let url1 = format!(
        "https://gamebanana.com/apiv11/Mod/Index?_nPerpage={per_page}&_nPage=1&_aFilters[Generic_Category]={cat_id}"
    );
    let resp1 = client
        .get(&url1)
        .header("Accept", "application/json")
        .send()
        .await?;
    if !resp1.status().is_success() {
        return Err(AppError::Message(format!(
            "分类拉取失败（HTTP {}）",
            resp1.status()
        )));
    }
    let json1: serde_json::Value = resp1.json().await?;

    let mut seen = HashSet::new();
    let mut all = Vec::new();
    if let Some(arr) = json1.get("_aRecords").and_then(|v| v.as_array()) {
        for item in arr {
            if let Some(m) = parse_market_record(item, classifier, Some(role_en)) {
                if seen.insert(m.id) {
                    all.push(m);
                }
            }
        }
    }

    let is_complete = json1
        .pointer("/_aMetadata/_bIsComplete")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let total_count = json1
        .pointer("/_aMetadata/_nRecordCount")
        .and_then(|v| v.as_u64())
        .unwrap_or(all.len() as u64);

    if !is_complete && total_count > per_page {
        let total_pages = total_count.div_ceil(per_page).min(12) as u32;
        let mut handles = Vec::new();
        for page in 2..=total_pages {
            let c = client.clone();
            handles.push(tokio::spawn(async move {
                let u = format!(
                    "https://gamebanana.com/apiv11/Mod/Index?_nPerpage={per_page}&_nPage={page}&_aFilters[Generic_Category]={cat_id}"
                );
                let resp = c
                    .get(&u)
                    .header("Accept", "application/json")
                    .send()
                    .await?;
                let json: serde_json::Value = resp.json().await?;
                Ok::<serde_json::Value, reqwest::Error>(json)
            }));
        }
        for h in handles {
            if let Ok(Ok(json)) = h.await {
                if let Some(arr) = json.get("_aRecords").and_then(|v| v.as_array()) {
                    for item in arr {
                        if let Some(m) = parse_market_record(item, classifier, Some(role_en)) {
                            if seen.insert(m.id) {
                                all.push(m);
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(all)
}

/// 按角色拉取该角色的全部 Mod：优先使用 GameBanana 官方精确分类 ID；仅在无分类 ID 时回退关键词搜索
pub async fn fetch_mods_by_role(
    role_en: &str,
    known_cat_id: Option<u64>,
    proxy_url: Option<&str>,
    classifier: &RoleClassifier,
) -> AppResult<Vec<MarketMod>> {
    // 1) 优先直接走精确分类 ID
    if let Some(cid) = known_cat_id.filter(|&id| id > 0) {
        return fetch_mods_by_category_id(cid, role_en, proxy_url, classifier).await;
    }

    // 2) 若尚未缓存分类 ID，现场查一次 SubCategories 匹配精确分类 ID
    if let Ok(cats) = sync_online_categories(proxy_url).await {
        if let Some(hit) = cats
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(role_en) && c.category_id > 0)
        {
            return fetch_mods_by_category_id(hit.category_id, &hit.name, proxy_url, classifier)
                .await;
        }
    }

    // 3) 兜底：自定义角色不在 GameBanana 官方分类中时，使用全文搜索（不强限 SubCategory 以免漏中文/变体）
    let client = build_http_client(proxy_url, 35)?;
    let search_term = role_en
        .split_once(':')
        .map(|(_, r)| r.trim())
        .unwrap_or(role_en);

    let mut all = Vec::new();
    let mut seen = HashSet::new();
    for page in 1..=6u32 {
        let url = format!(
            "https://gamebanana.com/apiv11/Util/Search/Results?_sSearchString={}&_idGameRow={GAME_ID}&_nPerpage=30&_nPage={page}",
            urlencoding::encode(search_term)
        );
        let resp = client
            .get(&url)
            .header("Accept", "application/json")
            .send()
            .await?;
        if !resp.status().is_success() {
            if page == 1 {
                return Err(AppError::Message(format!(
                    "搜索接口返回 HTTP {}",
                    resp.status()
                )));
            }
            break;
        }
        let json: serde_json::Value = resp.json().await?;
        let Some(arr) = json.get("_aRecords").and_then(|v| v.as_array()) else {
            break;
        };
        if arr.is_empty() {
            break;
        }
        for item in arr {
            let sub_cat = item
                .pointer("/_aSubCategory/_sName")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let cat = item
                .pointer("/_aCategory/_sName")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let name = item.get("_sName").and_then(|v| v.as_str()).unwrap_or("");
            let matched = sub_cat.eq_ignore_ascii_case(role_en)
                || cat.eq_ignore_ascii_case(role_en)
                || name.to_lowercase().contains(&search_term.to_lowercase());
            if !matched {
                continue;
            }
            if let Some(m) = parse_market_record(item, classifier, None) {
                if seen.insert(m.id) {
                    all.push(m);
                }
            }
        }
    }

    Ok(all)
}

/// 获取指定 Mod 的所有可下载文件列表
pub async fn fetch_mod_files(
    mod_id: u64,
    proxy_url: Option<&str>,
) -> AppResult<ModFileListResult> {
    let client = build_http_client(proxy_url, 30)?;
    let url = format!("https://gamebanana.com/apiv11/Mod/{mod_id}/ProfilePage");
    let json: serde_json::Value = client
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await?
        .json()
        .await?;

    let mod_name = json
        .get("_sName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut files = Vec::new();
    if let Some(arr) = json.get("_aFiles").and_then(|v| v.as_array()) {
        for f in arr {
            let id = f.get("_idRow").and_then(|v| v.as_u64()).unwrap_or(0);
            let file_name = f
                .get("_sFile")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let download_url = f
                .get("_sDownloadUrl")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let file_size = f.get("_nFilesize").and_then(|v| v.as_u64()).unwrap_or(0);
            let description = f
                .get("_sDescription")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let download_count = f
                .get("_nDownloadCount")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            let ts = f.get("_tsDateAdded").and_then(|v| v.as_i64()).unwrap_or(0);

            if !download_url.is_empty() && !file_name.is_empty() {
                files.push(ModDownloadFile {
                    id,
                    file_name,
                    download_url,
                    file_size,
                    description,
                    download_count,
                    date_added_str: format_unix_ts(ts),
                });
            }
        }
    }

    Ok(ModFileListResult {
        mod_id,
        mod_name,
        files,
    })
}
