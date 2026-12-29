use crate::config::{dl_proxy_dir, AppSettings};
use crate::error::{AppError, AppResult};
use chrono::{DateTime, Local};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::net::ToSocketAddrs;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::OnceLock;
use std::time::Duration;
use sysinfo::{ProcessRefreshKind, RefreshKind, System};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

pub const USER_AGENT: &str = "Mozilla/5.0";
pub const DL_PROXY_PORT: u16 = 7892;
pub const DL_PROXY_CTL: &str = "127.0.0.1:19092";

/// 内置自动探测代理候选（优先系统代理，其次常见本机客户端端口）
const PROXY_CANDIDATES: &[&str] = &[
    "127.0.0.1:7890",  // Clash / Mihomo 默认端口
    "127.0.0.1:7897",  // Clash Verge
    "127.0.0.1:10809", // v2rayN HTTP
    "127.0.0.1:10808", // v2rayN SOCKS
    "127.0.0.1:2080",
    "127.0.0.1:1080",
];

const SUB_JUNK_PATTERN: &str =
    r"剩余流量|套餐到期|距离下次|到期时间|官网|续费|重置|已用|流量：|Expire|Traffic|建议.*更新|IPv6";

/// 前端展示用的代理状态摘要
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyStatus {
    pub mode: String,
    pub resolved: String,
    pub label: String,
    pub is_fallback: bool,
    pub system_proxy: String,
    pub active_group: String,
    pub dl_proxy_state: String,
    pub dl_proxy_name: String,
    pub dl_proxy_sub: String,
    pub current_node: String,
    pub can_pick_node: bool,
    pub has_sub_profiles: bool,
    pub mihomo_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionProfile {
    pub file: String,
    pub path: String,
    pub name: String,
    pub size_kb: f64,
    pub updated: String,
    pub nodes: usize,
    pub fast_count: usize,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyNodeItem {
    pub name: String,
    pub delay: Option<u32>,
    pub tag: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitNodeInfo {
    pub for_dedicated: bool,
    pub api: String,
    pub group: String,
    pub available_groups: Vec<String>,
    pub now: String,
    pub real_node: String,
    pub nodes: Vec<ProxyNodeItem>,
}

/// 构建带可选代理的 reqwest 客户端（市场 API、预览图、下载队列统一走此出口）
pub fn build_http_client(proxy_url: Option<&str>, timeout_sec: u64) -> AppResult<Client> {
    let mut builder = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(timeout_sec))
        .connect_timeout(Duration::from_secs(12));

    if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
        let full = if p.contains("://") {
            p.to_string()
        } else {
            format!("http://{p}")
        };
        let proxy = reqwest::Proxy::all(&full)
            .map_err(|e| AppError::Message(format!("代理地址格式无效 ({full}): {e}")))?;
        builder = builder.proxy(proxy);
    } else {
        builder = builder.no_proxy();
    }

    Ok(builder.build()?)
}

pub fn normalize_proxy_address(input: &str) -> String {
    let trimmed = input.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return String::new();
    }
    let (scheme, rest) = if let Some((s, r)) = trimmed.split_once("://") {
        (Some(s.to_lowercase()), r)
    } else {
        (None, trimmed)
    };
    let host_port = if rest.contains(':') {
        rest.to_string()
    } else {
        format!("{rest}:7890")
    };
    match scheme {
        Some(s) if s == "socks5" || s == "socks5h" || s == "http" || s == "https" => {
            format!("{s}://{host_port}")
        }
        _ => host_port,
    }
}

fn strip_scheme(addr: &str) -> &str {
    addr.split_once("://").map(|(_, r)| r).unwrap_or(addr)
}

pub async fn test_tcp_port(target: &str, timeout_ms: u64) -> bool {
    let host_port = strip_scheme(target).to_string();
    let Ok(mut addrs) = host_port.to_socket_addrs() else {
        return false;
    };
    let Some(sock) = addrs.next() else {
        return false;
    };
    tokio::time::timeout(
        Duration::from_millis(timeout_ms),
        tokio::net::TcpStream::connect(sock),
    )
    .await
    .map(|r| r.is_ok())
    .unwrap_or(false)
}

