import React, { useEffect, useState } from "react";
import { FolderSearch, Save, Settings2 } from "lucide-react";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type { AppSettings } from "../types";

interface Props {
  settings: AppSettings;
  onSave: (next: AppSettings) => Promise<void>;
}

export const SettingsView: React.FC<Props> = ({ settings, onSave }) => {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  const pickPath = async (
    field: keyof AppSettings,
    directory: boolean,
    title: string,
    extensions?: string[]
  ) => {
    const picked = await openDialog({
      directory,
      multiple: false,
      title,
      filters: extensions ? [{ name: "可执行文件", extensions }] : undefined,
    });
    if (typeof picked === "string" && picked) {
      setDraft((prev) => ({ ...prev, [field]: picked }));
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    try {
      await onSave(draft);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="h-full overflow-y-auto p-6">
      <form onSubmit={handleSubmit} className="max-w-3xl mx-auto space-y-6">
        <div className="flex items-center justify-between border-b border-slate-800 pb-4">
          <div className="flex items-center gap-2.5">
            <Settings2 className="w-5 h-5 text-sky-400" />
            <div>
              <h2 className="text-base font-semibold text-slate-100">路径与行为设置</h2>
              <p className="text-xs text-slate-400 mt-0.5">
                所有外部路径均可自由配置，持久化保存在系统应用配置目录 WuWaModMgr/settings.json
              </p>
            </div>
          </div>
          <button
            type="submit"
            disabled={saving}
            className="inline-flex items-center gap-1.5 rounded-lg bg-sky-600 px-4 py-2 text-xs font-semibold text-white hover:bg-sky-500 disabled:opacity-40 cursor-pointer"
          >
            <Save className="w-3.5 h-3.5" />
            {saving ? "保存中…" : "保存并生效"}
          </button>
        </div>

        <div className="rounded-xl border border-slate-800 bg-[#151820] p-5 space-y-4">
          <div className="text-xs font-semibold uppercase tracking-wider text-slate-400">
            核心目录与程序路径
          </div>

          <PathRow
            label="WWMI Mods 目录"
            hint="鸣潮 Mod 所在根目录，启用/禁用通过 DISABLED_ 前缀控制"
            value={draft.modsPath}
            onChange={(v) => setDraft({ ...draft, modsPath: v })}
            onPick={() => pickPath("modsPath", true, "选择 WWMI Mods 目录")}
          />

          <PathRow
            label="游戏启动器程序 / 启动脚本"
            hint="Windows 下配置 XXMI Launcher.exe（按需 UAC 提权）；macOS / Linux 可填写启动脚本或命令"
            value={draft.launcherExe}
            onChange={(v) => setDraft({ ...draft, launcherExe: v })}
            onPick={() => pickPath("launcherExe", false, "选择游戏启动器或脚本")}
          />

          <PathRow
            label="外部解压工具（7-Zip / Bandizip / unar）"
            hint=".zip 由内置引擎原生跨平台解压；.7z / .rar 自动调用系统 PATH 或此处配置的工具"
            value={draft.extractorExe}
            onChange={(v) => setDraft({ ...draft, extractorExe: v })}
            onPick={() => pickPath("extractorExe", false, "选择外部解压工具")}
          />
        </div>

        <div className="rounded-xl border border-slate-800 bg-[#151820] p-5 space-y-4">
          <div className="text-xs font-semibold uppercase tracking-wider text-slate-400">
            独立订阅代理配置（可选高级项）
          </div>

          <PathRow
            label="mihomo 内核路径"
            hint="仅「独立订阅出口」模式需要；未配置或文件不存在时自动优雅降级为本机代理"
            value={draft.mihomoExe}
            onChange={(v) => setDraft({ ...draft, mihomoExe: v })}
            onPick={() => pickPath("mihomoExe", false, "选择 mihomo 内核程序")}
          />

          <PathRow
            label="Clash / Mihomo 订阅 YAML 目录"
            hint="用于「订阅…」窗口扫描本地代理订阅配置文件"
            value={draft.subProfilesDir}
            onChange={(v) => setDraft({ ...draft, subProfilesDir: v })}
            onPick={() => pickPath("subProfilesDir", true, "选择订阅 YAML 目录")}
          />
        </div>

        <div className="rounded-xl border border-slate-800 bg-[#151820] p-5 space-y-3">
          <div className="text-xs font-semibold uppercase tracking-wider text-slate-400">
            默认管理习惯
          </div>

          <label className="flex items-center justify-between py-1 cursor-pointer">
            <div>
              <div className="text-sm text-slate-200">同角色只生效一个 Mod</div>
              <div className="text-xs text-slate-500">
                启用某个角色 Mod 时，自动禁用同角色其它 Mod（机兵/武器形态独立分组，不会误杀）
              </div>
            </div>
            <input
              type="checkbox"
              checked={draft.singlePerRole}
              onChange={(e) => setDraft({ ...draft, singlePerRole: e.target.checked })}
              className="h-4 w-4 accent-sky-500 cursor-pointer"
            />
          </label>

          <label className="flex items-center justify-between py-1 border-t border-slate-800 pt-3 cursor-pointer">
            <div>
              <div className="text-sm text-slate-200">下载/导入完成后自动设为生效</div>
              <div className="text-xs text-slate-500">
                新安装完成的 Mod 立即生效，无需再去「已安装」页手动勾选
              </div>
            </div>
            <input
              type="checkbox"
              checked={draft.autoActivateOnInstall}
              onChange={(e) =>
                setDraft({ ...draft, autoActivateOnInstall: e.target.checked })
              }
              className="h-4 w-4 accent-emerald-500 cursor-pointer"
            />
          </label>
        </div>
      </form>
    </div>
  );
};

interface PathRowProps {
  label: string;
  hint: string;
  value: string;
  onChange: (val: string) => void;
  onPick: () => void;
}

const PathRow: React.FC<PathRowProps> = ({ label, hint, value, onChange, onPick }) => (
  <div className="space-y-1">
    <div className="text-xs font-medium text-slate-200">{label}</div>
    <div className="flex gap-2">
      <input
        value={value}
        onChange={(e) => onChange(e.target.value)}
        className="flex-1 rounded-lg border border-slate-700/80 bg-[#101218] px-3 py-1.5 text-xs text-slate-100 font-mono focus:border-sky-500 focus:outline-none"
      />
      <button
        type="button"
        onClick={onPick}
        className="inline-flex items-center gap-1 rounded-lg border border-slate-700 bg-[#1d212c] px-3 py-1.5 text-xs text-slate-200 hover:border-sky-500/50 cursor-pointer shrink-0"
      >
        <FolderSearch className="w-3.5 h-3.5 text-sky-400" />
        浏览
      </button>
    </div>
    <div className="text-[11px] text-slate-500">{hint}</div>
  </div>
);
