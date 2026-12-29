import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import type {
  AppSettings,
  ClearTempResult,
  DownloadTaskSnapshot,
  EnqueueDownloadRequest,
  ExitNodeInfo,
  HotkeyOverview,
  ImportResult,
  InstalledSnapshot,
  MarketMod,
  ModActionResult,
  ModFileListResult,
  ProxyStatus,
  RoleOption,
  RoleSyncResult,
  SubscriptionProfile,
  TempUsageInfo,
} from "../types";

export const toAssetUrl = (localPath: string): string => {
  if (!localPath) return "";
  return convertFileSrc(localPath);
};

export const api = {
  // 配置
  getSettings: () => invoke<AppSettings>("get_settings"),
  updateSettings: (settings: AppSettings) =>
    invoke<AppSettings>("update_settings", { settings }),

  // 角色分类 & 自发现新角色
  getRoleOptions: () => invoke<RoleOption[]>("get_role_options"),
  syncOnlineRoles: () => invoke<RoleSyncResult>("sync_online_roles"),
  upsertCustomRole: (en: string, zh: string, aliases: string[]) =>
    invoke<[AppSettings, RoleOption[]]>("upsert_custom_role_cmd", {
      en,
      zh,
      aliases,
    }),
  deleteCustomRole: (en: string) =>
    invoke<[AppSettings, RoleOption[]]>("delete_custom_role_cmd", { en }),

  // 已安装 Mod 管理
  scanInstalled: () => invoke<InstalledSnapshot>("scan_installed"),
  activateMod: (rawName: string) =>
    invoke<ModActionResult>("activate_mod_cmd", { rawName }),
  disableMod: (rawName: string) =>
    invoke<ModActionResult>("disable_mod_cmd", { rawName }),
  uninstallMod: (rawName: string) =>
    invoke<ModActionResult>("uninstall_mod_cmd", { rawName }),
  updateModMeta: (params: {
    rawName: string;
    roleEn: string;
    roleZh: string;
    style?: string;
    sourceType?: string;
    sourceLabel?: string;
    sourceUrl?: string;
  }) => invoke<ModActionResult>("update_mod_meta_cmd", params),
  updateModHotkey: (params: {
    rawName: string;
    section: string;
    iniPaths: string[];
    newRawKey: string;
  }) => invoke<ModActionResult>("update_mod_hotkey_cmd", params),
  getHotkeyOverview: () => invoke<HotkeyOverview>("get_hotkey_overview_cmd"),
  resolveConflicts: () => invoke<ModActionResult>("resolve_conflicts_cmd"),
  importLocalArchives: (paths: string[]) =>
    invoke<ImportResult>("import_local_archives_cmd", { paths }),
  fetchModPreviews: (modId: number) =>
    invoke<string[]>("fetch_mod_previews_cmd", { modId }),

  // 预设方案
  savePreset: (name: string, description: string) =>
    invoke<AppSettings>("save_preset_cmd", { name, description }),
  applyPreset: (presetId: string) =>
    invoke<ModActionResult>("apply_preset_cmd", { presetId }),
  deletePreset: (presetId: string) =>
    invoke<AppSettings>("delete_preset_cmd", { presetId }),

  // Mod 市场
  fetchMarketSubfeed: (startPage: number, count: number) =>
    invoke<MarketMod[]>("fetch_market_subfeed", { startPage, count }),
  fetchMarketByRole: (roleEn: string) =>
    invoke<MarketMod[]>("fetch_market_by_role_cmd", { roleEn }),
  fetchModFiles: (modId: number) =>
    invoke<ModFileListResult>("fetch_mod_files_cmd", { modId }),
  fetchMarketThumbnail: (modId: number, imageUrl: string) =>
    invoke<string>("fetch_market_thumbnail_cmd", { modId, imageUrl }),

  // 下载队列
  listDownloads: () => invoke<DownloadTaskSnapshot[]>("list_downloads"),
  enqueueDownload: (req: EnqueueDownloadRequest) =>
    invoke<DownloadTaskSnapshot>("enqueue_download", { req }),
  cancelDownload: (key: string) => invoke<void>("cancel_download", { key }),
  clearFinishedDownloads: () => invoke<void>("clear_finished_downloads"),
  clearAllDownloads: () => invoke<void>("clear_all_downloads"),
  getTempUsage: () => invoke<TempUsageInfo>("get_temp_usage_cmd"),
  clearTempFiles: () => invoke<ClearTempResult>("clear_temp_files_cmd"),

  // 代理与订阅
  resolveProxy: () => invoke<ProxyStatus>("resolve_proxy_cmd"),
  getProxyStatus: () => invoke<ProxyStatus>("get_proxy_status_cmd"),
  listSubscriptions: () => invoke<SubscriptionProfile[]>("list_subscriptions_cmd"),
  startSubscriptionProxy: (subFile: string, subName: string) =>
    invoke<ProxyStatus>("start_subscription_proxy_cmd", { subFile, subName }),
  stopSubscriptionProxy: () => invoke<ProxyStatus>("stop_subscription_proxy_cmd"),
  getExitNodes: (forDedicated: boolean, groupName?: string) =>
    invoke<ExitNodeInfo>("get_exit_nodes_cmd", {
      forDedicated,
      groupName: groupName || null,
    }),
  setExitNode: (forDedicated: boolean, nodeName: string, groupName?: string) =>
    invoke<ProxyStatus>("set_exit_node_cmd", {
      forDedicated,
      groupName: groupName || null,
      nodeName,
    }),

  // 游戏启动 & 文件浏览器
  launchGame: () => invoke<string>("launch_game_cmd"),
  openInExplorer: (path: string) =>
    invoke<void>("open_path_in_explorer", { path }),
};
