import React, { useEffect, useState } from "react";
import { Radio, RefreshCw, X } from "lucide-react";
import { api } from "../api/tauri";
import type { ExitNodeInfo, ProxyStatus } from "../types";

interface Props {
  open: boolean;
  forDedicated: boolean;
  onClose: () => void;
  onStatusChanged: (status: ProxyStatus, msg: string) => void;
}

export const NodePickerModal: React.FC<Props> = ({
  open,
  forDedicated,
  onClose,
  onStatusChanged,
}) => {
  const [info, setInfo] = useState<ExitNodeInfo | null>(null);
  const [selectedGroup, setSelectedGroup] = useState<string>("");
  const [loading, setLoading] = useState(false);
  const [err, setErr] = useState("");
  const [switching, setSwitching] = useState(false);

  const load = async (groupOverride?: string) => {
    setLoading(true);
    setErr("");
    try {
      const res = await api.getExitNodes(forDedicated, groupOverride || undefined);
      setInfo(res);
      setSelectedGroup(res.group);
    } catch (e) {
      setErr(String(e));
      setInfo(null);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) load();
  }, [open, forDedicated]);

  if (!open) return null;

  const handleSwitch = async (nodeName: string) => {
    if (switching) return;
    setSwitching(true);
    try {
      const status = await api.setExitNode(
        forDedicated,
        nodeName,
        selectedGroup || undefined
      );
      onStatusChanged(status, `代理节点已切换为：${nodeName}`);
      await load(selectedGroup);
    } catch (e) {
      setErr(String(e));
    } finally {
      setSwitching(false);
    }
  };

  const autoOptName = info?.nodes.find(
    (n) => n.name === "DL-AUTO" || n.name.includes("自动选择")
  )?.name;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-xs p-4">
      <div className="w-full max-w-2xl rounded-xl border border-slate-700/70 bg-[#171a22] shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between border-b border-slate-800 px-5 py-3.5">
          <div className="flex items-center gap-2 text-slate-100 font-semibold">
            <Radio className="w-4 h-4 text-emerald-400" />
            <span>
              {forDedicated
                ? "下载节点 · 独立订阅出口 (7892)"
                : `本机代理节点切换${info ? ` (${info.api} · ${info.group})` : ""}`}
            </span>
          </div>
          <div className="flex items-center gap-1.5">
            {info && info.availableGroups.length > 1 && (
              <select
                value={selectedGroup}
                onChange={(e) => load(e.target.value)}
                className="rounded-lg border border-slate-700 bg-[#101218] px-2 py-1 text-xs text-slate-200 focus:outline-none"
              >
                {info.availableGroups.map((g) => (
                  <option key={g} value={g}>
                    策略组：{g}
                  </option>
                ))}
              </select>
            )}
            <button
              onClick={() => load(selectedGroup)}
              className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
              title="刷新"
            >
              <RefreshCw className={`w-4 h-4 ${loading ? "animate-spin" : ""}`} />
            </button>
            <button
              onClick={onClose}
              className="rounded-lg p-1.5 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        <div className="p-5 space-y-3">
          <div className="rounded-lg border border-slate-800 bg-[#12151c] px-3.5 py-2.5 text-xs text-slate-400 leading-relaxed">
            {forDedicated
              ? "此处仅切换独立下载实例（7892）的出口节点，与本机日常代理完全隔离。双击任意节点立即生效。"
              : "直接对接您本机正在运行的代理客户端（Clash / Mihomo 控制端口）。切换节点会同步生效于本机代理。"}
          </div>

          {err && (
            <div className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3.5 py-2.5 text-xs text-rose-300">
              {err}
            </div>
          )}

          {loading && !info ? (
            <div className="py-12 text-center text-sm text-slate-400">正在读取节点列表…</div>
          ) : info ? (
            <>
              <div className="max-h-80 overflow-y-auto divide-y divide-slate-800/80 rounded-lg border border-slate-800 bg-[#12151c]">
                {info.nodes.map((n) => (
                  <div
                    key={n.name}
                    onDoubleClick={() => handleSwitch(n.name)}
                    className={`flex items-center justify-between px-3.5 py-2.5 text-sm hover:bg-slate-800/60 cursor-pointer ${
                      n.active ? "bg-emerald-500/10" : ""
                    }`}
                  >
                    <div className="min-w-0 flex items-center gap-2.5">
                      <span
                        className={`h-2 w-2 rounded-full shrink-0 ${
                          n.active ? "bg-emerald-400" : "bg-slate-600"
                        }`}
                      />
                      <span
                        className={`truncate ${
                          n.active ? "text-emerald-300 font-medium" : "text-slate-200"
                        }`}
                      >
                        {n.name}
                      </span>
                    </div>
                    <div className="flex items-center gap-3 shrink-0 ml-3">
                      {n.tag && (
                        <span
                          className={`text-[11px] px-1.5 py-0.5 rounded ${
                            n.tag.includes("限流")
                              ? "bg-amber-500/15 text-amber-300"
                              : n.tag.includes("大流量")
                                ? "bg-emerald-500/15 text-emerald-300"
                                : "bg-sky-500/15 text-sky-300"
                          }`}
                        >
                          {n.tag}
                        </span>
                      )}
                      <span className="w-16 text-right text-xs text-slate-400">
                        {n.delay != null && n.delay > 0 ? `${n.delay} ms` : "—"}
                      </span>
                      <button
                        disabled={switching || n.active}
                        onClick={() => handleSwitch(n.name)}
                        className="rounded border border-slate-700 bg-slate-800 px-2.5 py-1 text-xs text-slate-200 hover:border-emerald-500/50 hover:text-emerald-300 disabled:opacity-40 cursor-pointer"
                      >
                        {n.active ? "当前" : "切换"}
                      </button>
                    </div>
                  </div>
                ))}
              </div>

              <div className="flex items-center justify-between pt-1">
                <span className="text-xs text-slate-400">
                  当前真实出口：<span className="text-emerald-400">{info.realNode || info.now}</span>
                </span>
                {autoOptName && (
                  <button
                    disabled={switching}
                    onClick={() => handleSwitch(autoOptName)}
                    className="rounded-lg border border-slate-700 bg-slate-800 px-3 py-1.5 text-xs text-slate-200 hover:border-sky-500/50 hover:text-sky-300 cursor-pointer"
                  >
                    切回自动选优 ({autoOptName})
                  </button>
                )}
              </div>
            </>
          ) : null}
        </div>
      </div>
    </div>
  );
};