pub async fn test_proxy_http(proxy: &str) -> bool {
    let Ok(client) = build_http_client(Some(proxy), 10) else {
        return false;
    };
    let url = "https://gamebanana.com/apiv11/Game/20357/Subfeed?_nPage=1";
    match client.get(url).send().await {
        Ok(resp) => resp.status().is_success(),
        Err(_) => false,
    }
}

/// 跨平台读取系统代理（Windows 读注册表，macOS 读 scutil，Linux/通用读环境变量）
pub fn read_system_proxy() -> String {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = Command::new("reg");
        cmd.creation_flags(CREATE_NO_WINDOW).args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings",
        ]);
        if let Ok(out) = cmd.output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut enabled = false;
                let mut server = String::new();
                for line in text.lines() {
                    if line.contains("ProxyEnable") && line.contains("0x1") {
                        enabled = true;
                    } else if line.contains("ProxyServer") {
                        if let Some(val) = line.split_whitespace().last() {
                            for seg in val.split(';') {
                                let raw = seg.split('=').next_back().unwrap_or("");
                                let norm = normalize_proxy_address(raw);
                                if !norm.is_empty() {
                                    server = norm;
                                    break;
                                }
                            }
                        }
                    }
                }
                if enabled && !server.is_empty() {
                    return server;
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = Command::new("scutil").arg("--proxy").output() {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut http_en = false;
                let mut http_host = String::new();
                let mut http_port = String::new();
                for line in text.lines() {
                    let t = line.trim();
                    if let Some((k, v)) = t.split_once(':') {
                        match k.trim() {
                            "HTTPEnable" => http_en = v.trim() == "1",
                            "HTTPProxy" => http_host = v.trim().to_string(),
                            "HTTPPort" => http_port = v.trim().to_string(),
                            _ => {}
                        }
                    }
                }
                if http_en && !http_host.is_empty() && !http_port.is_empty() {
                    return format!("{http_host}:{http_port}");
                }
            }
        }
    }

    for env_key in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
        if let Ok(val) = std::env::var(env_key) {
            let norm = normalize_proxy_address(&val);
            if !norm.is_empty() {
                return norm;
            }
        }
    }
    String::new()
}

/// 获取代理探测候选清单（系统代理最优先 -> 内置常见本机客户端端口）
pub fn get_proxy_candidates() -> Vec<String> {
    let mut list = Vec::new();
    let sys_proxy = read_system_proxy();
    if !sys_proxy.is_empty() {
        list.push(sys_proxy);
    }
    for &c in PROXY_CANDIDATES {
        let s = c.to_string();
        if !list.contains(&s) {
            list.push(s);
        }
    }
    list
}

