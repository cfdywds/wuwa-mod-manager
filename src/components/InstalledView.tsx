import React, { useEffect, useMemo, useState } from "react";
import {
  AlertTriangle,
  Bookmark,
  Check,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Edit3,
  ExternalLink,
  FolderOpen,
  Image as ImageIcon,
  Keyboard,
  Layers,
  Play,
  RefreshCw,
  Search,
  ShieldAlert,
  Tag,
  Trash2,
  Upload,
  Users,
  X,
  XCircle,
} from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import { api, toAssetUrl } from "../api/tauri";
import type {
  InstalledMod,
  InstalledSnapshot,
  ModHotkey,
  RoleGroup,
  RoleOption,
} from "../types";
import { formatBytes, STYLE_ORDER } from "../utils/format";
import { keyboardEventToMigotoKey } from "./HotkeysModal";

interface Props {
  snapshot: InstalledSnapshot | null;
  loading: boolean;
  singlePerRole: boolean;
  modsPath: string;
  roleOptions: RoleOption[];
  isDragging: boolean;
  presetCount: number;
  selectedRoleKey: string;
  selectedModRaw: string;
  onSelectRole: (key: string) => void;
  onSelectMod: (rawName: string) => void;
  onToggleSinglePerRole: (val: boolean) => void;
  onRefresh: () => void;
  onActivate: (mod: InstalledMod) => Promise<void>;
  onDisable: (mod: InstalledMod) => Promise<void>;
  onUninstall: (mod: InstalledMod) => Promise<void>;
  onUpdateModMeta: (params: {
    rawName: string;
    roleEn: string;
    roleZh: string;
    style?: string;
    sourceType?: string;
    sourceLabel?: string;
    sourceUrl?: string;
  }) => Promise<void>;
  onUpdateHotkey: (
    rawName: string,
    section: string,
    iniPaths: string[],
    newRawKey: string
  ) => Promise<void>;
  onResolveConflicts: () => Promise<void>;
  onImportFiles: (paths: string[]) => Promise<void>;
  onOpenPresets: () => void;
  onOpenHotkeys: () => void;
  onOpenRoles: () => void;
  onLaunchGame: () => void;
}

const SOURCE_OPTIONS = [
  { value: "gamebanana", label: "GameBanana" },
  { value: "local_import", label: "本地导入" },
  { value: "community", label: "社区 / 搬运" },
  { value: "framework", label: "基础框架 / UI" },
  { value: "manual", label: "手动放入" },
];

