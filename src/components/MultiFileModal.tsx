import React from "react";
import { Download, FileArchive, X } from "lucide-react";
import type { MarketMod, ModDownloadFile } from "../types";
import { formatBytes } from "../utils/format";

interface Props {
  open: boolean;
  mod: MarketMod | null;
  files: ModDownloadFile[];
  loading: boolean;
  onClose: () => void;
  onSelectFile: (mod: MarketMod, file: ModDownloadFile) => void;
}

export const MultiFileModal: React.FC<Props> = ({
  open,
  mod,
  files,
  loading,
  onClose,
  onSelectFile,
}) => {
  if (!open || !mod) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/65 backdrop-blur-xs p-4">
      <div className="w-full max-w-2xl rounded-xl border border-slate-700/70 bg-[#171a22] shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between border-b border-slate-800 px-5 py-3.5">
          <div className="min-w-0 pr-3">
            <div className="flex items-center gap-2 text-slate-100 font-semibold">
              <FileArchive className="w-4 h-4 text-sky-400 shrink-0" />
              <span className="truncate">选择要下载的版本压缩包</span>
            </div>
            <div className="text-xs text-slate-400 truncate mt-0.5">
              {mod.name} {mod.nameZh ? `【${mod.nameZh}】` : ""}
            </div>
          </div>
          <button
            onClick={onClose}
            className="rounded-lg p-1 text-slate-400 hover:bg-slate-800 hover:text-slate-100"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5">
          {loading ? (
            <div className="py-12 text-center text-sm text-slate-400">
              正在获取该 Mod 的全部可下载文件…
            </div>
          ) : files.length === 0 ? (
            <div className="py-12 text-center text-sm text-slate-400">
              未找到可下载的压缩包文件。
            </div>
          ) : (
            <div className="max-h-96 overflow-y-auto space-y-2.5 pr-1">
              {files.map((f) => (
                <div
                  key={f.id}
                  className="flex items-center justify-between gap-3 rounded-lg border border-slate-800 bg-[#1c202a] px-4 py-3 hover:border-sky-500/40"
                >
                  <div className="min-w-0">
                    <div className="text-sm font-medium text-slate-100 break-all">
                      {f.fileName}
                    </div>
                    <div className="mt-1 flex flex-wrap items-center gap-3 text-xs text-slate-400">
                      <span className="text-sky-300 font-medium">{formatBytes(f.fileSize)}</span>
                      <span>上传：{f.dateAddedStr}</span>
                      <span>下载：{f.downloadCount} 次</span>
                    </div>
                    {f.description && (
                      <div className="mt-1 text-xs text-amber-300/90">{f.description}</div>
                    )}
                  </div>
                  <button
                    onClick={() => {
                      onSelectFile(mod, f);
                      onClose();
                    }}
                    className="shrink-0 inline-flex items-center gap-1.5 rounded-lg border border-sky-500/50 bg-sky-500/15 px-3.5 py-2 text-xs font-medium text-sky-300 hover:bg-sky-500/25 cursor-pointer"
                  >
                    <Download className="w-3.5 h-3.5" />
                    下载此包
                  </button>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
