import React, { useEffect, useMemo, useState } from "react";
import { AlertTriangle, Check, Edit3, Keyboard, Search, X } from "lucide-react";
import { api } from "../api/tauri";
import type { GlobalHotkeyEntry, HotkeyOverview } from "../types";

/** 将浏览器 KeyboardEvent 转换为 3DMigoto/WWMI 标准按键表达式 */
export function keyboardEventToMigotoKey(e: React.KeyboardEvent): string | null {
  if (["Control", "Alt", "Shift", "Meta"].includes(e.key)) return null;
  const mods: string[] = [];
  if (e.ctrlKey) mods.push("CTRL");
  if (e.altKey) mods.push("ALT");
  if (e.shiftKey) mods.push("SHIFT");
  if (mods.length === 0) mods.push("no_modifiers");

  let main = "";
  const code = e.code;
  if (code === "ArrowUp") main = "VK_UP";
  else if (code === "ArrowDown") main = "VK_DOWN";
  else if (code === "ArrowLeft") main = "VK_LEFT";
  else if (code === "ArrowRight") main = "VK_RIGHT";
  else if (code.startsWith("Numpad") && code.length === 7) {
    main = `VK_NUMPAD${code.slice(6)}`;
  } else if (code.startsWith("F") && /^F\d{1,2}$/.test(code)) {
    main = `VK_${code}`;
  } else if (code === "Space") main = "VK_SPACE";
  else if (code === "Tab") main = "VK_TAB";
  else if (code === "BracketLeft") main = "VK_OEM_4";
  else if (code === "BracketRight") main = "VK_OEM_6";
  else if (code === "Minus") main = "VK_OEM_MINUS";
  else if (code === "Equal") main = "VK_OEM_PLUS";
  else if (code === "Comma") main = "VK_OEM_COMMA";
  else if (code === "Period") main = "VK_OEM_PERIOD";
  else if (code === "Slash") main = "VK_OEM_2";
  else if (code === "Backquote") main = "VK_OEM_3";
  else if (/^Key([A-Z])$/.test(code)) main = code.slice(3).toLowerCase();
  else if (/^Digit(\d)$/.test(code)) main = code.slice(5);
  else if (e.key.length === 1) main = e.key.toLowerCase();
  else return null;

  return `${mods.join(" ")} ${main}`;
}

interface Props {
  open: boolean;
  onClose: () => void;
  onHotkeyUpdated: (
    rawName: string,
    section: string,
    iniPaths: string[],
    newRawKey: string
  ) => Promise<void>;
}

const APP_SHORTCUTS: Array<{ keys: string; desc: string; scope: string }> = [
  { keys: "Ctrl + 1 / 2 / 3 / 4", desc: "快速切换「已安装 / 市场 / 下载队列 / 设置」标签页", scope: "全局" },
  { keys: "Ctrl + K", desc: "打开本快捷键总览与游戏内 Mod 按键速查表", scope: "全局" },
  { keys: "F5", desc: "刷新当前页面列表", scope: "全局" },
  { keys: "Esc", desc: "关闭当前弹窗", scope: "全局" },
  { keys: "↑ / ↓", desc: "在当前角色下切换选中的 Mod", scope: "已安装页" },
  { keys: "Space / 双击", desc: "快速启用（同角色互斥）或禁用选中 Mod", scope: "已安装页" },
  { keys: "← / →", desc: "切换右侧预览图（上一张 / 下一张）", scope: "已安装页" },
  { keys: "Delete", desc: "安全一键卸载选中 Mod（移至回收站）", scope: "已安装页" },
  { keys: "F10（游戏内）", desc: "WWMI 热重载所有 Mod 与 .ini 按键修改（切走角色再按效果最佳）", scope: "鸣潮游戏内" },
];

