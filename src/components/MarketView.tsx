import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  Check,
  Download,
  ExternalLink,
  Heart,
  Image as ImageIcon,
  Plus,
  RefreshCw,
  Search,
  Trash2,
  WifiOff,
} from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, toAssetUrl } from "../api/tauri";
import type { MarketMod, ModDownloadFile, ProxyStatus, RoleOption } from "../types";
import { STYLE_ORDER } from "../utils/format";
import { MultiFileModal } from "./MultiFileModal";

interface Props {
  items: MarketMod[];
  loading: boolean;
  pageCursor: number;
  roleOptions: RoleOption[];
  selectedRoleFilter: string;
  proxyStatus: ProxyStatus | null;
  onChangeRoleFilter: (roleEn: string) => void;
  onLoadMore: () => void;
  onReload: () => void;
  onGoProxySettings: () => void;
  onRetryProxyAndReload: () => void;
  onEnqueueDownload: (mod: MarketMod, chosenFile?: ModDownloadFile) => Promise<void>;
  onUninstallByFolder: (rawName: string) => Promise<void>;
  onStatusMessage: (msg: string) => void;
}

export const MarketView: React.FC<Props> = ({
  items,
  loading,
  pageCursor,
  roleOptions,
  selectedRoleFilter,
  proxyStatus,
  onChangeRoleFilter,
  onLoadMore,
  onReload,
  onGoProxySettings,
  onRetryProxyAndReload,
  onEnqueueDownload,
  onUninstallByFolder,
  onStatusMessage,
}) => {
  const [search, setSearch] = useState("");
  const [styleFilter, setStyleFilter] = useState("ALL");
  const [sortBy, setSortBy] = useState<"likes" | "updated" | "name">("likes");
  const [selectedId, setSelectedId] = useState<number | null>(null);
  const [thumbLocal, setThumbLocal] = useState<string>("");
  const [thumbLoading, setThumbLoading] = useState(false);
  const thumbReqRef = useRef(0);

  const [multiOpen, setMultiOpen] = useState(false);
  const [multiMod, setMultiMod] = useState<MarketMod | null>(null);
  const [multiFiles, setMultiFiles] = useState<ModDownloadFile[]>([]);
  const [multiLoading, setMultiLoading] = useState(false);

  const presentStyles = useMemo(() => {
    const set = new Set<string>();
    items.forEach((m) => m.style && set.add(m.style));
    const ordered = STYLE_ORDER.filter((s) => set.has(s));
    for (const s of set) {
      if (!ordered.includes(s)) ordered.push(s);
    }
    return ordered;
  }, [items]);

  const filtered = useMemo(() => {
    let list = items;
    if (styleFilter !== "ALL") {
      list = list.filter((m) => m.style === styleFilter);
    }
    const q = search.trim().toLowerCase();
    if (q) {
      list = list.filter(
        (m) =>
          m.name.toLowerCase().includes(q) ||
          m.nameZh.toLowerCase().includes(q) ||
          m.category.toLowerCase().includes(q) ||
          m.categoryZh.toLowerCase().includes(q) ||
          m.author.toLowerCase().includes(q)
      );
    }
    const copy = [...list];
    if (sortBy === "likes") {
      copy.sort((a, b) => b.likes - a.likes || a.name.localeCompare(b.name));
    } else if (sortBy === "updated") {
      copy.sort((a, b) => b.updated - a.updated || a.name.localeCompare(b.name));
    } else {
      copy.sort((a, b) => a.name.localeCompare(b.name));
    }
    return copy;
  }, [items, styleFilter, search, sortBy]);

  const activeMod = useMemo(
    () => filtered.find((m) => m.id === selectedId) || filtered[0] || null,
    [filtered, selectedId]
  );

  useEffect(() => {
    const reqId = ++thumbReqRef.current;
    if (!activeMod || !activeMod.image) {
      setThumbLocal("");
      setThumbLoading(false);
      return;
    }
    setThumbLoading(true);
    setThumbLocal("");
    api
      .fetchMarketThumbnail(activeMod.id, activeMod.image)
      .then((localPath) => {
        if (thumbReqRef.current === reqId) setThumbLocal(localPath);
      })
      .catch(() => {
        if (thumbReqRef.current === reqId) setThumbLocal("");
      })
      .finally(() => {
        if (thumbReqRef.current === reqId) setThumbLoading(false);
      });
  }, [activeMod?.id, activeMod?.image]);

  const handleSmartDownload = async (mod: MarketMod) => {
    setMultiMod(mod);
    setMultiFiles([]);
    setMultiLoading(true);
    onStatusMessage(`正在查询「${mod.name}」的可用文件列表…`);
    try {
      const res = await api.fetchModFiles(mod.id);
      if (res.files.length <= 1) {
        setMultiLoading(false);
        await onEnqueueDownload(mod, res.files[0]);
      } else {
        setMultiFiles(res.files);
        setMultiLoading(false);
        setMultiOpen(true);
      }
    } catch (e) {
      setMultiLoading(false);
      onStatusMessage(`获取文件列表失败：${String(e)}`);
    }
  };

  return (
    <div className="flex flex-col h-full overflow-hidden">
      {/* 筛选栏 */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-slate-800/80 bg-[#151820] px-4 py-2.5 shrink-0">
        <div className="flex flex-wrap items-center gap-2">
          <div className="relative w-52">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 w-3.5 h-3.5 text-slate-500" />
            <input
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="搜索 Mod 名称 / 作者…"
              className="w-full rounded-lg border border-slate-700/80 bg-[#101218] pl-8 pr-2.5 py-1.5 text-xs text-slate-100 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
            />
          </div>

          <select
            value={styleFilter}
            onChange={(e) => setStyleFilter(e.target.value)}
            className="rounded-lg border border-slate-700/80 bg-[#101218] px-2.5 py-1.5 text-xs text-slate-200 focus:border-sky-500 focus:outline-none"
          >
            <option value="ALL">全部类型</option>
            {presentStyles.map((s) => (
              <option key={s} value={s}>
                {s}
              </option>
            ))}
          </select>

          <select
            value={selectedRoleFilter}
            onChange={(e) => {
              setStyleFilter("ALL");
              onChangeRoleFilter(e.target.value);
            }}
            className="rounded-lg border border-slate-700/80 bg-[#101218] px-2.5 py-1.5 text-xs text-slate-200 focus:border-sky-500 focus:outline-none max-w-56"
          >
            <option value="ALL">全部角色（最新时间线）</option>
            {roleOptions.map((r) => (
              <option key={r.en} value={r.en}>
                {r.display}
                {typeof r.onlineCount === "number" ? ` (${r.onlineCount})` : ""}
              </option>
            ))}
          </select>

          <select
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as "likes" | "updated" | "name")}
            className="rounded-lg border border-slate-700/80 bg-[#101218] px-2.5 py-1.5 text-xs text-slate-200 focus:border-sky-500 focus:outline-none"
          >
            <option value="likes">点赞最多</option>
            <option value="updated">最新发布</option>
            <option value="name">名称 A→Z</option>
          </select>
        </div>

        <div className="flex items-center gap-2 shrink-0">
          {selectedRoleFilter === "ALL" && (
            <button
              disabled={loading}
              onClick={onLoadMore}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1d212c] px-2.5 py-1.5 text-xs text-slate-200 hover:border-sky-500/50 disabled:opacity-40 cursor-pointer"
            >
              <Plus className="w-3.5 h-3.5 text-sky-400" />
              加载更多
            </button>
          )}
          <button
            disabled={loading}
            onClick={onReload}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700/80 bg-[#1d212c] px-2.5 py-1.5 text-xs text-slate-200 hover:border-slate-600 disabled:opacity-40 cursor-pointer"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
            重新加载
          </button>
        </div>
      </div>

      {/* 代理诊断提示条（仅在未连上代理且市场无数据时显示） */}
      {!loading && items.length === 0 && proxyStatus && !proxyStatus.resolved && (
        <div className="flex items-center justify-between gap-3 border-b border-amber-500/30 bg-amber-500/10 px-4 py-2.5 text-xs text-amber-200 shrink-0">
          <div className="flex items-center gap-2">
            <WifiOff className="w-4 h-4 text-amber-400 shrink-0" />
            <span>
              GameBanana 市场在部分网络环境下直连容易超时，当前未检测到可用代理（{proxyStatus.label}）。请先开启本机代理（如 Clash / Mihomo / v2rayN）后点击重试。
            </span>
          </div>
          <div className="flex items-center gap-2 shrink-0">
            <button
              onClick={onRetryProxyAndReload}
              className="rounded-lg bg-amber-500/25 px-3 py-1 text-amber-100 hover:bg-amber-500/35 cursor-pointer"
            >
              重测本机代理并加载
            </button>
            <button
              onClick={onGoProxySettings}
              className="rounded-lg border border-amber-500/40 px-2.5 py-1 text-amber-200 hover:bg-amber-500/20 cursor-pointer"
            >
              代理设置
            </button>
          </div>
        </div>
      )}

      {/* 主体：列表 + 右侧预览 */}
      <div className="flex flex-1 min-h-0 overflow-hidden">
        <div className="flex-1 min-w-0 overflow-y-auto border-r border-slate-800/80">
          <table className="w-full text-left border-collapse text-xs">
            <thead className="sticky top-0 z-10 bg-[#151820] text-slate-400 border-b border-slate-800">
              <tr>
                <th className="py-2.5 pl-4 pr-2 font-medium">Mod 名称</th>
                <th className="py-2.5 px-2 font-medium w-28">类型</th>
                <th className="py-2.5 px-2 font-medium w-24">角色</th>
                <th className="py-2.5 px-2 font-medium w-24">作者</th>
                <th className="py-2.5 px-2 font-medium w-16 text-right">点赞</th>
                <th className="py-2.5 pl-2 pr-4 font-medium w-24 text-right">更新</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/60">
              {loading && filtered.length === 0 ? (
                <tr>
                  <td colSpan={6} className="py-16 text-center text-slate-500">
                    正在从 GameBanana 获取 Mod 列表…
                  </td>
                </tr>
              ) : filtered.length === 0 ? (
                <tr>
                  <td colSpan={6} className="py-16 text-center text-slate-500">
                    没有符合筛选条件的 Mod
                  </td>
                </tr>
              ) : (
                filtered.map((m) => {
                  const isSel = activeMod?.id === m.id;
                  const isInst = Boolean(m.installedFolder);
                  return (
                    <tr
                      key={m.id}
                      onClick={() => setSelectedId(m.id)}
                      onDoubleClick={() => handleSmartDownload(m)}
                      className={`cursor-pointer transition-colors ${
                        isSel ? "bg-sky-500/15" : "hover:bg-slate-800/50"
                      }`}
                    >
                      <td className="py-2.5 pl-4 pr-2 max-w-0">
                        <div className="flex items-center gap-1.5 truncate">
                          {isInst && (
                            <span className="inline-flex items-center gap-0.5 rounded bg-cyan-500/15 px-1.5 py-0.5 text-[10px] font-medium text-cyan-300 shrink-0">
                              <Check className="w-2.5 h-2.5" />
                              已装
                            </span>
                          )}
                          <span
                            className={`truncate font-medium ${
                              isInst
                                ? "text-cyan-200"
                                : m.likes >= 1000
                                  ? "text-amber-300"
                                  : m.likes >= 300
                                    ? "text-emerald-300"
                                    : "text-slate-200"
                            }`}
                            title={`${m.name}${m.nameZh ? ` 【${m.nameZh}】` : ""}`}
                          >
                            {m.name}
                          </span>
                          {m.nameZh && (
                            <span className="text-slate-400 truncate hidden xl:inline">
                              【{m.nameZh}】
                            </span>
                          )}
                        </div>
                      </td>
                      <td className="py-2.5 px-2 text-slate-400 truncate">{m.style || "—"}</td>
                      <td className="py-2.5 px-2 text-slate-300 truncate">
                        {m.categoryZh || m.category || "—"}
                      </td>
                      <td className="py-2.5 px-2 text-slate-400 truncate">{m.author}</td>
                      <td className="py-2.5 px-2 text-right font-mono text-slate-300">
                        {m.likes}
                      </td>
                      <td className="py-2.5 pl-2 pr-4 text-right text-slate-500 font-mono">
                        {m.updatedStr}
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>

        {/* 右侧预览与下载操作 */}
        <div className="w-[360px] xl:w-[400px] shrink-0 flex flex-col bg-[#14171f] p-4 overflow-y-auto">
          <div className="relative flex h-72 w-full items-center justify-center overflow-hidden rounded-xl border border-slate-800 bg-[#0d0f14] shrink-0">
            {thumbLocal ? (
              <img
                src={toAssetUrl(thumbLocal)}
                alt={activeMod?.name}
                className="h-full w-full object-contain"
              />
            ) : (
              <div className="flex flex-col items-center gap-2 text-xs text-slate-500">
                <ImageIcon className="w-8 h-8 text-slate-700" />
                <span>
                  {!activeMod
                    ? "选中一行查看预览图"
                    : thumbLoading
                      ? "正在通过当前代理加载预览图…"
                      : "暂无预览图或加载失败"}
                </span>
              </div>
            )}
          </div>

          {activeMod && (
            <div className="mt-3.5 space-y-2.5 flex-1">
              <div>
                <div className="text-sm font-semibold text-slate-100 leading-snug break-words">
                  {activeMod.name}
                </div>
                {activeMod.nameZh && (
                  <div className="text-xs text-sky-300 mt-0.5">{activeMod.nameZh}</div>
                )}
              </div>

              <div className="rounded-xl border border-slate-800 bg-[#101218] p-3 text-xs space-y-1.5 text-slate-300">
                <div className="flex justify-between">
                  <span className="text-slate-500">角色分类</span>
                  <span>
                    {activeMod.categoryZh
                      ? `${activeMod.categoryZh} (${activeMod.category})`
                      : activeMod.category || "—"}
                  </span>
                </div>
                <div className="flex justify-between">
                  <span className="text-slate-500">细分风格</span>
                  <span>{activeMod.style}</span>
                </div>
                <div className="flex justify-between">
                  <span className="text-slate-500">作者 / 热度</span>
                  <span className="inline-flex items-center gap-1.5">
                    {activeMod.author}
                    <span className="inline-flex items-center gap-0.5 text-amber-300">
                      <Heart className="w-3 h-3 fill-amber-300" />
                      {activeMod.likes}
                    </span>
                  </span>
                </div>
                <div className="flex justify-between">
                  <span className="text-slate-500">更新时间</span>
                  <span>{activeMod.updatedStr}</span>
                </div>
                {activeMod.installedFolder && (
                  <div className="flex justify-between gap-2 pt-1 border-t border-slate-800">
                    <span className="text-cyan-400 shrink-0">✔ 本地已装</span>
                    <span className="text-cyan-200 truncate">{activeMod.installedFolder}</span>
                  </div>
                )}
              </div>
            </div>
          )}

          <div className="mt-4 space-y-2 shrink-0">
            <button
              disabled={!activeMod || multiLoading}
              onClick={() => activeMod && handleSmartDownload(activeMod)}
              className="w-full inline-flex items-center justify-center gap-2 rounded-lg bg-sky-600 py-2.5 text-xs font-semibold text-white hover:bg-sky-500 disabled:opacity-40 cursor-pointer"
            >
              <Download className="w-4 h-4" />
              {multiLoading ? "正在读取文件列表…" : "下载并安装（支持多版本自选）"}
            </button>
            <div className="grid grid-cols-2 gap-2">
              <button
                disabled={!activeMod?.installedFolder}
                onClick={() =>
                  activeMod?.installedFolder &&
                  onUninstallByFolder(activeMod.installedFolder)
                }
                className="inline-flex items-center justify-center gap-1.5 rounded-lg border border-rose-500/40 bg-rose-500/10 py-2 text-xs text-rose-300 hover:bg-rose-500/20 disabled:opacity-35 cursor-pointer"
              >
                <Trash2 className="w-3.5 h-3.5" />
                一键卸载
              </button>
              <button
                disabled={!activeMod}
                onClick={() =>
                  activeMod && openUrl(`https://gamebanana.com/mods/${activeMod.id}`)
                }
                className="inline-flex items-center justify-center gap-1.5 rounded-lg border border-slate-700 bg-[#1c202a] py-2 text-xs text-slate-200 hover:border-slate-500 disabled:opacity-35 cursor-pointer"
              >
                <ExternalLink className="w-3.5 h-3.5" />
                打开原帖
              </button>
            </div>
          </div>
        </div>
      </div>

      {/* 底部提示 */}
      <div className="flex items-center justify-between border-t border-slate-800/80 bg-[#13161d] px-4 py-1.5 text-[11px] text-slate-400 shrink-0">
        <span>
          当前列表共 <strong className="text-slate-200">{filtered.length}</strong> 条
          {selectedRoleFilter === "ALL" && pageCursor > 0 ? `（已抓取 ${pageCursor} 页）` : ""}
        </span>
        <span className="text-slate-500">
          市场浏览与下载共用代理通道 · 双击下载，多版本包自动弹窗自选
        </span>
      </div>

      <MultiFileModal
        open={multiOpen}
        mod={multiMod}
        files={multiFiles}
        loading={multiLoading}
        onClose={() => setMultiOpen(false)}
        onSelectFile={(mod, file) => {
          onEnqueueDownload(mod, file);
        }}
      />
    </div>
  );
};
