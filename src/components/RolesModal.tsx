import React, { useState } from "react";
import { Plus, RefreshCw, Sparkles, Trash2, Users, X } from "lucide-react";
import type { RoleOption } from "../types";

interface Props {
  open: boolean;
  roleOptions: RoleOption[];
  syncing: boolean;
  onClose: () => void;
  onSyncOnline: () => Promise<void>;
  onUpsertRole: (en: string, zh: string, aliases: string[]) => Promise<void>;
  onDeleteRole: (en: string) => Promise<void>;
}

export const RolesModal: React.FC<Props> = ({
  open,
  roleOptions,
  syncing,
  onClose,
  onSyncOnline,
  onUpsertRole,
  onDeleteRole,
}) => {
  const [en, setEn] = useState("");
  const [zh, setZh] = useState("");
  const [aliasesText, setAliasesText] = useState("");
  const [filterMode, setFilterMode] = useState<"discovered" | "missing_zh" | "all">("discovered");
  const [busy, setBusy] = useState(false);

  if (!open) return null;

  const discoveredOrCustom = roleOptions.filter((r) => r.source !== "builtin");
  const missingZh = roleOptions.filter((r) => !r.zh);

  const visibleList =
    filterMode === "discovered"
      ? discoveredOrCustom
      : filterMode === "missing_zh"
        ? missingZh
        : roleOptions;

  const handleSave = async () => {
    if (!en.trim() || busy) return;
    setBusy(true);
    try {
      const aliases = aliasesText
        .split(/[,，\s]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      await onUpsertRole(en.trim(), zh.trim(), aliases);
      setEn("");
      setZh("");
      setAliasesText("");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-xs p-4">
      <div className="w-full max-w-3xl max-h-[85vh] flex flex-col rounded-xl border border-slate-700/70 bg-[#171a22] shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between border-b border-slate-800 px-5 py-3.5 shrink-0">
          <div className="flex items-center gap-2 text-slate-100 font-semibold">
            <Users className="w-4 h-4 text-sky-400" />
            <span>角色词典与新角色自发现（共 {roleOptions.length} 个角色）</span>
          </div>
          <div className="flex items-center gap-2">
            <button
              disabled={syncing}
              onClick={onSyncOnline}
              className="inline-flex items-center gap-1.5 rounded-lg border border-sky-500/40 bg-sky-500/15 px-3 py-1.5 text-xs text-sky-300 hover:bg-sky-500/25 disabled:opacity-40 cursor-pointer"
            >
              <RefreshCw className={`w-3.5 h-3.5 ${syncing ? "animate-spin" : ""}`} />
              立即从 GameBanana 发现新角色
            </button>
            <button
              onClick={onClose}
              className="rounded-lg p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        <div className="p-5 flex-1 flex flex-col min-h-0 space-y-4">
          {/* 新增 / 补译名表单 */}
          <div className="rounded-lg border border-slate-800 bg-[#12151c] p-3.5 space-y-2.5 shrink-0">
            <div className="flex items-center gap-1.5 text-xs text-slate-400">
              <Sparkles className="w-3.5 h-3.5 text-amber-300" />
              <span>
                线上同步发现的新角色会自动持久化保存；你也可以在这里为新角色补填中文名与识别别名（用逗号分隔）：
              </span>
            </div>
            <div className="grid grid-cols-12 gap-2">
              <input
                value={en}
                onChange={(e) => setEn(e.target.value)}
                placeholder="英文分类名（如 Suoming）"
                className="col-span-3 rounded-lg border border-slate-700/80 bg-[#1a1e28] px-2.5 py-1.5 text-xs text-slate-100 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
              />
              <input
                value={zh}
                onChange={(e) => setZh(e.target.value)}
                placeholder="中文名（如 索明）"
                className="col-span-3 rounded-lg border border-slate-700/80 bg-[#1a1e28] px-2.5 py-1.5 text-xs text-slate-100 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
              />
              <input
                value={aliasesText}
                onChange={(e) => setAliasesText(e.target.value)}
                placeholder="识别别名（可选，逗号分隔）"
                className="col-span-4 rounded-lg border border-slate-700/80 bg-[#1a1e28] px-2.5 py-1.5 text-xs text-slate-100 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
              />
              <button
                disabled={!en.trim() || busy}
                onClick={handleSave}
                className="col-span-2 inline-flex items-center justify-center gap-1 rounded-lg bg-sky-600 px-3 py-1.5 text-xs font-medium text-white hover:bg-sky-500 disabled:opacity-40 cursor-pointer"
              >
                <Plus className="w-3.5 h-3.5" />
                保存
              </button>
            </div>
          </div>

          {/* 筛选切换 */}
          <div className="flex items-center gap-2 text-xs shrink-0">
            <button
              onClick={() => setFilterMode("discovered")}
              className={`rounded-lg px-3 py-1 cursor-pointer ${
                filterMode === "discovered"
                  ? "bg-sky-500/20 text-sky-200 border border-sky-500/40"
                  : "bg-[#12151c] text-slate-400 border border-slate-800"
              }`}
            >
              自发现 / 自定义 ({discoveredOrCustom.length})
            </button>
            <button
              onClick={() => setFilterMode("missing_zh")}
              className={`rounded-lg px-3 py-1 cursor-pointer ${
                filterMode === "missing_zh"
                  ? "bg-amber-500/20 text-amber-200 border border-amber-500/40"
                  : "bg-[#12151c] text-slate-400 border border-slate-800"
              }`}
            >
              待补中文译名 ({missingZh.length})
            </button>
            <button
              onClick={() => setFilterMode("all")}
              className={`rounded-lg px-3 py-1 cursor-pointer ${
                filterMode === "all"
                  ? "bg-sky-500/20 text-sky-200 border border-sky-500/40"
                  : "bg-[#12151c] text-slate-400 border border-slate-800"
              }`}
            >
              全部角色 ({roleOptions.length})
            </button>
          </div>

          {/* 列表 */}
          <div className="flex-1 overflow-y-auto space-y-1.5 pr-1">
            {visibleList.length === 0 ? (
              <div className="rounded-lg border border-dashed border-slate-800 py-10 text-center text-xs text-slate-500">
                当前筛选下暂无条目。点击右上角「立即从 GameBanana 发现新角色」可拉取最新角色分类。
              </div>
            ) : (
              visibleList.map((r) => (
                <div
                  key={r.en}
                  className="flex items-center justify-between rounded-lg border border-slate-800 bg-[#1c202a] px-3.5 py-2 text-xs"
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <span className="font-medium text-slate-100">{r.en}</span>
                    <span className={r.zh ? "text-emerald-300" : "text-amber-400"}>
                      {r.zh || "（未设中文名）"}
                    </span>
                    <span className="rounded bg-slate-800 px-1.5 py-0.5 text-[10px] text-slate-400">
                      {r.source === "builtin"
                        ? "内置"
                        : r.source === "gamebanana"
                          ? "线上自发现"
                          : r.source === "local_meta"
                            ? "本地自发现"
                            : "自定义"}
                    </span>
                    {r.aliases.length > 0 && (
                      <span className="text-[11px] text-slate-500 truncate">
                        别名：{r.aliases.join("、")}
                      </span>
                    )}
                  </div>
                  <div className="flex items-center gap-1.5 shrink-0">
                    <button
                      onClick={() => {
                        setEn(r.en);
                        setZh(r.zh);
                        setAliasesText(r.aliases.join(", "));
                      }}
                      className="rounded border border-slate-700 bg-slate-800 px-2 py-0.5 text-[11px] text-sky-300 hover:border-sky-500 cursor-pointer"
                    >
                      编辑译名/别名
                    </button>
                    {r.source !== "builtin" && (
                      <button
                        disabled={busy}
                        onClick={async () => {
                          setBusy(true);
                          try {
                            await onDeleteRole(r.en);
                          } finally {
                            setBusy(false);
                          }
                        }}
                        className="rounded border border-rose-500/30 bg-rose-500/10 p-1 text-rose-400 hover:bg-rose-500/20 cursor-pointer"
                        title="移除自定义/发现条目"
                      >
                        <Trash2 className="w-3 h-3" />
                      </button>
                    )}
                  </div>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
