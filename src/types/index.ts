export interface ModPreset {
  id: string;
  name: string;
  description: string;
  enabledMods: string[];
  updatedAt: string;
}

export interface CustomRoleEntry {
  en: string;
  zh: string;
  aliases: string[];
  source: string;
  discoveredAt: string;
}

export interface AppSettings {
  proxyMode: "auto" | "manual" | "off" | "sub";
  proxyManual: string;
  dlProxySub: string;
  autoActivateOnInstall: boolean;
  singlePerRole: boolean;
  modsPath: string;
  launcherExe: string;
  extractorExe: string;
  mihomoExe: string;
  subProfilesDir: string;
  presets: ModPreset[];
  customRoles: CustomRoleEntry[];
}

export interface RoleOption {
  en: string;
  zh: string;
  display: string;
  source: string;
  aliases: string[];
  onlineCount?: number | null;
}

export interface RoleSyncResult {
  onlineCount: number;
  totalCount: number;
  newlyDiscovered: string[];
  options: RoleOption[];
  settings: AppSettings;
}

export interface ModHotkey {
  id: string;
  section: string;
  label: string;
  rawKey: string;
  displayKey: string;
  rawBack: string;
  displayBack: string;
  actionType: string;
  variable: string;
  valuesCount: number;
  isUiControl: boolean;
  iniPaths: string[];
}

export interface GlobalHotkeyEntry {
  modRawName: string;
  modName: string;
  groupKey: string;
  roleLabel: string;
  hotkey: ModHotkey;
  conflictWith: string[];
}

export interface HotkeyOverview {
  entries: GlobalHotkeyEntry[];
  conflictCount: number;
  modsWithKeys: number;
}

export interface InstalledMod {
  path: string;
  rawName: string;
  name: string;
  enabled: boolean;
  groupKey: string;
  roleZh: string;
  roleEn: string;
  style: string;
  author: string;
  likes: string;
  size: number;
  fileCount: number;
  iniCount: number;
  texCount: number;
  meshCount: number;
  modId: number;
  installedAt: string;
  source: string;
  sourceType: string;
  sourceUrl: string;
  previews: string[];
  previewOrigin: "local" | "cache" | "";
  hotkeys: ModHotkey[];
}

export interface RoleGroup {
  key: string;
  title: string;
  sub: string;
  count: number;
  enabled: number;
  isGlobal: boolean;
  conflict: boolean;
}

export interface InstalledSnapshot {
  mods: InstalledMod[];
  groups: RoleGroup[];
  totalSize: number;
  enabledCount: number;
  conflictCount: number;
  discoveredLocalRoles: [string, string][];
}

export interface ModActionResult {
  snapshot: InstalledSnapshot;
  newRawName: string;
  message: string;
}

export interface ImportResult {
  snapshot: InstalledSnapshot;
  imported: string[];
  failed: string[];
  message: string;
}

export interface MarketMod {
  id: number;
  name: string;
  nameZh: string;
  author: string;
  likes: number;
  category: string;
  categoryZh: string;
  rootCategory: string;
  rootCategoryZh: string;
  style: string;
  updated: number;
  updatedStr: string;
  image: string;
  installedFolder: string | null;
}

export interface ModDownloadFile {
  id: number;
  fileName: string;
  downloadUrl: string;
  fileSize: number;
  description: string;
  downloadCount: number;
  dateAddedStr: string;
}

export interface ModFileListResult {
  modId: number;
  modName: string;
  files: ModDownloadFile[];
}

export interface EnqueueDownloadRequest {
  modId: number;
  modName: string;
  roleZh: string;
  roleEn: string;
  style: string;
  author: string;
  likes: number;
  fileId?: number;
  fileName?: string;
  downloadUrl?: string;
  fileSize?: number;
}

export interface DownloadTaskSnapshot {
  key: string;
  modId: number;
  fileId: number | null;
  name: string;
  fileName: string;
  state: "queued" | "downloading" | "done" | "failed" | "cancelled";
  progress: number;
  downloadedBytes: number;
  totalBytes: number;
  speedBps: number;
  message: string;
  error: string;
  installedFolder: string;
}

export interface TempUsageInfo {
  totalBytes: number;
  cleanableBytes: number;
  activePartCount: number;
}

export interface ClearTempResult {
  freedBytes: number;
  remainBytes: number;
}

export interface ProxyStatus {
  mode: string;
  resolved: string;
  label: string;
  isFallback: boolean;
  systemProxy: string;
  activeGroup: string;
  dlProxyState: string;
  dlProxyName: string;
  dlProxySub: string;
  currentNode: string;
  canPickNode: boolean;
  hasSubProfiles: boolean;
  mihomoAvailable: boolean;
}

export interface SubscriptionProfile {
  file: string;
  path: string;
  name: string;
  sizeKb: number;
  updated: string;
  nodes: number;
  fastCount: number;
  note: string;
}

export interface ProxyNodeItem {
  name: string;
  delay: number | null;
  tag: string;
  active: boolean;
}

export interface ExitNodeInfo {
  forDedicated: boolean;
  api: string;
  group: string;
  availableGroups: string[];
  now: string;
  realNode: string;
  nodes: ProxyNodeItem[];
}

export interface GameLaunchStatus {
  state: "starting" | "waiting" | "running" | "failed";
  message: string;
  attempt: number;
  maxAttempt: number;
  secondsLeft: number;
}

export interface ModInstalledEvent {
  taskKey: string;
  modName: string;
  installedFolder: string;
  message: string;
}

export type ActiveTab = "installed" | "market" | "queue" | "settings";
