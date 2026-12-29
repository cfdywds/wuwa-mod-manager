import React, { useEffect, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Eraser,
  Info,
  Radio,
  RefreshCw,
  Trash2,
  Waypoints,
  XCircle,
} from "lucide-react";
import { api } from "../api/tauri";
import type {
  AppSettings,
  DownloadTaskSnapshot,
  ProxyStatus,
  TempUsageInfo,
} from "../types";
import { formatBytes, formatSpeed } from "../utils/format";
import { NodePickerModal } from "./NodePickerModal";
import { SubPickerModal } from "./SubPickerModal";

interface Props {
  tasks: DownloadTaskSnapshot[];
  settings: AppSettings;
  proxyStatus: ProxyStatus | null;
  onUpdateSettings: (patch: Partial<AppSettings>) => Promise<void>;
  onResolveProxy: () => Promise<void>;
  onProxyStatusChanged: (st: ProxyStatus, msg: string) => void;
  onGoSettings: () => void;
  onStatusMessage: (msg: string) => void;
}

export const QueueView: React.FC<Props> = ({
  tasks,
  settings,
  proxyStatus,
  onUpdateSettings,
  onResolveProxy,
  onProxyStatusChanged,
  onGoSettings,
  onStatusMessage,
}) => {
  const [manualInput, setManualInput] = useState(settings.proxyManual || "127.0.0.1:7890");
  const [checkingProxy, setCheckingProxy] = useState(false);
  const [tempInfo, setTempInfo] = useState<TempUsageInfo | null>(null);
  const [nodeModalOpen, setNodeModalOpen] = useState(false);
  const [subModalOpen, setSubModalOpen] = useState(false);

  const refreshTemp = () => {
    api.getTempUsage().then(setTempInfo).catch(() => {});
  };

  useEffect(() => {
    setManualInput(settings.proxyManual || "127.0.0.1:7890");
  }, [settings.proxyManual]);

  useEffect(() => {
    refreshTemp();
  }, [tasks.length]);

  const handleModeChange = async (mode: AppSettings["proxyMode"]) => {
    await onUpdateSettings({ proxyMode: mode, proxyManual: manualInput });
    if (mode === "sub" && proxyStatus?.dlProxyState !== "ready") {
      setSubModalOpen(true);
    }
    setCheckingProxy(true);
    try {
      await onResolveProxy();
    } finally {
      setCheckingProxy(false);
    }
  };

  const handleCheckProxy = async () => {
    setCheckingProxy(true);
    try {
      if (settings.proxyMode === "manual") {
        await onUpdateSettings({ proxyManual: manualInput });
      }
      await onResolveProxy();
    } finally {
      setCheckingProxy(false);
    }
  };

  const handleCleanTemp = async () => {
    const info = await api.getTempUsage();
    setTempInfo(info);
    if (info.cleanableBytes <= 0) {
      onStatusMessage(
        info.totalBytes > 0
          ? `没有可清理的临时文件（${formatBytes(info.totalBytes)} 属于活跃下载分片，已自动保护）`
          : "临时目录已经很干净，没有可清理文件"
      );
      return;
    }
    const res = await api.clearTempFiles();
    refreshTemp();
    onStatusMessage(
      `临时目录已清理：释放 ${formatBytes(res.freedBytes)}，当前残留 ${formatBytes(res.remainBytes)}`
    );
  };

  const isDedicatedActive =
    settings.proxyMode === "sub" && proxyStatus?.dlProxyState === "ready";
  const activeCount = tasks.filter((t) => t.state === "downloading").length;

  return (
    <div className="flex flex-col h-full overflow-hidden">
      {/* 代理通道配置条 */}
      <div className="border-b border-slate-800/80 bg-[#151820] px-4 py-3 space-y-2.5 shrink-0">
        {/* 旧版 sub 模式缺失 mihomo 时的友好迁移提示 */}
        {settings.proxyMode === "sub" && proxyStatus && !proxyStatus.mihomoAvailable && (
          <div className="flex items-center justify-between gap-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-xs text-amber-200">
            <div className="flex items-center gap-2">
              <AlertTriangle className="w-4 h-4 text-amber-400 shrink-0" />
              <span>
                检测到配置仍停留在「独立订阅」模式，但本机未配置 mihomo 内核路径，目前已自动回退至本机代理。推荐直接切换为「直接走本机代理（自动检测）」，省去多余内核进程。
              </span>
            </div>
            <button
              onClick={() => handleModeChange("auto")}
              className="shrink-0 rounded-lg bg-amber-500/25 px-3 py-1 font-medium text-amber-100 hover:bg-amber-500/35 cursor-pointer"
            >
              一键切为本机代理（推荐）
            </button>
          </div>
        )}

        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-xs text-slate-400">网络通道</span>
            <select
              value={settings.proxyMode}
              onChange={(e) => handleModeChange(e.target.value as AppSettings["proxyMode"])}
              className="rounded-lg border border-slate-700/80 bg-[#101218] px-2.5 py-1.5 text-xs text-slate-200 focus:border-sky-500 focus:outline-none"
            >
              <option value="auto">直接走本机代理 · 自动检测（推荐）</option>
              <option value="manual">手动指定代理地址</option>
              <option value="off">直连（仅全局 TUN / 海外环境）</option>
              <option value="sub">高级：独立订阅隔离出口（7892）</option>
            </select>

            {settings.proxyMode === "manual" && (
              <input
                value={manualInput}
                onChange={(e) => setManualInput(e.target.value)}
                onBlur={() => onUpdateSettings({ proxyManual: manualInput })}
                placeholder="127.0.0.1:7890 或 socks5://..."
                className="w-44 rounded-lg border border-slate-700/80 bg-[#101218] px-2.5 py-1.5 text-xs text-slate-100 focus:border-sky-500 focus:outline-none"
              />
            )}

            <button
              disabled={checkingProxy}
              onClick={handleCheckProxy}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1d212c] px-2.5 py-1.5 text-xs text-slate-200 hover:border-sky-500/50 cursor-pointer"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${checkingProxy ? "animate-spin" : ""}`} />
              检测连通
            </button>

            <button
              disabled={!proxyStatus?.canPickNode}
              onClick={() => setNodeModalOpen(true)}
              className="inline-flex items-center gap-1 rounded-lg border border-slate-700/80 bg-[#1d212c] px-2.5 py-1.5 text-xs text-slate-200 hover:border-emerald-500/50 disabled:opacity-40 cursor-pointer"
              title="自动对接 Clash / Mihomo 控制接口切换节点"
            >
              <Radio className="w-3.5 h-3.5 text-emerald-400" />
              切换节点
            </button>

            {settings.proxyMode === "sub" && (
              <button
                onClick={() => setSubModalOpen(true)}
                className={`inline-flex items-center gap-1 rounded-lg border px-2.5 py-1.5 text-xs cursor-pointer ${
                  proxyStatus?.dlProxyState !== "ready"
                    ? "border-amber-500/60 bg-amber-500/15 text-amber-300"
                    : "border-slate-700/80 bg-[#1d212c] text-slate-200 hover:border-sky-500/50"
                }`}
              >
                <Waypoints className="w-3.5 h-3.5 text-sky-400" />
                独立订阅…
              </button>
            )}
          </div>

          <label className="inline-flex items-center gap-1.5 text-xs text-emerald-300 cursor-pointer select-none">
            <input
              type="checkbox"
              checked={settings.autoActivateOnInstall}
              onChange={(e) =>
                onUpdateSettings({ autoActivateOnInstall: e.target.checked })
              }
              className="accent-emerald-500 rounded cursor-pointer"
            />
            <span>下载完成后自动设为该角色生效</span>
          </label>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
          <div className="flex items-center gap-2 min-w-0">
            <span
              className={`h-2 w-2 rounded-full shrink-0 ${
                proxyStatus?.resolved
                  ? proxyStatus.isFallback
                    ? "bg-amber-400"
                    : "bg-emerald-400"
                  : "bg-slate-500"
              }`}
            />
            <span
              className={`truncate ${
                proxyStatus?.resolved
                  ? proxyStatus.isFallback
                    ? "text-amber-300"
                    : "text-emerald-300"
                  : "text-amber-300"
              }`}
            >
              当前生效：{proxyStatus ? proxyStatus.label : "检测中…"}
              {proxyStatus?.activeGroup ? `（策略组：${proxyStatus.activeGroup}）` : ""}
            </span>
            {proxyStatus?.systemProxy && (
              <span className="rounded bg-slate-800 px-1.5 py-0.5 text-[10px] text-slate-400 shrink-0">
                系统代理：{proxyStatus.systemProxy}
              </span>
            )}
          </div>
          <span className="inline-flex items-center gap-1 text-[11px] text-slate-400 shrink-0">
            <Info className="w-3 h-3 text-sky-400" />
            市场浏览、缩略图、新角色同步与 8 线程下载统一共用此通道
          </span>
        </div>
      </div>

      {/* 队列列表 */}
      <div className="flex-1 overflow-y-auto p-4 space-y-2.5">
        {tasks.length === 0 ? (
          <div className="flex flex-col items-center justify-center h-full text-center text-slate-500 space-y-1.5">
            <div className="text-sm font-medium text-slate-400">下载队列为空</div>
            <div className="text-xs">
              在「Mod 市场」双击任意条目即可加入队列，支持断点续传与 25 轮残片自动补齐
            </div>
          </div>
        ) : (
          tasks.map((t) => (
            <div
              key={t.key}
              className="rounded-xl border border-slate-800 bg-[#161922] px-4 py-3 space-y-2"
            >
              <div className="flex items-center justify-between gap-3">
                <div className="flex items-center gap-2.5 min-w-0">
                  <span
                    className={`rounded-md px-2 py-0.5 text-[11px] font-medium shrink-0 ${
                      t.state === "downloading"
                        ? "bg-sky-500/20 text-sky-300"
                        : t.state === "done"
                          ? "bg-emerald-500/20 text-emerald-300"
                          : t.state === "failed"
                            ? "bg-rose-500/20 text-rose-300"
                            : t.state === "cancelled"
                              ? "bg-slate-700/60 text-slate-400"
                              : "bg-amber-500/15 text-amber-300"
                    }`}
                  >
                    {t.state === "downloading"
                      ? "下载中"
                      : t.state === "done"
                        ? "已完成"
                        : t.state === "failed"
                          ? "失败"
                          : t.state === "cancelled"
                            ? "已取消"
                            : "排队中"}
                  </span>
                  <span className="text-sm font-medium text-slate-100 truncate">{t.name}</span>
                  {t.fileName && (
                    <span className="text-xs text-slate-500 truncate hidden md:inline">
                      ({t.fileName})
                    </span>
                  )}
                </div>

                <div className="flex items-center gap-3 shrink-0">
                  {t.state === "downloading" && (
                    <span className="font-mono text-xs text-sky-300">
                      {t.progress.toFixed(1)}%
                      {t.speedBps > 0 ? ` · ${formatSpeed(t.speedBps)}` : ""}
                    </span>
                  )}
                  {(t.state === "downloading" || t.state === "queued") && (
                    <button
                      onClick={() => api.cancelDownload(t.key)}
                      className="inline-flex items-center gap-1 rounded border border-slate-700 bg-slate-800 px-2 py-1 text-[11px] text-slate-300 hover:border-rose-500/50 hover:text-rose-300 cursor-pointer"
                    >
                      <XCircle className="w-3 h-3" />
                      取消
                    </button>
                  )}
                  {t.state === "done" && (
                    <CheckCircle2 className="w-4 h-4 text-emerald-400" />
                  )}
                </div>
              </div>

              <div className="h-1.5 w-full overflow-hidden rounded-full bg-slate-800">
                <div
                  className={`h-full transition-all duration-200 ${
                    t.state === "done"
                      ? "bg-emerald-400"
                      : t.state === "failed"
                        ? "bg-rose-500"
                        : t.state === "cancelled"
                          ? "bg-slate-600"
                          : "bg-sky-400"
                  }`}
                  style={{ width: `${Math.max(0, Math.min(100, t.progress))}%` }}
                />
              </div>

              <div className="flex items-center justify-between text-xs text-slate-400">
                <span className="truncate">{t.message}</span>
                {t.totalBytes > 0 && (
                  <span className="font-mono text-[11px] text-slate-500 shrink-0 ml-2">
                    {formatBytes(t.downloadedBytes)} / {formatBytes(t.totalBytes)}
                  </span>
                )}
              </div>
            </div>
          ))
        )}
      </div>

      {/* 底部操作条 */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-slate-800/80 bg-[#13161d] px-4 py-2.5 shrink-0">
        <div className="flex items-center gap-2">
          <button
            onClick={() => api.clearFinishedDownloads()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-[#1c202a] px-3 py-1.5 text-xs text-slate-200 hover:border-slate-500 cursor-pointer"
          >
            <Eraser className="w-3.5 h-3.5" />
            清除已结束
          </button>
          <button
            onClick={() => api.clearAllDownloads()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-[#1c202a] px-3 py-1.5 text-xs text-slate-200 hover:border-rose-500/50 hover:text-rose-300 cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5" />
            清空队列
          </button>
          <button
            onClick={handleCleanTemp}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-[#1c202a] px-3 py-1.5 text-xs text-slate-200 hover:border-amber-500/50 hover:text-amber-300 cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5 text-amber-400" />
            清理临时文件
            {tempInfo && tempInfo.cleanableBytes > 0
              ? ` (${formatBytes(tempInfo.cleanableBytes)})`
              : ""}
          </button>
        </div>

        <span className="text-xs text-slate-400">
          队列共 {tasks.length} 个（进行中 {activeCount} / 上限 3）
        </span>
      </div>

      <NodePickerModal
        open={nodeModalOpen}
        forDedicated={isDedicatedActive}
        onClose={() => setNodeModalOpen(false)}
        onStatusChanged={onProxyStatusChanged}
      />

      <SubPickerModal
        open={subModalOpen}
        proxyStatus={proxyStatus}
        onClose={() => setSubModalOpen(false)}
        onGoSettings={onGoSettings}
        onStatusChanged={onProxyStatusChanged}
      />
    </div>
  );
};