export const InstalledView: React.FC<Props> = ({
  snapshot,
  loading,
  singlePerRole,
  modsPath,
  roleOptions,
  isDragging,
  presetCount,
  selectedRoleKey,
  selectedModRaw,
  onSelectRole,
  onSelectMod,
  onToggleSinglePerRole,
  onRefresh,
  onActivate,
  onDisable,
  onUninstall,
  onUpdateModMeta,
  onUpdateHotkey,
  onResolveConflicts,
  onImportFiles,
  onOpenPresets,
  onOpenHotkeys,
  onOpenRoles,
  onLaunchGame,
}) => {
  const [search, setSearch] = useState("");
  const [sourceFilter, setSourceFilter] = useState("ALL");
  const [styleFilter, setStyleFilter] = useState("ALL");
  const [imgIdx, setImgIdx] = useState(0);
  const [fetchedPreviews, setFetchedPreviews] = useState<Record<number, string[]>>({});
  const [fetchingPvId, setFetchingPvId] = useState<number | null>(null);
  const [confirmUninstall, setConfirmUninstall] = useState<InstalledMod | null>(null);

  // 编辑分类与来源面板
  const [editMetaOpen, setEditMetaOpen] = useState(false);
  const [editRoleEn, setEditRoleEn] = useState("");
  const [editStyle, setEditStyle] = useState("");
  const [editSourceType, setEditSourceType] = useState("manual");
  const [editSourceUrl, setEditSourceUrl] = useState("");

  // 内联改键状态
  const [showUiHotkeys, setShowUiHotkeys] = useState(false);
  const [editingHotkeyId, setEditingHotkeyId] = useState<string | null>(null);
  const [recordedRawKey, setRecordedRawKey] = useState("");

  const presentStyles = useMemo(() => {
    if (!snapshot) return [];
    const set = new Set<string>();
    snapshot.mods.forEach((m) => m.style && set.add(m.style));
    const ordered = STYLE_ORDER.filter((s) => set.has(s));
    for (const s of set) {
      if (!ordered.includes(s)) ordered.push(s);
    }
    return ordered;
  }, [snapshot]);

  const modMatchesFilters = (m: InstalledMod, q: string) => {
    if (sourceFilter !== "ALL" && m.sourceType !== sourceFilter) return false;
    if (styleFilter !== "ALL" && m.style !== styleFilter) return false;
    if (!q) return true;
    return (
      m.name.toLowerCase().includes(q) ||
      m.style.toLowerCase().includes(q) ||
      m.roleZh.toLowerCase().includes(q) ||
      m.roleEn.toLowerCase().includes(q) ||
      m.source.toLowerCase().includes(q) ||
      m.author.toLowerCase().includes(q)
    );
  };

  // 过滤左栏角色分组
  const filteredGroups = useMemo<RoleGroup[]>(() => {
    if (!snapshot) return [];
    const q = search.trim().toLowerCase();
    return snapshot.groups.filter((g) => {
      const modsInGroup = snapshot.mods.filter((m) => m.groupKey === g.key);
      if (sourceFilter !== "ALL" || styleFilter !== "ALL") {
        return modsInGroup.some((m) => modMatchesFilters(m, q));
      }
      if (!q) return true;
      if (g.title.toLowerCase().includes(q) || g.sub.toLowerCase().includes(q)) {
        return true;
      }
      return modsInGroup.some((m) => modMatchesFilters(m, q));
    });
  }, [snapshot, search, sourceFilter, styleFilter]);

  const activeGroup = useMemo(() => {
    return (
      filteredGroups.find((g) => g.key === selectedRoleKey) ||
      filteredGroups[0] ||
      null
    );
  }, [filteredGroups, selectedRoleKey]);

  const groupMods = useMemo<InstalledMod[]>(() => {
    if (!snapshot || !activeGroup) return [];
    const q = search.trim().toLowerCase();
    return snapshot.mods.filter((m) => {
      if (m.groupKey !== activeGroup.key) return false;
      if (sourceFilter !== "ALL" && m.sourceType !== sourceFilter) return false;
      if (styleFilter !== "ALL" && m.style !== styleFilter) return false;
      if (
        q &&
        !activeGroup.title.toLowerCase().includes(q) &&
        !activeGroup.sub.toLowerCase().includes(q)
      ) {
        return modMatchesFilters(m, q);
      }
      return true;
    });
  }, [snapshot, activeGroup, search, sourceFilter, styleFilter]);

  const activeMod = useMemo(() => {
    return (
      groupMods.find((m) => m.rawName === selectedModRaw) ||
      groupMods[0] ||
      null
    );
  }, [groupMods, selectedModRaw]);

  useEffect(() => {
    if (activeGroup && activeGroup.key !== selectedRoleKey) {
      onSelectRole(activeGroup.key);
    }
  }, [activeGroup, selectedRoleKey, onSelectRole]);

  useEffect(() => {
    setImgIdx(0);
    setEditMetaOpen(false);
    setEditingHotkeyId(null);
    setRecordedRawKey("");
    setShowUiHotkeys(false);
    if (activeMod) {
      setEditRoleEn(activeMod.roleEn || "");
      setEditStyle(activeMod.style || "角色 - 皮肤");
      setEditSourceType(activeMod.sourceType || "manual");
      setEditSourceUrl(activeMod.sourceUrl || "");
    }
  }, [activeMod?.rawName]);

  // 缺失本地预览图但有市场 modId 时自动联网补图并缓存
  useEffect(() => {
    if (!activeMod) return;
    if (activeMod.previews.length > 0 || activeMod.modId <= 0) return;
    if (fetchedPreviews[activeMod.modId] !== undefined) return;

    let cancelled = false;
    setFetchingPvId(activeMod.modId);
    api
      .fetchModPreviews(activeMod.modId)
      .then((paths) => {
        if (!cancelled) {
          setFetchedPreviews((prev) => ({ ...prev, [activeMod.modId]: paths }));
        }
      })
      .catch(() => {
        if (!cancelled) {
          setFetchedPreviews((prev) => ({ ...prev, [activeMod.modId]: [] }));
        }
      })
      .finally(() => {
        if (!cancelled) setFetchingPvId(null);
      });

    return () => {
      cancelled = true;
    };
  }, [activeMod, fetchedPreviews]);

  const currentPreviews = useMemo(() => {
    if (!activeMod) return [];
    if (activeMod.previews.length > 0) return activeMod.previews;
    if (activeMod.modId > 0 && fetchedPreviews[activeMod.modId]) {
      return fetchedPreviews[activeMod.modId];
    }
    return [];
  }, [activeMod, fetchedPreviews]);

  const previewOriginLabel = useMemo(() => {
    if (!activeMod || currentPreviews.length === 0) return "";
    if (activeMod.previewOrigin === "local") return "本地图片";
    return "市场图缓存";
  }, [activeMod, currentPreviews]);

  const safeImgIdx = currentPreviews.length > 0 ? imgIdx % currentPreviews.length : 0;
  const activeImgPath = currentPreviews[safeImgIdx] || "";

  // 键盘导航：↑/↓ 切换 Mod，←/→ 切预览图，Space 切换生效，Delete 卸载
  const handleModKeyDown = (e: React.KeyboardEvent, m: InstalledMod, idx: number) => {
    if (e.key === " ") {
      e.preventDefault();
      if (m.enabled) onDisable(m);
      else onActivate(m);
    } else if (e.key === "Delete") {
      e.preventDefault();
      setConfirmUninstall(m);
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      if (idx + 1 < groupMods.length) onSelectMod(groupMods[idx + 1].rawName);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (idx - 1 >= 0) onSelectMod(groupMods[idx - 1].rawName);
    } else if (e.key === "ArrowLeft" && currentPreviews.length > 1) {
      e.preventDefault();
      setImgIdx((i) => (i - 1 + currentPreviews.length) % currentPreviews.length);
    } else if (e.key === "ArrowRight" && currentPreviews.length > 1) {
      e.preventDefault();
      setImgIdx((i) => (i + 1) % currentPreviews.length);
    }
  };

  const handlePickImportArchives = async () => {
    const selected = await openDialog({
      multiple: true,
      title: "选择要导入的 Mod 压缩包",
      filters: [{ name: "压缩包", extensions: ["zip", "7z", "rar"] }],
    });
    if (!selected) return;
    const paths = Array.isArray(selected) ? selected : [selected];
    if (paths.length > 0) {
      await onImportFiles(paths);
    }
  };

  const primaryHotkeys: ModHotkey[] = useMemo(
    () => (activeMod ? activeMod.hotkeys.filter((h) => !h.isUiControl) : []),
    [activeMod]
  );
  const uiHotkeys: ModHotkey[] = useMemo(
    () => (activeMod ? activeMod.hotkeys.filter((h) => h.isUiControl) : []),
    [activeMod]
  );

  return (
    <div className="relative flex flex-col h-full overflow-hidden">
      {/* 拖放导入遮罩 */}
      {isDragging && (
        <div className="pointer-events-none absolute inset-3 z-40 flex flex-col items-center justify-center rounded-2xl border-2 border-dashed border-sky-400 bg-sky-950/75 backdrop-blur-xs">
          <Upload className="w-12 h-12 text-sky-300 mb-3" />
          <div className="text-lg font-semibold text-sky-100">
            松开即可导入本地 Mod 压缩包
          </div>
          <div className="text-xs text-sky-300/80 mt-1">
            支持 .zip / .7z / .rar，自动解压脱壳并识别角色归属
          </div>
        </div>
      )}

      {/* 顶部工具条 */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800/80 bg-[#151820] px-4 py-2.5 shrink-0">
        <div className="flex flex-wrap items-center gap-2 min-w-0">
          <div className="relative w-48">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-slate-500" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="搜角色 / Mod / 作者…"
              className="w-full rounded-lg border border-slate-700/80 bg-[#101218] pl-8 pr-2.5 py-1.5 text-xs text-slate-100 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
            />
          </div>

          <select
            value={sourceFilter}
            onChange={(e) => setSourceFilter(e.target.value)}
            className="rounded-lg border border-slate-700/80 bg-[#101218] px-2 py-1.5 text-xs text-slate-200 focus:border-sky-500 focus:outline-none"
            title="按 Mod 来源筛选"
          >
            <option value="ALL">全部来源</option>
            {SOURCE_OPTIONS.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </select>

          <select
            value={styleFilter}
            onChange={(e) => setStyleFilter(e.target.value)}
            className="rounded-lg border border-slate-700/80 bg-[#101218] px-2 py-1.5 text-xs text-slate-200 focus:border-sky-500 focus:outline-none max-w-36"
            title="按细分风格筛选"
          >
            <option value="ALL">全部风格</option>
            {presentStyles.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>

          <label className="inline-flex items-center gap-1.5 text-xs text-sky-300 cursor-pointer select-none ml-1">
            <input
              type="checkbox"
              checked={singlePerRole}
              onChange={(e) => onToggleSinglePerRole(e.target.checked)}
              className="accent-sky-500 rounded cursor-pointer"
            />
            <span>同角色单选</span>
          </label>

          {snapshot && snapshot.conflictCount > 0 && (
            <button
              onClick={onResolveConflicts}
              className="inline-flex items-center gap-1 rounded-lg border border-amber-500/50 bg-amber-500/15 px-2 py-1 text-xs font-medium text-amber-300 hover:bg-amber-500/25 cursor-pointer"
            >
              <ShieldAlert className="w-3.5 h-3.5" />
              修复 {snapshot.conflictCount} 冲突
            </button>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1.5 shrink-0">
          <button
            onClick={onOpenHotkeys}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1d212c] px-2.5 py-1.5 text-xs text-slate-200 hover:border-sky-500/50 hover:text-sky-300 cursor-pointer"
            title="查看所有生效 Mod 的游戏内切换按键与冲突检测 (Ctrl+K)"
          >
            <Keyboard className="w-3.5 h-3.5 text-emerald-400" />
            快捷键
          </button>
          <button
            onClick={onOpenRoles}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1d212c] px-2.5 py-1.5 text-xs text-slate-200 hover:border-sky-500/50 hover:text-sky-300 cursor-pointer"
            title="管理自发现的新角色、补填中文名与识别别名"
          >
            <Users className="w-3.5 h-3.5 text-sky-400" />
            角色词典
          </button>
          <button
            onClick={onOpenPresets}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1d212c] px-2.5 py-1.5 text-xs text-slate-200 hover:border-sky-500/50 hover:text-sky-300 cursor-pointer"
          >
            <Bookmark className="w-3.5 h-3.5 text-amber-300" />
            预设{presetCount > 0 ? `(${presetCount})` : ""}
          </button>
          <button
            onClick={handlePickImportArchives}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1d212c] px-2.5 py-1.5 text-xs text-slate-200 hover:border-sky-500/50 hover:text-sky-300 cursor-pointer"
          >
            <Upload className="w-3.5 h-3.5 text-sky-400" />
            导入
          </button>
          <button
            onClick={() => api.openInExplorer(modsPath)}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1d212c] p-1.5 text-slate-300 hover:border-slate-500 cursor-pointer"
            title="打开 Mods 目录"
          >
            <FolderOpen className="w-3.5 h-3.5" />
          </button>
          <button
            onClick={onRefresh}
            className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1d212c] p-1.5 text-slate-300 hover:border-slate-500 cursor-pointer"
            title="刷新 (F5)"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
          </button>
          <button
            onClick={onLaunchGame}
            className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/60 bg-emerald-600/20 px-3 py-1.5 text-xs font-medium text-emerald-300 hover:bg-emerald-600/35 cursor-pointer"
          >
            <Play className="w-3.5 h-3.5 fill-emerald-300" />
            启动游戏
          </button>
        </div>
      </div>

      {/* 三栏主体 */}
      <div className="flex flex-1 min-h-0 overflow-hidden">
        {/* 左栏：角色分组 */}
        <div className="w-60 shrink-0 border-r border-slate-800/80 bg-[#13161d] overflow-y-auto p-2 space-y-1">
          {filteredGroups.length === 0 ? (
            <div className="py-10 text-center text-xs text-slate-500">
              {loading ? "正在扫描 Mods 目录…" : "没有匹配的角色分组"}
            </div>
          ) : (
            filteredGroups.map((g) => {
              const selected = activeGroup?.key === g.key;
              return (
                <button
                  key={g.key}
                  onClick={() => {
                    onSelectRole(g.key);
                    onSelectMod("");
                  }}
                  className={`relative w-full text-left rounded-lg px-3 py-2.5 transition-colors cursor-pointer ${
                    selected
                      ? "bg-sky-500/15 border border-sky-500/40"
                      : "border border-transparent hover:bg-slate-800/60"
                  }`}
                >
                  <span
                    className={`absolute left-0.5 top-2.5 bottom-2.5 w-1 rounded-full ${
                      g.conflict
                        ? "bg-amber-400"
                        : g.enabled > 0
                          ? "bg-emerald-400"
                          : "bg-slate-700"
                    }`}
                  />
                  <div className="flex items-center justify-between gap-2 pl-1.5">
                    <div className="min-w-0 truncate">
                      <span
                        className={`text-sm font-medium ${
                          selected ? "text-white" : "text-slate-200"
                        }`}
                      >
                        {g.title}
                      </span>
                      {g.sub && g.sub !== g.title && (
                        <span className="ml-1.5 text-[11px] text-slate-500">{g.sub}</span>
                      )}
                    </div>
                    <span
                      className={`h-2 w-2 rounded-full shrink-0 ${
                        g.conflict
                          ? "bg-amber-400"
                          : g.enabled > 0
                            ? "bg-emerald-400"
                            : "bg-slate-600"
                      }`}
                    />
                  </div>
                  <div className="mt-1 flex items-center gap-2 pl-1.5 text-[11px]">
                    <span className="text-slate-400">已装 {g.count}</span>
                    {g.conflict ? (
                      <span className="text-amber-400 font-medium">
                        ⚠ {g.enabled} 个同时生效
                      </span>
                    ) : g.enabled > 0 ? (
                      <span className="text-emerald-400">生效 {g.enabled}</span>
                    ) : (
                      <span className="text-slate-500">未启用</span>
                    )}
                  </div>
                </button>
              );
            })
          )}
        </div>

        {/* 中栏：该角色的 Mod 卡片列表 */}
        <div className="flex-1 min-w-0 flex flex-col border-r border-slate-800/80 bg-[#111319]">
          <div className="flex items-center justify-between border-b border-slate-800/70 px-4 py-2.5 shrink-0">
            {activeGroup ? (
              <div className="flex items-center gap-2 min-w-0">
                <span className="text-sm font-semibold text-slate-100 truncate">
                  {activeGroup.title}
                </span>
                {activeGroup.sub && activeGroup.sub !== activeGroup.title && (
                  <span className="text-xs text-slate-500">{activeGroup.sub}</span>
                )}
                <span className="text-xs text-slate-400">
                  · 显示 {groupMods.length} / 生效 {activeGroup.enabled}
                </span>
                {activeGroup.conflict && (
                  <span className="inline-flex items-center gap-1 rounded bg-amber-500/15 px-2 py-0.5 text-[11px] text-amber-300">
                    <AlertTriangle className="w-3 h-3" />
                    双击任意项即可只保留它
                  </span>
                )}
              </div>
            ) : (
              <span className="text-xs text-slate-500">← 请先在左侧选择一个角色</span>
            )}
            <span className="text-[11px] text-slate-500 shrink-0 hidden xl:inline">
              ↑↓选模组 · Space启停 · ←→切图 · Del卸载
            </span>
          </div>

          <div className="flex-1 overflow-y-auto p-3 space-y-2">
            {groupMods.map((m, idx) => {
              const selected = activeMod?.rawName === m.rawName;
              const nonUiKeys = m.hotkeys.filter((h) => !h.isUiControl);
              return (
                <div
                  key={m.rawName}
                  tabIndex={0}
                  onClick={() => onSelectMod(m.rawName)}
                  onDoubleClick={() => (m.enabled ? onDisable(m) : onActivate(m))}
                  onKeyDown={(e) => handleModKeyDown(e, m, idx)}
                  className={`group rounded-xl border px-3.5 py-3 transition-all cursor-pointer outline-none ${
                    selected
                      ? "border-sky-500/60 bg-[#1b2434] shadow-sm"
                      : m.enabled
                        ? "border-emerald-500/30 bg-[#171d26] hover:border-emerald-500/50"
                        : "border-slate-800/90 bg-[#161922] hover:border-slate-700"
                  }`}
                >
                  <div className="flex items-start justify-between gap-3">
                    <div className="flex items-start gap-2.5 min-w-0">
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          if (m.enabled) onDisable(m);
                          else onActivate(m);
                        }}
                        title={m.enabled ? "点击禁用" : "点击设为生效"}
                        className="mt-0.5 shrink-0 cursor-pointer"
                      >
                        {m.enabled ? (
                          <span className="flex h-4 w-4 items-center justify-center rounded-full bg-emerald-400/20 ring-1 ring-emerald-400">
                            <span className="h-2 w-2 rounded-full bg-emerald-400" />
                          </span>
                        ) : (
                          <span className="block h-4 w-4 rounded-full border border-slate-500 group-hover:border-slate-300" />
                        )}
                      </button>
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span
                            className={`text-sm font-medium truncate ${
                              m.enabled ? "text-slate-100" : "text-slate-400"
                            }`}
                            title={m.name}
                          >
                            {m.name}
                          </span>
                          {nonUiKeys.length > 0 && (
                            <span
                              className="inline-flex items-center gap-0.5 rounded bg-emerald-500/10 border border-emerald-500/30 px-1.5 py-0.2 text-[10px] text-emerald-300 shrink-0"
                              title={`包含 ${nonUiKeys.length} 个游戏内切换快捷键`}
                            >
                              <Keyboard className="w-2.5 h-2.5" />
                              {nonUiKeys.length}
                            </span>
                          )}
                        </div>
                        <div className="mt-1 flex flex-wrap items-center gap-x-2 gap-y-0.5 text-[11px] text-slate-400">
                          <span className="text-sky-300/90">{m.style}</span>
                          <span>·</span>
                          <span>{formatBytes(m.size)}</span>
                          <span>·</span>
                          <span
                            className={
                              m.sourceType === "gamebanana"
                                ? "text-amber-300/90"
                                : m.sourceType === "local_import"
                                  ? "text-cyan-300/90"
                                  : "text-slate-400"
                            }
                          >
                            {m.source}
                          </span>
                          {m.author && (
                            <>
                              <span>·</span>
                              <span>by {m.author}</span>
                            </>
                          )}
                          {m.likes && (
                            <>
                              <span>·</span>
                              <span className="text-amber-300">♥ {m.likes}</span>
                            </>
                          )}
                        </div>
                      </div>
                    </div>

                    <div className="flex flex-col items-end gap-1 shrink-0">
                      <span
                        className={`rounded-md px-2 py-0.5 text-[11px] font-medium border ${
                          m.enabled
                            ? "border-emerald-500/50 bg-emerald-500/15 text-emerald-300"
                            : "border-slate-700 bg-slate-800/70 text-slate-400"
                        }`}
                      >
                        {m.enabled ? "生效中" : "已禁用"}
                      </span>
                      <span className="text-[10px] text-slate-500">{m.installedAt}</span>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        </div>

        {/* 右栏：预览图 + 详情（来源/分类可编辑）+ 游戏内快捷键卡片 + 操作 */}
        <div className="w-[390px] xl:w-[430px] shrink-0 flex flex-col bg-[#14171f] p-3.5 overflow-y-auto space-y-3">
          {/* 预览图画框 */}
          <div className="shrink-0">
            <div className="relative flex h-56 w-full items-center justify-center overflow-hidden rounded-xl border border-slate-800 bg-[#0d0f14]">
              {activeImgPath ? (
                <img
                  src={toAssetUrl(activeImgPath)}
                  alt={activeMod?.name}
                  onDoubleClick={() => openPath(activeImgPath)}
                  className="h-full w-full object-contain cursor-zoom-in"
                />
              ) : (
                <div className="flex flex-col items-center gap-2 text-xs text-slate-500 px-4 text-center">
                  <ImageIcon className="w-8 h-8 text-slate-700" />
                  <span>
                    {!activeMod
                      ? "选中 Mod 查看预览图"
                      : fetchingPvId === activeMod.modId
                        ? "正在从 GameBanana 联网补图…"
                        : "该 Mod 目录内暂无预览图"}
                  </span>
                </div>
              )}
            </div>

            <div className="mt-2 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1">
                <button
                  disabled={currentPreviews.length <= 1}
                  onClick={() =>
                    setImgIdx(
                      (i) =>
                        (i - 1 + currentPreviews.length) % Math.max(1, currentPreviews.length)
                    )
                  }
                  className="rounded-lg border border-slate-700/80 bg-[#1c202a] p-1.5 text-slate-300 hover:border-slate-500 disabled:opacity-35 cursor-pointer"
                >
                  <ChevronLeft className="w-3.5 h-3.5" />
                </button>
                <button
                  disabled={currentPreviews.length <= 1}
                  onClick={() =>
                    setImgIdx((i) => (i + 1) % Math.max(1, currentPreviews.length))
                  }
                  className="rounded-lg border border-slate-700/80 bg-[#1c202a] p-1.5 text-slate-300 hover:border-slate-500 disabled:opacity-35 cursor-pointer"
                >
                  <ChevronRight className="w-3.5 h-3.5" />
                </button>
              </div>
              <span className="text-xs text-slate-400 truncate">
                {currentPreviews.length > 0
                  ? `第 ${safeImgIdx + 1} / ${currentPreviews.length} 张 · ${previewOriginLabel}`
                  : "无预览图"}
              </span>
              <button
                disabled={!activeImgPath}
                onClick={() => activeImgPath && openPath(activeImgPath)}
                className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1c202a] px-2.5 py-1 text-xs text-slate-300 hover:border-slate-500 disabled:opacity-35 cursor-pointer"
              >
                <ExternalLink className="w-3 h-3" />
                原图
              </button>
            </div>
          </div>

          {/* 操作按钮组（置中更顺手） */}
          <div className="grid grid-cols-4 gap-1.5 shrink-0">
            <button
              disabled={!activeMod}
              onClick={() => activeMod && onActivate(activeMod)}
              className="inline-flex items-center justify-center gap-1 rounded-lg border border-emerald-500/50 bg-emerald-500/15 py-1.5 text-xs font-medium text-emerald-300 hover:bg-emerald-500/25 disabled:opacity-40 cursor-pointer"
            >
              <CheckCircle2 className="w-3.5 h-3.5" />
              生效
            </button>
            <button
              disabled={!activeMod || !activeMod.enabled}
              onClick={() => activeMod && onDisable(activeMod)}
              className="inline-flex items-center justify-center gap-1 rounded-lg border border-slate-700 bg-[#1c202a] py-1.5 text-xs text-slate-200 hover:border-slate-500 disabled:opacity-40 cursor-pointer"
            >
              <XCircle className="w-3.5 h-3.5" />
              禁用
            </button>
            <button
              disabled={!activeMod}
              onClick={() => activeMod && api.openInExplorer(activeMod.path)}
              className="inline-flex items-center justify-center gap-1 rounded-lg border border-slate-700 bg-[#1c202a] py-1.5 text-xs text-slate-200 hover:border-slate-500 disabled:opacity-40 cursor-pointer"
            >
              <FolderOpen className="w-3.5 h-3.5" />
              目录
            </button>
            <button
              disabled={!activeMod}
              onClick={() => activeMod && setConfirmUninstall(activeMod)}
              className="inline-flex items-center justify-center gap-1 rounded-lg border border-rose-500/40 bg-rose-500/10 py-1.5 text-xs font-medium text-rose-300 hover:bg-rose-500/20 disabled:opacity-40 cursor-pointer"
            >
              <Trash2 className="w-3.5 h-3.5" />
              卸载
            </button>
          </div>

          {/* 元数据与来源/分类编辑 */}
          {activeMod && (
            <div className="rounded-xl border border-slate-800/90 bg-[#101218] p-3 text-xs space-y-2 shrink-0">
              <div className="flex items-center justify-between gap-2 pb-1.5 border-b border-slate-800/80">
                <span className="font-semibold text-slate-200 truncate" title={activeMod.name}>
                  {activeMod.name}
                </span>
                <button
                  onClick={() => setEditMetaOpen((v) => !v)}
                  className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800/80 px-2 py-0.5 text-[10px] text-sky-300 hover:border-sky-500 cursor-pointer shrink-0"
                >
                  <Tag className="w-2.5 h-2.5" />
                  {editMetaOpen ? "收起编辑" : "改分类/来源"}
                </button>
              </div>

              {editMetaOpen && (
                <div className="rounded-lg border border-sky-500/30 bg-sky-500/5 p-2.5 space-y-2">
                  <div className="grid grid-cols-2 gap-1.5">
                    <div>
                      <div className="text-[10px] text-slate-400 mb-0.5">归属角色</div>
                      <select
                        value={editRoleEn}
                        onChange={(e) => setEditRoleEn(e.target.value)}
                        className="w-full rounded border border-slate-700 bg-[#181c26] px-2 py-1 text-xs text-slate-200 focus:outline-none"
                      >
                        <option value="">全局 / 未识别</option>
                        {roleOptions.map((r) => (
                          <option key={r.en} value={r.en}>
                            {r.display}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <div className="text-[10px] text-slate-400 mb-0.5">细分风格</div>
                      <select
                        value={editStyle}
                        onChange={(e) => setEditStyle(e.target.value)}
                        className="w-full rounded border border-slate-700 bg-[#181c26] px-2 py-1 text-xs text-slate-200 focus:outline-none"
                      >
                        {STYLE_ORDER.map((s) => (
                          <option key={s} value={s}>
                            {s}
                          </option>
                        ))}
                      </select>
                    </div>
                  </div>
                  <div className="grid grid-cols-2 gap-1.5">
                    <div>
                      <div className="text-[10px] text-slate-400 mb-0.5">Mod 来源</div>
                      <select
                        value={editSourceType}
                        onChange={(e) => setEditSourceType(e.target.value)}
                        className="w-full rounded border border-slate-700 bg-[#181c26] px-2 py-1 text-xs text-slate-200 focus:outline-none"
                      >
                        {SOURCE_OPTIONS.map((o) => (
                          <option key={o.value} value={o.value}>
                            {o.label}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <div className="text-[10px] text-slate-400 mb-0.5">原帖链接（可选）</div>
                      <input
                        value={editSourceUrl}
                        onChange={(e) => setEditSourceUrl(e.target.value)}
                        placeholder="https://..."
                        className="w-full rounded border border-slate-700 bg-[#181c26] px-2 py-1 text-xs text-slate-200 focus:outline-none"
                      />
                    </div>
                  </div>
                  <div className="flex justify-end">
                    <button
                      onClick={async () => {
                        const opt = roleOptions.find((r) => r.en === editRoleEn);
                        const srcOpt = SOURCE_OPTIONS.find((s) => s.value === editSourceType);
                        await onUpdateModMeta({
                          rawName: activeMod.rawName,
                          roleEn: editRoleEn,
                          roleZh: opt?.zh || "",
                          style: editStyle,
                          sourceType: editSourceType,
                          sourceLabel: srcOpt?.label,
                          sourceUrl: editSourceUrl.trim(),
                        });
                        setEditMetaOpen(false);
                      }}
                      className="rounded bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500 cursor-pointer"
                    >
                      保存修改
                    </button>
                  </div>
                </div>
              )}

              <div className="flex justify-between gap-2">
                <span className="text-slate-500">角色 / 风格</span>
                <span className="text-slate-200 text-right">
                  {activeMod.roleZh || activeMod.roleEn || "全局"} ·{" "}
                  <span className="text-sky-300">{activeMod.style}</span>
                </span>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-slate-500">来源</span>
                <div className="flex items-center gap-1.5">
                  <span className="text-slate-200">
                    {activeMod.source}
                    {activeMod.modId > 0 ? ` #${activeMod.modId}` : ""}
                  </span>
                  {activeMod.sourceUrl && (
                    <button
                      onClick={() => openUrl(activeMod.sourceUrl)}
                      className="inline-flex items-center gap-0.5 text-sky-400 hover:underline cursor-pointer"
                      title="在浏览器打开来源页面"
                    >
                      <ExternalLink className="w-3 h-3" />
                      原帖
                    </button>
                  )}
                </div>
              </div>
              <div className="flex justify-between gap-2">
                <span className="text-slate-500">体积 / 构成</span>
                <span className="text-slate-300">
                  {formatBytes(activeMod.size)} · ini {activeMod.iniCount} / 贴图{" "}
                  {activeMod.texCount} / 网格 {activeMod.meshCount}
                </span>
              </div>
              {activeMod.author && (
                <div className="flex justify-between gap-2">
                  <span className="text-slate-500">作者 / 时间</span>
                  <span className="text-slate-300">
                    {activeMod.author} {activeMod.likes ? `♥ ${activeMod.likes}` : ""} ·{" "}
                    {activeMod.installedAt}
                  </span>
                </div>
              )}
            </div>
          )}

          {/* 游戏内 Mod 切换快捷键卡片 */}
          {activeMod && (
            <div className="rounded-xl border border-slate-800/90 bg-[#101218] p-3 text-xs space-y-2 shrink-0">
              <div className="flex items-center justify-between">
                <div className="flex items-center gap-1.5 font-semibold text-slate-200">
                  <Keyboard className="w-3.5 h-3.5 text-emerald-400" />
                  <span>游戏内切换快捷键 ({primaryHotkeys.length})</span>
                </div>
                {uiHotkeys.length > 0 && (
                  <button
                    onClick={() => setShowUiHotkeys((v) => !v)}
                    className="text-[10px] text-slate-400 hover:text-sky-300 cursor-pointer"
                  >
                    {showUiHotkeys ? "隐藏" : "显示"} UI交互键 ({uiHotkeys.length})
                  </button>
                )}
              </div>

              {primaryHotkeys.length === 0 && !showUiHotkeys ? (
                <div className="text-[11px] text-slate-500 py-1">
                  该 Mod 未检测到 [Key...] 部位/外观切换键（启用后直接生效）。
                </div>
              ) : (
                <div className="space-y-1.5 max-h-52 overflow-y-auto pr-0.5">
                  {[...primaryHotkeys, ...(showUiHotkeys ? uiHotkeys : [])].map((hk) => {
                    const isEd = editingHotkeyId === hk.id;
                    return (
                      <div
                        key={hk.id}
                        className="flex items-center justify-between gap-2 rounded-lg border border-slate-800/90 bg-[#161a24] px-2.5 py-1.5"
                      >
                        <div className="min-w-0">
                          <div className="text-slate-200 truncate" title={hk.label}>
                            {hk.label}
                          </div>
                          <div className="text-[10px] text-slate-500">
                            {hk.valuesCount > 1 ? `${hk.valuesCount} 档循环` : hk.actionType === "hold" ? "按住触发" : hk.section}
                          </div>
                        </div>

                        {isEd ? (
                          <div className="flex items-center gap-1 shrink-0">
                            <input
                              autoFocus
                              readOnly
                              value={recordedRawKey}
                              placeholder="按下新键…"
                              onKeyDown={(ev) => {
                                ev.preventDefault();
                                const k = keyboardEventToMigotoKey(ev);
                                if (k) setRecordedRawKey(k);
                              }}
                              className="w-28 rounded border border-sky-500 bg-[#1a2232] px-1.5 py-0.5 text-[11px] font-mono text-sky-200 focus:outline-none"
                            />
                            <button
                              disabled={!recordedRawKey}
                              onClick={async () => {
                                await onUpdateHotkey(
                                  activeMod.rawName,
                                  hk.section,
                                  hk.iniPaths,
                                  recordedRawKey
                                );
                                setEditingHotkeyId(null);
                                setRecordedRawKey("");
                              }}
                              className="rounded bg-emerald-600 p-1 text-white hover:bg-emerald-500 disabled:opacity-40 cursor-pointer"
                              title="保存写入 .ini"
                            >
                              <Check className="w-3 h-3" />
                            </button>
                            <button
                              onClick={() => {
                                setEditingHotkeyId(null);
                                setRecordedRawKey("");
                              }}
                              className="rounded bg-slate-700 p-1 text-slate-200 cursor-pointer"
                            >
                              <X className="w-3 h-3" />
                            </button>
                          </div>
                        ) : (
                          <div className="flex items-center gap-1.5 shrink-0">
                            <kbd className="rounded border border-slate-600/80 bg-[#1f2430] px-1.5 py-0.5 font-mono text-[11px] text-emerald-300">
                              {hk.displayKey}
                            </kbd>
                            {hk.displayBack && (
                              <kbd
                                className="rounded border border-slate-700 bg-[#181c26] px-1 py-0.5 font-mono text-[10px] text-slate-400"
                                title="反向切换键"
                              >
                                {hk.displayBack}
                              </kbd>
                            )}
                            <button
                              onClick={() => {
                                setEditingHotkeyId(hk.id);
                                setRecordedRawKey("");
                              }}
                              className="rounded p-1 text-slate-500 hover:bg-slate-800 hover:text-sky-300 cursor-pointer"
                              title="修改此快捷键并写回 .ini"
                            >
                              <Edit3 className="w-3 h-3" />
                            </button>
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </div>
      </div>

      {/* 底部统计条 */}
      {snapshot && (
        <div className="flex items-center justify-between border-t border-slate-800/80 bg-[#13161d] px-4 py-1.5 text-[11px] text-slate-400 shrink-0">
          <div className="flex items-center gap-2 truncate">
            <Layers className="w-3.5 h-3.5 text-sky-400 shrink-0" />
            <span>
              共 <strong className="text-slate-200">{snapshot.mods.length}</strong> 个 Mod（生效{" "}
              <strong className="text-emerald-400">{snapshot.enabledCount}</strong> ｜ 禁用{" "}
              {snapshot.mods.length - snapshot.enabledCount}）· {snapshot.groups.length} 个分组 ·
              合计 {formatBytes(snapshot.totalSize)}
            </span>
          </div>
          <span className="text-slate-500 shrink-0 hidden md:inline">
            支持拖放 .zip/.7z/.rar 导入 · Ctrl+K 查快捷键 · 改完回游戏按 F10 重载
          </span>
        </div>
      )}

      {/* 卸载二次确认弹窗 */}
      {confirmUninstall && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-xs p-4">
          <div className="w-full max-w-md rounded-xl border border-rose-500/40 bg-[#171a22] p-5 shadow-2xl space-y-4">
            <div className="flex items-center gap-2 text-rose-300 font-semibold">
              <Trash2 className="w-4 h-4" />
              <span>确认一键卸载 Mod？</span>
            </div>
            <div className="rounded-lg border border-slate-800 bg-[#111319] p-3 text-xs space-y-1.5 text-slate-300">
              <div>
                <span className="text-slate-500">Mod 名称：</span>
                {confirmUninstall.name}
              </div>
              <div>
                <span className="text-slate-500">文件夹名：</span>
                {confirmUninstall.rawName}
              </div>
              <div>
                <span className="text-slate-500">占用空间：</span>
                {formatBytes(confirmUninstall.size)}
              </div>
            </div>
            <p className="text-xs text-slate-400">
              文件将安全移至系统回收站 / 废纸篓，如误删可随时还原。
            </p>
            <div className="flex justify-end gap-2">
              <button
                onClick={() => setConfirmUninstall(null)}
                className="rounded-lg border border-slate-700 bg-slate-800 px-4 py-1.5 text-xs text-slate-200 hover:bg-slate-700 cursor-pointer"
              >
                取消
              </button>
              <button
                onClick={async () => {
                  const target = confirmUninstall;
                  setConfirmUninstall(null);
                  await onUninstall(target);
                }}
                className="rounded-lg bg-rose-600 px-4 py-1.5 text-xs font-medium text-white hover:bg-rose-500 cursor-pointer"
              >
                确认移至回收站
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
