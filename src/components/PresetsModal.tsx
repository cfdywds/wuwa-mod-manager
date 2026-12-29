import React, { useState } from "react";
import { Bookmark, Check, Plus, Trash2, X } from "lucide-react";
import type { ModPreset } from "../types";

interface Props {
  open: boolean;
  presets: ModPreset[];
  currentEnabledCount: number;
  onClose: () => void;
  onSave: (name: string, description: string) => Promise<void>;
  onApply: (presetId: string) => Promise<void>;
  onDelete: (presetId: string) => Promise<void>;
}

export const PresetsModal: React.FC<Props> = ({
  open,
  presets,
  currentEnabledCount,
  onClose,
  onSave,
  onApply,
  onDelete,
}) => {
  const [name, setName] = useState("");
  const [desc, setDesc] = useState("");
  const [busy, setBusy] = useState(false);

  if (!open) return null;

  const handleSave = async () => {
    if (!name.trim() || busy) return;
    setBusy(true);
    try {
      await onSave(name.trim(), desc.trim());
      setName("");
      setDesc("");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-xs p-4">
      <div className="w-full max-w-2xl rounded-xl border border-slate-700/70 bg-[#171a22] shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between border-b border-slate-800 px-5 py-3.5">
          <div className="flex items-center gap-2 text-slate-100 font-semibold">
            <Bookmark className="w-4 h-4 text-sky-400" />
            <span>角色搭配预设方案（Presets）</span>
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 space-y-4">
          <div className="rounded-lg border border-slate-800 bg-[#12151c] p-3.5 space-y-2.5">
            <div className="text-xs text-slate-400">
              将当前已启用的 <span className="text-emerald-400 font-medium">{currentEnabledCount}</span>{" "}
              个 Mod 组合保存为一套预设，之后可一键切换全套外观：
            </div>
            <div className="flex gap-2">
              <input
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="预设名称（如：日常全年龄 / 泳装夏日套）"
                className="flex-1 rounded-lg border border-slate-700/80 bg-[#1a1e28] px-3 py-1.5 text-sm text-slate-100 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
              />
              <input
                value={desc}
                onChange={(e) => setDesc(e.target.value)}
                placeholder="备注（可选）"
                className="w-44 rounded-lg border border-slate-700/80 bg-[#1a1e28] px-3 py-1.5 text-sm text-slate-100 placeholder:text-slate-500 focus:border-sky-500 focus:outline-none"
              />
              <button
                disabled={!name.trim() || busy}
                onClick={handleSave}
                className="inline-flex items-center gap-1.5 rounded-lg bg-sky-600 px-3.5 py-1.5 text-sm font-medium text-white hover:bg-sky-500 disabled:opacity-40 cursor-pointer"
              >
                <Plus className="w-4 h-4" />
                保存当前
              </button>
            </div>
          </div>

          <div className="max-h-80 overflow-y-auto space-y-2 pr-1">
            {presets.length === 0 ? (
              <div className="rounded-lg border border-dashed border-slate-800 py-10 text-center text-sm text-slate-500">
                暂无保存的预设方案。搭配好各角色 Mod 后，在上方输入名称保存即可。
              </div>
            ) : (
              presets.map((p) => (
                <div
                  key={p.id}
                  className="flex items-center justify-between rounded-lg border border-slate-800 bg-[#1c202a] px-4 py-3 hover:border-slate-700"
                >
                  <div className="min-w-0 pr-3">
                    <div className="flex items-center gap-2">
                      <span className="font-medium text-slate-100 truncate">{p.name}</span>
                      <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[11px] text-emerald-300">
                        {p.enabledMods.length} 个 Mod
                      </span>
                      <span className="text-[11px] text-slate-500">{p.updatedAt}</span>
                    </div>
                    {p.description && (
                      <div className="mt-0.5 text-xs text-slate-400 truncate">{p.description}</div>
                    )}
                  </div>
                  <div className="flex items-center gap-2 shrink-0">
                    <button
                      disabled={busy}
                      onClick={async () => {
                        setBusy(true);
                        try {
                          await onApply(p.id);
                          onClose();
                        } finally {
                          setBusy(false);
                        }
                      }}
                      className="inline-flex items-center gap-1 rounded-lg border border-emerald-500/50 bg-emerald-500/15 px-3 py-1.5 text-xs font-medium text-emerald-300 hover:bg-emerald-500/25 cursor-pointer"
                    >
                      <Check className="w-3.5 h-3.5" />
                      一键应用
                    </button>
                    <button
                      disabled={busy}
                      onClick={async () => {
                        setBusy(true);
                        try {
                          await onDelete(p.id);
                        } finally {
                          setBusy(false);
                        }
                      }}
                      className="rounded-lg border border-rose-500/30 bg-rose-500/10 p-1.5 text-rose-400 hover:bg-rose-500/20 cursor-pointer"
                      title="删除预设"
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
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
