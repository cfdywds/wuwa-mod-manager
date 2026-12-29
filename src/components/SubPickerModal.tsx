import React, { useEffect, useState } from "react";
import { AlertTriangle, Play, Square, Waypoints, X } from "lucide-react";
import { api } from "../api/tauri";
import type { ProxyStatus, SubscriptionProfile } from "../types";

interface Props {
  open: boolean;
  proxyStatus: ProxyStatus | null;
  onClose: () => void;
  onGoSettings: () => void;
  onStatusChanged: (status: ProxyStatus, msg: string) => void;
}

export const SubPickerModal: React.FC<Props> = ({
  open,
  proxyStatus,
  onClose,
  onGoSettings,
  onStatusChanged,
}) => {
  const [subs, setSubs] = useState<SubscriptionProfile[]>([]);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");

  useEffect(() => {
    if (open) {
      setErr("");
      setMsg("");
      api.listSubscriptions().then(setSubs).catch((e) => setErr(String(e)));
    }
  }, [open]);

  if (!open) return null;

  const handleStart = async (s: SubscriptionProfile) => {
    setBusy(true);
    setErr("");
    setMsg(`正在使用「${s.name}」拉起独立代理实例（${s.nodes} 个节点，首次测速可能耗时 10~30 秒）…`);
    try {
      const st = await api.startSubscriptionProxy(s.file, s.name);
      onStatusChanged(st, `独立订阅出口已启用：${s.name}`);
      onClose();
    } catch (e) {
      setErr(String(e));
      setMsg("");
    } finally {
      setBusy(false);
    }
  };

  const handleStop = async () => {
    setBusy(true);
    setErr("");
    try {
      const st = await api.stopSubscriptionProxy();
      onStatusChanged(st, "已停用独立订阅下载实例");
    } catch (e) {
      setErr(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-xs p-4">
      <div className="w-full max-w-2xl rounded-xl border border-slate-700/70 bg-[#171a22] shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between border-b border-slate-800 px-5 py-3.5">
          <div className="flex items-center gap-2 text-slate-100 font-semibold">
            <Waypoints className="w-4 h-4 text-sky-400" />
            <span>独立订阅出口（端口 7892 · 与系统代理隔离）</span>
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-3.5">
          {proxyStatus && !proxyStatus.mihomoAvailable && (
            <div className="flex items-center justify-between gap-3 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3.5 py-2.5 text-xs text-amber-200">
              <div className="flex items-center gap-2">
                <AlertTriangle className="w-4 h-4 shrink-0 text-amber-400" />
                <span>
                  未检测到有效的 mihomo 内核路径，独立订阅暂不可启动（当前会自动降级至本机代理）。
                </span>
              </div>
              <button
                onClick={() => {
                  onClose();
                  onGoSettings();
                }}
                className="shrink-0 rounded bg-amber-500/20 px-2.5 py-1 text-amber-200 hover:bg-amber-500/30 cursor-pointer"
              >
                去设置路径
              </button>
            </div>
          )}

          {err && (
            <div className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3.5 py-2.5 text-xs text-rose-300">
              {err}
            </div>
          )}
          {msg && (
            <div className="rounded-lg border border-sky-500/40 bg-sky-500/10 px-3.5 py-2.5 text-xs text-sky-300">
              {msg}
            </div>
          )}

          <div className="max-h-72 overflow-y-auto space-y-2 pr-1">
            {subs.length === 0 ? (
              <div className="rounded-lg border border-dashed border-slate-800 py-10 text-center text-sm text-slate-500">
                在当前配置的订阅目录下未扫描到可用 YAML 订阅文件。可在「设置」页调整订阅目录路径。
              </div>
            ) : (
              subs.map((s) => {
                const isActive =
                  proxyStatus?.dlProxyState === "ready" && proxyStatus?.dlProxySub === s.file;
                return (
                  <div
                    key={s.file}
                    className={`flex items-center justify-between rounded-lg border px-4 py-3 ${
                      isActive
                        ? "border-emerald-500/50 bg-emerald-500/10"
                        : "border-slate-800 bg-[#1c202a]"
                    }`}
                  >
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="font-medium text-slate-100">{s.name}</span>
                        <span className="text-xs text-slate-400">{s.nodes} 节点</span>
                        <span className="text-xs text-slate-500">{s.updated}</span>
                      </div>
                      {s.note && <div className="text-xs text-emerald-300 mt-0.5">{s.note}</div>}
                    </div>
                    <button
                      disabled={busy || !proxyStatus?.mihomoAvailable}
                      onClick={() => handleStart(s)}
                      className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/50 bg-emerald-500/15 px-3 py-1.5 text-xs font-medium text-emerald-300 hover:bg-emerald-500/25 disabled:opacity-40 cursor-pointer"
                    >
                      <Play className="w-3.5 h-3.5" />
                      {isActive ? "重新拉起" : "启用订阅"}
                    </button>
                  </div>
                );
              })
            )}
          </div>

          <div className="flex items-center justify-between pt-1 border-t border-slate-800">
            <span className="text-xs text-slate-400">
              当前状态：{proxyStatus?.dlProxyState === "ready" ? `运行中 (${proxyStatus.dlProxyName})` : "未运行"}
            </span>
            <button
              disabled={busy || proxyStatus?.dlProxyState !== "ready"}
              onClick={handleStop}
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800 px-3 py-1.5 text-xs text-slate-200 hover:border-rose-500/50 hover:text-rose-300 disabled:opacity-40 cursor-pointer"
            >
              <Square className="w-3 h-3" />
              停用实例
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