fn extract_sub_node_names(txt: &str) -> Vec<String> {
    static RE_PROXIES: OnceLock<Regex> = OnceLock::new();
    static RE_NAME: OnceLock<Regex> = OnceLock::new();
    static RE_JUNK: OnceLock<Regex> = OnceLock::new();
    static RE_RATE: OnceLock<Regex> = OnceLock::new();

    let re_proxies = RE_PROXIES
        .get_or_init(|| Regex::new(r"(?ms)^proxies:[ \t]*\r?\n(.*?)(?:^[A-Za-z][A-Za-z0-9_-]*:|\z)").unwrap());
    let re_name =
        RE_NAME.get_or_init(|| Regex::new(r#"(?m)^\s+-\s*\{?\s*['"]?name['"]?:\s*['"]?([^,'\r\n}"]+)"#).unwrap());
    let re_junk = RE_JUNK.get_or_init(|| Regex::new(SUB_JUNK_PATTERN).unwrap());
    let re_rate = RE_RATE.get_or_init(|| Regex::new(r"(?i)勿跑大流量|倍率|\d+x").unwrap());

    let Some(cap) = re_proxies.captures(txt) else {
        return Vec::new();
    };
    let block = cap.get(1).map(|m| m.as_str()).unwrap_or("");
    let mut res = Vec::new();
    for m in re_name.captures_iter(block) {
        let name = m
            .get(1)
            .map(|x| x.as_str().trim().trim_matches('"').trim_matches('\'').trim())
            .unwrap_or("");
        if name.is_empty() || re_junk.is_match(name) || re_rate.is_match(name) {
            continue;
        }
        let s = name.to_string();
        if !res.contains(&s) {
            res.push(s);
        }
    }
    res
}

fn extract_sub_display_name(txt: &str) -> String {
    static RE_GROUPS: OnceLock<Regex> = OnceLock::new();
    static RE_NAME: OnceLock<Regex> = OnceLock::new();
    static RE_UNICODE_ESC: OnceLock<Regex> = OnceLock::new();

    let re_groups = RE_GROUPS.get_or_init(|| {
        Regex::new(r"(?ms)^proxy-groups:[ \t]*\r?\n(.*?)(?:^[A-Za-z][A-Za-z0-9_-]*:|\z)").unwrap()
    });
    let re_name =
        RE_NAME.get_or_init(|| Regex::new(r#"(?m)^\s+-\s*\{?\s*['"]?name['"]?:\s*['"]?([^,'\r\n}"]+)"#).unwrap());
    let re_esc = RE_UNICODE_ESC.get_or_init(|| Regex::new(r"\\[Uu][0-9A-Fa-f]{4,8}").unwrap());

    let Some(cap) = re_groups.captures(txt) else {
        return String::new();
    };
    let block = cap.get(1).map(|m| m.as_str()).unwrap_or("");
    let Some(g) = re_name.captures(block) else {
        return String::new();
    };
    let raw = g
        .get(1)
        .map(|x| x.as_str().trim().trim_matches('"').trim_matches('\''))
        .unwrap_or("");
    let first = raw.split('|').next().unwrap_or("").trim();
    let cleaned = re_esc.replace_all(first, "");
    cleaned
        .chars()
        .filter(|&c| {
            !matches!(c as u32, 0x2190..=0x2BFF | 0xFE0F | 0x200D | 0x1F000..=0x1FFFF)
        })
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn list_subscription_profiles(sub_dir: &str) -> Vec<SubscriptionProfile> {
    if sub_dir.trim().is_empty() {
        return Vec::new();
    }
    let path = PathBuf::from(sub_dir);
    if !path.exists() {
        return Vec::new();
    }

    let mut files: Vec<PathBuf> = fs::read_dir(&path)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .map(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"))
                    .unwrap_or(false)
        })
        .collect();

    files.sort_by(|a, b| {
        let la = fs::metadata(a).map(|m| m.len()).unwrap_or(0);
        let lb = fs::metadata(b).map(|m| m.len()).unwrap_or(0);
        lb.cmp(&la)
    });

    let mut out = Vec::new();
    for f in files {
        let Ok(txt) = fs::read_to_string(&f) else {
            continue;
        };
        let names = extract_sub_node_names(&txt);
        if names.is_empty() {
            continue;
        }
        let file_name = f
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let stem = f
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let mut disp = extract_sub_display_name(&txt);
        if disp.is_empty() {
            let tail: String = stem
                .chars()
                .rev()
                .take(6)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            disp = format!("订阅 {tail}");
        }
        let fast_count = names.iter().filter(|n| n.contains("高速下载")).count();
        let md = fs::metadata(&f).ok();
        let size_kb = md.as_ref().map(|m| (m.len() as f64) / 1024.0).unwrap_or(0.0);
        let updated = md
            .and_then(|m| m.modified().ok())
            .map(|t| {
                let dt: DateTime<Local> = t.into();
                dt.format("%m-%d %H:%M").to_string()
            })
            .unwrap_or_default();

        out.push(SubscriptionProfile {
            file: file_name,
            path: f.to_string_lossy().to_string(),
            name: disp,
            size_kb: (size_kb * 10.0).round() / 10.0,
            updated,
            nodes: names.len(),
            fast_count,
            note: if fast_count > 0 {
                format!("含 {fast_count} 个高速下载节点")
            } else {
                String::new()
            },
        });
    }
    out
}

fn generate_dedicated_config(sub_path: &PathBuf, out_path: &PathBuf) -> AppResult<()> {
    let txt = fs::read_to_string(sub_path)?;
    let re_proxies =
        Regex::new(r"(?ms)^proxies:[ \t]*\r?\n(.*?)(?:^[A-Za-z][A-Za-z0-9_-]*:|\z)").unwrap();
    let cap = re_proxies
        .captures(&txt)
        .ok_or_else(|| AppError::Message("订阅文件中缺少 proxies 段".into()))?;
    let proxies_block = cap.get(1).map(|m| m.as_str()).unwrap_or("");
    let names = extract_sub_node_names(&txt);
    if names.is_empty() {
        return Err(AppError::Message(
            "该订阅中没有可用节点（可能仅包含公告或倍率节点）".into(),
        ));
    }

    let members = names
        .iter()
        .map(|n| format!("      - '{}'", n.replace('\'', "''")))
        .collect::<Vec<_>>()
        .join("\n");

    let cfg = format!(
        "mixed-port: {DL_PROXY_PORT}\n\
         allow-lan: false\n\
         bind-address: 127.0.0.1\n\
         mode: rule\n\
         log-level: warning\n\
         ipv6: false\n\
         unified-delay: true\n\
         tcp-concurrent: true\n\
         external-controller: {DL_PROXY_CTL}\n\
         secret: ''\n\n\
         proxies:\n\
         {proxies_block}\n\n\
         proxy-groups:\n\
           - name: DL\n\
             type: select\n\
             proxies:\n\
               - DL-AUTO\n\
         {members}\n\
           - name: DL-AUTO\n\
             type: url-test\n\
             url: https://www.gstatic.com/generate_204\n\
             interval: 180\n\
             tolerance: 30\n\
             proxies:\n\
         {members}\n\n\
         rules:\n\
           - MATCH,DL\n"
    );

    fs::write(out_path, cfg.as_bytes())?;
    Ok(())
}

pub fn node_tag(name: &str) -> String {
    if name == "DL-AUTO" || name.contains("自动选择") {
        return "自动选优（当前池内最快）".into();
    }
    if name.contains("勿跑大流量") || name.contains("倍率") || name.contains("2x") || name.contains("3x") {
        return "限流/倍率，建议勿用于大流量下载".into();
    }
    if name.contains("高速下载") {
        return "适合大流量下载".into();
    }
    String::new()
}

pub struct ProxyManager {
    pub resolved: String,
    pub dl_proxy_state: String,
    pub dl_proxy_name: String,
    pub dl_proxy_sub: String,
    pub dl_proxy_proc: Option<Child>,
}

impl Default for ProxyManager {
    fn default() -> Self {
        Self {
            resolved: String::new(),
            dl_proxy_state: "off".to_string(),
            dl_proxy_name: String::new(),
            dl_proxy_sub: String::new(),
            dl_proxy_proc: None,
        }
    }
}

impl ProxyManager {
    pub fn resolved_option(&self) -> Option<String> {
        if self.resolved.is_empty() {
            None
        } else {
            Some(self.resolved.clone())
        }
    }

    pub fn stop_dedicated(&mut self) {
        if let Some(mut child) = self.dl_proxy_proc.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let dl_dir_str = dl_proxy_dir().to_string_lossy().to_lowercase();
        let mut sys = System::new_with_specifics(
            RefreshKind::new().with_processes(ProcessRefreshKind::everything()),
        );
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
        for proc_info in sys.processes().values() {
            let pname = proc_info.name().to_string_lossy();
            if pname.eq_ignore_ascii_case("mihomo.exe") || pname.eq_ignore_ascii_case("mihomo") {
                let cmd_joined = proc_info
                    .cmd()
                    .iter()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .collect::<Vec<_>>()
                    .join(" ");
                if cmd_joined.contains(&dl_dir_str) {
                    let _ = proc_info.kill();
                }
            }
        }
        self.dl_proxy_state = "off".to_string();
    }

    pub fn spawn_dedicated(
        &mut self,
        settings: &AppSettings,
        sub_file: &str,
        sub_name: &str,
    ) -> AppResult<()> {
        let mihomo = PathBuf::from(settings.mihomo_exe.trim());
        if settings.mihomo_exe.trim().is_empty() || !mihomo.exists() {
            self.dl_proxy_state = "failed".to_string();
            return Err(AppError::Message(
                "未配置有效的 mihomo 内核路径，建议直接使用「自动检测本机代理」模式，或在「设置」页指定 mihomo 路径。".into(),
            ));
        }

        let sub_path = PathBuf::from(&settings.sub_profiles_dir).join(sub_file);
        if !sub_path.exists() {
            self.dl_proxy_state = "failed".to_string();
            return Err(AppError::Message(format!(
                "找不到订阅文件：{}",
                sub_path.display()
            )));
        }

        self.stop_dedicated();
        let dir = dl_proxy_dir();
        let cfg = dir.join("config.yaml");
        generate_dedicated_config(&sub_path, &cfg)?;

        let mut cmd = Command::new(&mihomo);
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let child = cmd
            .arg("-d")
            .arg(&dir)
            .arg("-f")
            .arg(&cfg)
            .spawn()
            .map_err(|e| AppError::Message(format!("启动 mihomo 失败: {e}")))?;

        self.dl_proxy_proc = Some(child);
        self.dl_proxy_sub = sub_file.to_string();
        self.dl_proxy_name = sub_name.to_string();
        self.dl_proxy_state = "starting".to_string();
        Ok(())
    }

    pub fn is_dedicated_alive(&mut self) -> bool {
        if let Some(child) = self.dl_proxy_proc.as_mut() {
            match child.try_wait() {
                Ok(Some(_)) => {
                    self.dl_proxy_proc = None;
                    self.dl_proxy_state = "failed".to_string();
                    false
                }
                Ok(None) => true,
                Err(_) => false,
            }
        } else {
            false
        }
    }
}

/// 递归钻取真实底层节点（例如 Selector -> 自动选择 -> 实际节点）
fn resolve_real_node_in_map(
    proxies_map: &serde_json::Map<String, serde_json::Value>,
    start_group: &str,
) -> String {
    let mut cur = start_group.to_string();
    for _ in 0..5 {
        let Some(obj) = proxies_map.get(&cur) else {
            break;
        };
        let Some(now) = obj.get("now").and_then(|v| v.as_str()) else {
            break;
        };
        if now.is_empty() || now == cur {
            break;
        }
        cur = now.to_string();
    }
    if cur == start_group || cur == "DIRECT" || cur == "REJECT" {
        String::new()
    } else {
        cur
    }
}

pub async fn get_dedicated_real_node() -> String {
    let Ok(client) = build_http_client(None, 3) else {
        return String::new();
    };
    let Ok(resp) = client
        .get(format!("http://{DL_PROXY_CTL}/proxies"))
        .send()
        .await
    else {
        return String::new();
    };
    let Ok(v) = resp.json::<serde_json::Value>().await else {
        return String::new();
    };
    v.get("proxies")
        .and_then(|p| p.as_object())
        .map(|m| resolve_real_node_in_map(m, "DL"))
        .unwrap_or_default()
}

/// 自动发现本机 Clash / Mihomo 控制 API 及所有可切换 Selector 策略组
pub struct LocalClashController {
    pub api: String,
    pub primary_group: String,
    pub selector_groups: Vec<String>,
    pub real_node: String,
}

pub async fn find_local_clash_controller() -> Option<LocalClashController> {
    for port in ["127.0.0.1:9090", "127.0.0.1:9099", "127.0.0.1:9097"] {
        if !test_tcp_port(port, 250).await {
            continue;
        }
        let Ok(client) = build_http_client(None, 3) else {
            continue;
        };
        let Ok(resp) = client.get(format!("http://{port}/proxies")).send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(v) = resp.json::<serde_json::Value>().await else {
            continue;
        };
        let Some(map) = v.get("proxies").and_then(|p| p.as_object()) else {
            continue;
        };

        // 收集所有 Selector 策略组（排除 GLOBAL，除非只有 GLOBAL）
        let mut selectors: Vec<(String, usize)> = Vec::new();
        for (name, obj) in map {
            let ptype = obj.get("type").and_then(|x| x.as_str()).unwrap_or("");
            if ptype == "Selector" && name != "GLOBAL" {
                let cnt = obj
                    .get("all")
                    .and_then(|a| a.as_array())
                    .map(|a| a.len())
                    .unwrap_or(0);
                if cnt > 0 {
                    selectors.push((name.clone(), cnt));
                }
            }
        }
        // 选择节点数最多的主策略组（如“节点选择”/“PROXY”等）
        selectors.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let primary = if let Some((first, _)) = selectors.first() {
            first.clone()
        } else if map.contains_key("GLOBAL") {
            "GLOBAL".to_string()
        } else {
            continue;
        };

        let selector_groups: Vec<String> = selectors.into_iter().map(|(n, _)| n).collect();
        let real_node = resolve_real_node_in_map(map, &primary);

        return Some(LocalClashController {
            api: port.to_string(),
            primary_group: primary,
            selector_groups,
            real_node,
        });
    }
    None
}

/// 获取节点选择弹窗数据（支持指定策略组，自动适配 Clash / Mihomo / 独立订阅）
pub async fn query_exit_nodes(
    for_dedicated: bool,
    preferred_group: Option<&str>,
) -> AppResult<ExitNodeInfo> {
    let (api, group, available_groups) = if for_dedicated {
        (
            DL_PROXY_CTL.to_string(),
            "DL".to_string(),
            vec!["DL".to_string()],
        )
    } else {
        let ctl = find_local_clash_controller().await.ok_or_else(|| {
            AppError::Message(
                "未检测到本机 Clash / Mihomo 控制接口（9090 / 9099 / 9097），请确认代理客户端正在运行".into(),
            )
        })?;
        let chosen = preferred_group
            .filter(|g| !g.is_empty() && ctl.selector_groups.iter().any(|x| x == g))
            .map(|s| s.to_string())
            .unwrap_or(ctl.primary_group);
        (ctl.api, chosen, ctl.selector_groups)
    };

    let client = build_http_client(None, 5)?;
    let all_v: serde_json::Value = client
        .get(format!("http://{api}/proxies"))
        .send()
        .await?
        .json()
        .await?;
    let map = all_v
        .get("proxies")
        .and_then(|v| v.as_object())
        .ok_or_else(|| AppError::Message("代理控制接口返回格式异常".into()))?;

    let g = map
        .get(&group)
        .ok_or_else(|| AppError::Message(format!("找不到策略组：{group}")))?;

    let now = g
        .get("now")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let names: Vec<String> = g
        .get("all")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();

    let mut delays: HashMap<String, u32> = HashMap::new();
    for n in &names {
        if let Some(hist) = map
            .get(n)
            .and_then(|p| p.get("history"))
            .and_then(|h| h.as_array())
        {
            if let Some(last_delay) = hist
                .last()
                .and_then(|h| h.get("delay"))
                .and_then(|d| d.as_u64())
            {
                delays.insert(n.clone(), last_delay as u32);
            }
        }
    }

    let real_node = resolve_real_node_in_map(map, &group);
    let real_or_now = if real_node.is_empty() {
        now.clone()
    } else {
        real_node
    };

    let nodes = names
        .into_iter()
        .filter(|n| !(for_dedicated && n == "DL"))
        .map(|n| {
            let active = n == now || n == real_or_now;
            ProxyNodeItem {
                delay: delays.get(&n).copied(),
                tag: node_tag(&n),
                active,
                name: n,
            }
        })
        .collect();

    Ok(ExitNodeInfo {
        for_dedicated,
        api,
        group,
        available_groups,
        now,
        real_node: real_or_now,
        nodes,
    })
}

/// 切换代理出口节点（兼容任意 Clash / Mihomo 策略组或独立订阅 DL 组）
pub async fn switch_exit_node(
    for_dedicated: bool,
    group_name: Option<&str>,
    node_name: &str,
) -> AppResult<()> {
    let (api, group) = if for_dedicated {
        (DL_PROXY_CTL.to_string(), "DL".to_string())
    } else {
        let ctl = find_local_clash_controller().await.ok_or_else(|| {
            AppError::Message("未检测到本机代理控制接口（9090 / 9099）".into())
        })?;
        let chosen = group_name
            .filter(|g| !g.is_empty())
            .map(|s| s.to_string())
            .unwrap_or(ctl.primary_group);
        (ctl.api, chosen)
    };

    let client = build_http_client(None, 5)?;
    let resp = client
        .put(format!(
            "http://{api}/proxies/{}",
            urlencoding::encode(&group)
        ))
        .json(&serde_json::json!({ "name": node_name }))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(AppError::Message(format!(
            "控制接口拒绝切换节点（HTTP {}）",
            resp.status()
        )));
    }
    Ok(())
}

pub async fn auto_detect_local_proxy() -> String {
    for cand in get_proxy_candidates() {
        if !test_tcp_port(&cand, 300).await {
            continue;
        }
        if test_proxy_http(&cand).await {
            return cand;
        }
    }
    String::new()
}
