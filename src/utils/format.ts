export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const gb = 1024 ** 3;
  const mb = 1024 ** 2;
  const kb = 1024;
  if (bytes >= gb) return `${(bytes / gb).toFixed(2)} GB`;
  if (bytes >= mb) return `${(bytes / mb).toFixed(1)} MB`;
  if (bytes >= kb) return `${Math.round(bytes / kb)} KB`;
  return `${bytes} B`;
}

export function formatSpeed(bps: number): string {
  if (!bps || bps <= 0) return "";
  const mb = 1024 ** 2;
  const kb = 1024;
  if (bps >= mb) return `${(bps / mb).toFixed(2)} MB/s`;
  return `${Math.round(bps / kb)} KB/s`;
}

export const STYLE_ORDER = [
  "界面 - 指针",
  "界面 - 背景",
  "界面 - UI",
  "其他 / 工具",
  "角色 - 成人向",
  "角色 - 身材调整",
  "角色 - 泳装夏日",
  "角色 - 制服",
  "角色 - 和风国风",
  "角色 - 女仆兔女郎",
  "角色 - 礼服婚纱",
  "角色 - 哥特暗黑",
  "角色 - 幻想魔法",
  "角色 - 休闲日常",
  "角色 - 皮肤",
];