export const HotkeysModal: React.FC<Props> = ({
  open,
  onClose,
  onHotkeyUpdated,
}) => {
  const [innerTab, setInnerTab] = useState<"ingame" | "app">("ingame");
  const [overview, setOverview] = useState<HotkeyOverview | null>(null);
  const [loading, setLoading] = useState(false);
  const [search, setSearch] = useState("");
  const [showUiKeys, setShowUiKeys] = useState(false);
  const [onlyConflicts, setOnlyConflicts] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [recordedRaw, setRecordedRaw] = useState("");
  const [saving, setSaving] = useState(false);

  const load = async () => {
    setLoading(true);
    try {
      const ov = await api.getHotkeyOverview();
      setOverview(ov);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setEditingId(null);
      setRecordedRaw("");
      load();
    }
  }, [open]);

  const filteredEntries = useMemo<GlobalHotkeyEntry[]>(() => {
    if (!overview) return [];
    const q = search.trim().toLowerCase();
    return overview.entries.filter((e) => {
      if (!showUiKeys && e.hotkey.isUiControl) return false;
      if (onlyConflicts && e.conflictWith.length === 0) return false;
      if (!q) return true;
      return (
        e.modName.toLowerCase().includes(q) ||
        e.roleLabel.toLowerCase().includes(q) ||
        e.hotkey.label.toLowerCase().includes(q) ||
        e.hotkey.displayKey.toLowerCase().includes(q)
      );
    });
  }, [overview, showUiKeys, onlyConflicts, search]);

  if (!open) return null;

  const handleSaveKey = async (entry: GlobalHotkeyEntry) => {
    if (!recordedRaw.trim() || saving) return;
    setSaving(true);
    try {
      await onHotkeyUpdated(
        entry.modRawName,
        entry.hotkey.section,
        entry.hotkey.iniPaths,
        recordedRaw.trim()
      );
      setEditingId(null);
      setRecordedRaw("");
      await load();
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-xs p-4">
      <div className="w-full max-w-4xl max-h-[85vh] flex flex-col rounded-xl border border-slate-700/70 bg-[#171a22] shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between border-b border-slate-800 px-5 py-3.5 shrink-0">
          <div className="flex items-center gap-3">
            <Keyboard className="w-4 h-4 text-sky-400" />
            <span className="font-semibold text-slate-100">Mod 切换快捷键整理 & 速查</span>
            <div className="flex rounded-lg bg-[#101218] p-0.5 border border-slate-800 ml-2">
              <button
                onClick={() => setInnerTab("ingame")}
                className={`rounded-md px-3 py-1 text-xs font-medium cursor-pointer ${
                  innerTab === "ingame"
                    ? "bg-sky-500/20 text-sky-200"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                游戏内 Mod 切换键 ({overview?.entries.filter((e) => !e.hotkey.isUiControl).length ?? 0})
              </button>
              <button
                onClick={() => setInnerTab("app")}
                className={`rounded-md px-3 py-1 text-xs font-medium cursor-pointer ${
                  innerTab === "app"
                    ? "bg-sky-500/20 text-sky-200"
                    : "text-slate-400 hover:text-slate-200"
                }`}
              >
                管理器操作快捷键
              </button>
            </div>
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {innerTab === "ingame" ? (
          <div className="flex-1 flex flex-col min-h-0 p-4 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2 shrink-0">
              <div className="flex items-center gap-2">
                <div className="relative w-60">
                  <Search className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-slate-500" />
                  <input
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    placeholder="搜角色 / Mod / 部位 / 按键…"
                    className="w-full rounded-lg border border-slate-700/80 bg-[#101218] pl-8 pr-2.5 py-1.5 text-xs text-slate-100 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
                  />
                </div>
                <label className="inline-flex items-center gap-1.5 text-xs text-slate-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={showUiKeys}
                    onChange={(e) => setShowUiKeys(e.target.checked)}
                    className="accent-sky-500"
                  />
                  <span>显示悬浮 UI 鼠标交互键</span>
                </label>
                {overview && overview.conflictCount > 0 && (
                  <label className="inline-flex items-center gap-1.5 text-xs text-amber-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={onlyConflicts}
                      onChange={(e) => setOnlyConflicts(e.target.checked)}
                      className="accent-amber-500"
                    />
                    <span>只看撞车冲突 ({overview.conflictCount})</span>
                  </label>
                )}
              </div>

              <span className="text-[11px] text-slate-400">
                仅汇总当前「生效中」的 Mod · 改键后自动备份 .bak，回游戏按 <kbd className="rounded bg-slate-800 px-1 py-0.5 text-sky-300">F10</kbd> 生效
              </span>
            </div>

            <div className="flex-1 overflow-y-auto rounded-xl border border-slate-800 bg-[#111319]">
              {loading && !overview ? (
                <div className="py-12 text-center text-xs text-slate-400">
                  正在扫描所有生效 Mod 的 .ini 快捷键…
                </div>
              ) : filteredEntries.length === 0 ? (
                <div className="py-12 text-center text-xs text-slate-500">
                  没有符合条件的快捷键记录
                </div>
              ) : (
                <table className="w-full text-left border-collapse text-xs">
                  <thead className="sticky top-0 bg-[#151820] text-slate-400 border-b border-slate-800">
                    <tr>
                      <th className="py-2 pl-4 pr-2 font-medium w-24">角色</th>
                      <th className="py-2 px-2 font-medium">所属 Mod</th>
                      <th className="py-2 px-2 font-medium">切换功能 / 部位</th>
                      <th className="py-2 px-2 font-medium w-44">当前快捷键</th>
                      <th className="py-2 pl-2 pr-4 font-medium w-24 text-right">操作</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-slate-800/60">
                    {filteredEntries.map((entry) => {
                      const rowId = `${entry.modRawName}::${entry.hotkey.id}`;
                      const isEditing = editingId === rowId;
                      const hasConflict = entry.conflictWith.length > 0;
                      return (
                        <tr
                          key={rowId}
                          className={
                            hasConflict ? "bg-amber-500/5 hover:bg-amber-500/10" : "hover:bg-slate-800/40"
                          }
                        >
                          <td className="py-2.5 pl-4 pr-2 text-sky-300 font-medium">
                            {entry.roleLabel}
                          </td>
                          <td className="py-2.5 px-2 text-slate-200 max-w-[200px] truncate" title={entry.modName}>
                            {entry.modName}
                          </td>
                          <td className="py-2.5 px-2 text-slate-300">
                            <div className="flex items-center gap-1.5 flex-wrap">
                              <span>{entry.hotkey.label}</span>
                              {entry.hotkey.valuesCount > 1 && (
                                <span className="rounded bg-slate-800 px-1.5 py-0.5 text-[10px] text-slate-400">
                                  {entry.hotkey.valuesCount} 档
                                </span>
                              )}
                              {entry.hotkey.actionType === "hold" && (
                                <span className="rounded bg-purple-500/15 px-1.5 py-0.5 text-[10px] text-purple-300">
                                  按住
                                </span>
                              )}
                            </div>
                            {hasConflict && (
                              <div className="mt-0.5 flex items-center gap-1 text-[11px] text-amber-400">
                                <AlertTriangle className="w-3 h-3 shrink-0" />
                                <span>与「{entry.conflictWith.join("、")}」撞键</span>
                              </div>
                            )}
                          </td>
                          <td className="py-2.5 px-2">
                            {isEditing ? (
                              <input
                                autoFocus
                                readOnly
                                value={recordedRaw}
                                placeholder="直接按下新组合键…"
                                onKeyDown={(ev) => {
                                  ev.preventDefault();
                                  const converted = keyboardEventToMigotoKey(ev);
                                  if (converted) setRecordedRaw(converted);
                                }}
                                className="w-full rounded border border-sky-500 bg-[#1a2232] px-2 py-1 text-xs font-mono text-sky-200 placeholder:text-sky-400/70 focus:outline-none"
                              />
                            ) : (
                              <div className="flex items-center gap-1.5 flex-wrap">
                                <kbd className="rounded border border-slate-600/80 bg-[#1f2430] px-2 py-0.5 font-mono text-[11px] text-emerald-300">
                                  {entry.hotkey.displayKey}
                                </kbd>
                                {entry.hotkey.displayBack && (
                                  <span className="text-[11px] text-slate-500">
                                    反向{" "}
                                    <kbd className="rounded border border-slate-700 bg-[#1a1e28] px-1.5 py-0.5 font-mono text-slate-300">
                                      {entry.hotkey.displayBack}
                                    </kbd>
                                  </span>
                                )}
                              </div>
                            )}
                          </td>
                          <td className="py-2.5 pl-2 pr-4 text-right">
                            {isEditing ? (
                              <div className="inline-flex items-center gap-1">
                                <button
                                  disabled={!recordedRaw || saving}
                                  onClick={() => handleSaveKey(entry)}
                                  className="rounded bg-emerald-600 px-2 py-1 text-[11px] text-white hover:bg-emerald-500 disabled:opacity-40 cursor-pointer"
                                  title="保存写入 .ini"
                                >
                                  <Check className="w-3 h-3" />
                                </button>
                                <button
                                  onClick={() => {
                                    setEditingId(null);
                                    setRecordedRaw("");
                                  }}
                                  className="rounded bg-slate-700 px-2 py-1 text-[11px] text-slate-200 hover:bg-slate-600 cursor-pointer"
                                >
                                  <X className="w-3 h-3" />
                                </button>
                              </div>
                            ) : (
                              <button
                                onClick={() => {
                                  setEditingId(rowId);
                                  setRecordedRaw("");
                                }}
                                className="inline-flex items-center gap-1 rounded border border-slate-700 bg-[#1d212c] px-2 py-1 text-[11px] text-slate-300 hover:border-sky-500/60 hover:text-sky-300 cursor-pointer"
                              >
                                <Edit3 className="w-3 h-3" />
                                改键
                              </button>
                            )}
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              )}
            </div>
          </div>
        ) : (
          <div className="p-5 space-y-2.5 overflow-y-auto">
            {APP_SHORTCUTS.map((s) => (
              <div
                key={s.keys}
                className="flex items-center justify-between rounded-lg border border-slate-800 bg-[#13161d] px-4 py-2.5 text-xs"
              >
                <div className="flex items-center gap-3">
                  <span className="rounded bg-slate-800 px-2 py-0.5 text-[10px] text-slate-400 w-20 text-center">
                    {s.scope}
                  </span>
                  <span className="text-slate-200">{s.desc}</span>
                </div>
                <kbd className="rounded border border-slate-700 bg-[#1c212e] px-2.5 py-1 font-mono text-[11px] text-sky-300">
                  {s.keys}
                </kbd>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
