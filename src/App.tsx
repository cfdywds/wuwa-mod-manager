import React, { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  Download,
  HardDrive,
  Settings,
  Sparkles,
  Store,
  Wifi,
  WifiOff,
} from "lucide-react";
import { api } from "./api/tauri";
import { HotkeysModal } from "./components/HotkeysModal";
import { InstalledView } from "./components/InstalledView";
import { MarketView } from "./components/MarketView";
import { PresetsModal } from "./components/PresetsModal";
import { QueueView } from "./components/QueueView";
import { RolesModal } from "./components/RolesModal";
import { SettingsView } from "./components/SettingsView";
import type {
  ActiveTab,
  AppSettings,
  DownloadTaskSnapshot,
  GameLaunchStatus,
  InstalledMod,
  InstalledSnapshot,
  MarketMod,
  ModDownloadFile,
  ModInstalledEvent,
  ProxyStatus,
  RoleOption,
} from "./types";

const DEFAULT_SETTINGS: AppSettings = {
  proxyMode: "auto",
  proxyManual: "",
  dlProxySub: "",
  autoActivateOnInstall: true,
  singlePerRole: true,
  modsPath: "",
  launcherExe: "",
  extractorExe: "",
  mihomoExe: "",
  subProfilesDir: "",
  presets: [],
  customRoles: [],
};

export default function App() {
  const [tab, setTab] = useState<ActiveTab>("installed");
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [roleOptions, setRoleOptions] = useState<RoleOption[]>([]);
  const [rolesSyncing, setRolesSyncing] = useState(false);
  const [snapshot, setSnapshot] = useState<InstalledSnapshot | null>(null);
  const [installedLoading, setInstalledLoading] = useState(true);
  const [selectedRoleKey, setSelectedRoleKey] = useState("");
  const [selectedModRaw, setSelectedModRaw] = useState("");

  // Mod 市场状态
  const [marketItems, setMarketItems] = useState<MarketMod[]>([]);
  const [marketLoading, setMarketLoading] = useState(false);
  const [pageCursor, setPageCursor] = useState(0);
  const [marketRoleFilter, setMarketRoleFilter] = useState("ALL");

  // 下载队列 & 代理状态
  const [tasks, setTasks] = useState<DownloadTaskSnapshot[]>([]);
  const [proxyStatus, setProxyStatus] = useState<ProxyStatus | null>(null);

  // 全局状态栏、拖放与功能弹窗
  const [statusMsg, setStatusMsg] = useState("正在初始化…");
  const [isDragging, setIsDragging] = useState(false);
  const [presetsOpen, setPresetsOpen] = useState(false);
  const [hotkeysOpen, setHotkeysOpen] = useState(false);
  const [rolesOpen, setRolesOpen] = useState(false);

  const refreshInstalled = useCallback(async () => {
    setInstalledLoading(true);
    try {
      const snap = await api.scanInstalled();
      setSnapshot(snap);
      return snap;
    } catch (e) {
      setStatusMsg(`扫描 Mods 失败：${String(e)}`);
      return null;
    } finally {
      setInstalledLoading(false);
    }
  }, []);

  const syncOnlineRolesNow = useCallback(async () => {
    setRolesSyncing(true);
    try {
      const syncRes = await api.syncOnlineRoles();
      if (syncRes.options.length > 0) {
        setRoleOptions(syncRes.options);
      }
      if (syncRes.settings) {
        setSettings(syncRes.settings);
      }
      if (syncRes.newlyDiscovered.length > 0) {
        setStatusMsg(
          `✨ 自发现 ${syncRes.newlyDiscovered.length} 个新角色分类（${syncRes.newlyDiscovered.join("、")}），已自动持久化！`
        );
        await refreshInstalled();
      } else if (syncRes.onlineCount > 0) {
        setStatusMsg(
          `角色词典已同步：GameBanana 线上 ${syncRes.onlineCount} 个 / 本地合计 ${syncRes.totalCount} 个`
        );
      }
      return syncRes;
    } catch {
      return null;
    } finally {
      setRolesSyncing(false);
    }
  }, [refreshInstalled]);

  const loadMarketSubfeed = useCallback(
    async (append: boolean) => {
      setMarketLoading(true);
      const startPage = append ? pageCursor + 1 : 1;
      const count = append ? 5 : 3;
      setStatusMsg(
        append
          ? `正在加载第 ${startPage}~${startPage + count - 1} 页…`
          : "正在加载 Mod 市场…"
      );
      try {
        const fetched = await api.fetchMarketSubfeed(startPage, count);
        setMarketItems((prev) => {
          if (!append) return fetched;
          const seen = new Set(prev.map((x) => x.id));
          return [...prev, ...fetched.filter((x) => !seen.has(x.id))];
        });
        setPageCursor(startPage + count - 1);
        setStatusMsg(
          `Mod 市场已加载 ${append ? "新增 " + fetched.length : fetched.length} 条`
        );
      } catch (e) {
        setStatusMsg(`市场加载失败：${String(e)}`);
      } finally {
        setMarketLoading(false);
      }
    },
    [pageCursor]
  );

  const loadMarketByRole = useCallback(
    async (roleEn: string) => {
      setMarketRoleFilter(roleEn);
      if (roleEn === "ALL") {
        await loadMarketSubfeed(false);
        return;
      }
      setMarketLoading(true);
      setMarketItems([]);
      setStatusMsg(`正在按 GameBanana 精确分类获取「${roleEn}」的全部 Mod…`);
      try {
        const list = await api.fetchMarketByRole(roleEn);
        setMarketItems(list);
        setPageCursor(0);
        setStatusMsg(
          list.length > 0
            ? `「${roleEn}」共加载 ${list.length} 个 Mod`
            : `「${roleEn}」在 GameBanana 该分类下目前暂无已发布 Mod`
        );
      } catch (e) {
        setStatusMsg(`按角色获取失败：${String(e)}`);
      } finally {
        setMarketLoading(false);
      }
    },
    [loadMarketSubfeed]
  );

  // 无阻塞异步启动流程
  useEffect(() => {
    let alive = true;
    (async () => {
      const [s, roles, dlList] = await Promise.all([
        api.getSettings(),
        api.getRoleOptions(),
        api.listDownloads(),
      ]);
      if (!alive) return;
      setSettings(s);
      setRoleOptions(roles);
      setTasks(dlList);

      const snap = await refreshInstalled();
      if (!alive) return;
      if (snap) {
        setStatusMsg(`已加载 ${snap.mods.length} 个本地 Mod，正在后台探测代理与发现新角色…`);
      }

      const pStatus = await api.resolveProxy().catch(() => null);
      if (!alive) return;
      if (pStatus) setProxyStatus(pStatus);

      await syncOnlineRolesNow();
      if (!alive) return;

      await loadMarketSubfeed(false);
    })();
    return () => {
      alive = false;
    };
  }, []);

  // 全局快捷键：Ctrl+1/2/3/4 切标签，Ctrl+K 开快捷键速查，F5 刷新，Esc 关闭弹窗
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setHotkeysOpen(false);
        setPresetsOpen(false);
        setRolesOpen(false);
        return;
      }
      if (e.ctrlKey && !e.altKey && !e.shiftKey) {
        if (e.key === "1") {
          e.preventDefault();
          setTab("installed");
        } else if (e.key === "2") {
          e.preventDefault();
          setTab("market");
        } else if (e.key === "3") {
          e.preventDefault();
          setTab("queue");
        } else if (e.key === "4") {
          e.preventDefault();
          setTab("settings");
        } else if (e.key.toLowerCase() === "k") {
          e.preventDefault();
          setHotkeysOpen((v) => !v);
        }
      } else if (e.key === "F5") {
        e.preventDefault();
        if (tab === "installed") refreshInstalled();
        else if (tab === "market") {
          if (marketRoleFilter === "ALL") loadMarketSubfeed(false);
          else loadMarketByRole(marketRoleFilter);
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [tab, marketRoleFilter, refreshInstalled, loadMarketSubfeed, loadMarketByRole]);

  // 订阅后端事件与文件拖放
  useEffect(() => {
    const unlisteners: Array<() => void> = [];

    listen<DownloadTaskSnapshot[]>("download-queue-updated", (e) => {
      setTasks(e.payload);
    }).then((u) => unlisteners.push(u));

    listen<ModInstalledEvent>("mod-installed", async (e) => {
      setStatusMsg(e.payload.message);
      const snap = await refreshInstalled();
      if (snap) {
        const hit = snap.mods.find((m) => m.rawName === e.payload.installedFolder);
        if (hit) {
          setSelectedRoleKey(hit.groupKey);
          setSelectedModRaw(hit.rawName);
        }
      }
      setMarketItems((prev) =>
        prev.map((m) =>
          m.name === e.payload.modName
            ? { ...m, installedFolder: e.payload.installedFolder }
            : m
        )
      );
    }).then((u) => unlisteners.push(u));

    listen<GameLaunchStatus>("game-launch-status", (e) => {
      setStatusMsg(e.payload.message);
    }).then((u) => unlisteners.push(u));

    getCurrentWebview()
      .onDragDropEvent(async (event) => {
        if (event.payload.type === "enter" || event.payload.type === "over") {
          setIsDragging(true);
        } else if (event.payload.type === "leave") {
          setIsDragging(false);
        } else if (event.payload.type === "drop") {
          setIsDragging(false);
          const archives = event.payload.paths.filter((p) =>
            /\.(zip|7z|rar)$/i.test(p)
          );
          if (archives.length === 0) {
            setStatusMsg("拖入的文件中没有 .zip / .7z / .rar 压缩包");
            return;
          }
          setTab("installed");
          setStatusMsg(`正在导入 ${archives.length} 个本地 Mod 压缩包…`);
          try {
            const res = await api.importLocalArchives(archives);
            setSnapshot(res.snapshot);
            setStatusMsg(res.message);
          } catch (err) {
            setStatusMsg(`本地导入失败：${String(err)}`);
          }
        }
      })
      .then((u) => unlisteners.push(u));

    return () => {
      unlisteners.forEach((u) => u());
    };
  }, [refreshInstalled]);

  const handlePatchSettings = async (patch: Partial<AppSettings>) => {
    const merged = { ...settings, ...patch };
    const saved = await api.updateSettings(merged);
    setSettings(saved);
  };

  const handleSaveFullSettings = async (next: AppSettings) => {
    const modsPathChanged = next.modsPath !== settings.modsPath;
    const saved = await api.updateSettings(next);
    setSettings(saved);
    setStatusMsg("设置已保存并生效");
    if (modsPathChanged) await refreshInstalled();
    const st = await api.getProxyStatus().catch(() => null);
    if (st) setProxyStatus(st);
  };

  const handleActivateMod = async (m: InstalledMod) => {
    try {
      const res = await api.activateMod(m.rawName);
      setSnapshot(res.snapshot);
      setSelectedModRaw(res.newRawName);
      setStatusMsg(res.message);
    } catch (e) {
      setStatusMsg(String(e));
    }
  };

  const handleDisableMod = async (m: InstalledMod) => {
    try {
      const res = await api.disableMod(m.rawName);
      setSnapshot(res.snapshot);
      setSelectedModRaw(res.newRawName);
      setStatusMsg(res.message);
    } catch (e) {
      setStatusMsg(String(e));
    }
  };

  const handleUninstallMod = async (rawName: string) => {
    try {
      const res = await api.uninstallMod(rawName);
      setSnapshot(res.snapshot);
      setSelectedModRaw("");
      setStatusMsg(res.message);
      setMarketItems((prev) =>
        prev.map((x) =>
          x.installedFolder === rawName ? { ...x, installedFolder: null } : x
        )
      );
    } catch (e) {
      setStatusMsg(String(e));
    }
  };

  const handleUpdateModMeta = async (params: {
    rawName: string;
    roleEn: string;
    roleZh: string;
    style?: string;
    sourceType?: string;
    sourceLabel?: string;
    sourceUrl?: string;
  }) => {
    try {
      const res = await api.updateModMeta(params);
      setSnapshot(res.snapshot);
      const updated = res.snapshot.mods.find((x) => x.rawName === params.rawName);
      if (updated) {
        setSelectedRoleKey(updated.groupKey);
        setSelectedModRaw(updated.rawName);
      }
      setStatusMsg(res.message);
    } catch (e) {
      setStatusMsg(String(e));
    }
  };

  const handleUpdateHotkey = async (
    rawName: string,
    section: string,
    iniPaths: string[],
    newRawKey: string
  ) => {
    try {
      const res = await api.updateModHotkey({
        rawName,
        section,
        iniPaths,
        newRawKey,
      });
      setSnapshot(res.snapshot);
      setStatusMsg(res.message);
    } catch (e) {
      setStatusMsg(`改键失败：${String(e)}`);
    }
  };

  const handleResolveConflicts = async () => {
    try {
      const res = await api.resolveConflicts();
      setSnapshot(res.snapshot);
      setStatusMsg(res.message);
    } catch (e) {
      setStatusMsg(String(e));
    }
  };

  const handleImportFiles = async (paths: string[]) => {
    setStatusMsg(`正在导入 ${paths.length} 个本地压缩包…`);
    try {
      const res = await api.importLocalArchives(paths);
      setSnapshot(res.snapshot);
      setStatusMsg(res.message);
    } catch (e) {
      setStatusMsg(`导入失败：${String(e)}`);
    }
  };

  const handleEnqueueDownload = async (
    mod: MarketMod,
    chosenFile?: ModDownloadFile
  ) => {
    try {
      await api.enqueueDownload({
        modId: mod.id,
        modName: mod.name,
        roleZh: mod.categoryZh,
        roleEn: mod.category,
        style: mod.style,
        author: mod.author,
        likes: mod.likes,
        fileId: chosenFile?.id,
        fileName: chosenFile?.fileName,
        downloadUrl: chosenFile?.downloadUrl,
        fileSize: chosenFile?.fileSize,
      });
      setStatusMsg(
        `已加入下载队列：「${mod.name}」${chosenFile ? ` (${chosenFile.fileName})` : ""}`
      );
    } catch (e) {
      setStatusMsg(String(e));
    }
  };

  const handleLaunchGame = async () => {
    try {
      const msg = await api.launchGame();
      setStatusMsg(msg);
    } catch (e) {
      setStatusMsg(String(e));
    }
  };

  const activeDownloads = tasks.filter(
    (t) => t.state === "downloading" || t.state === "queued"
  );
  const avgProgress =
    activeDownloads.length > 0
      ? activeDownloads.reduce((acc, t) => acc + t.progress, 0) / activeDownloads.length
      : 0;

  return (
    <div className="flex flex-col h-screen bg-[#111319] text-[#e6e9ef] select-none">
      {/* 顶部导航栏 */}
      <header className="flex items-center justify-between border-b border-slate-800/90 bg-[#0d0f14] px-4 py-2 shrink-0">
        <div className="flex items-center gap-5">
          <div className="flex items-center gap-2">
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-gradient-to-br from-sky-500/25 to-amber-500/25 border border-sky-500/40">
              <Sparkles className="w-4 h-4 text-sky-300" />
            </div>
            <div>
              <div className="text-sm font-bold tracking-wide text-slate-100 leading-tight">
                鸣潮 Mod 管理器
              </div>
              <div className="text-[10px] text-slate-500">WWMI · v2.1</div>
            </div>
          </div>

          <nav className="flex items-center gap-1">
            <NavTab
              active={tab === "installed"}
              onClick={() => setTab("installed")}
              icon={<HardDrive className="w-3.5 h-3.5" />}
              label="已安装"
              badge={snapshot ? String(snapshot.mods.length) : undefined}
            />
            <NavTab
              active={tab === "market"}
              onClick={() => setTab("market")}
              icon={<Store className="w-3.5 h-3.5" />}
              label="Mod 市场"
            />
            <NavTab
              active={tab === "queue"}
              onClick={() => setTab("queue")}
              icon={<Download className="w-3.5 h-3.5" />}
              label="下载队列"
              badge={activeDownloads.length > 0 ? String(activeDownloads.length) : undefined}
              badgeHighlight={activeDownloads.length > 0}
            />
            <NavTab
              active={tab === "settings"}
              onClick={() => setTab("settings")}
              icon={<Settings className="w-3.5 h-3.5" />}
              label="设置"
            />
          </nav>
        </div>

        <button
          onClick={() => setTab("queue")}
          className="inline-flex items-center gap-1.5 rounded-full border border-slate-800 bg-[#151820] px-3 py-1 text-[11px] hover:border-slate-700 cursor-pointer max-w-xs"
          title="点击管理网络代理与节点（市场浏览与下载共用）"
        >
          {proxyStatus?.resolved ? (
            <Wifi
              className={`w-3.5 h-3.5 shrink-0 ${
                proxyStatus.isFallback ? "text-amber-400" : "text-emerald-400"
              }`}
            />
          ) : (
            <WifiOff className="w-3.5 h-3.5 shrink-0 text-slate-500" />
          )}
          <span className="truncate text-slate-300">
            {proxyStatus ? proxyStatus.label : "正在探测网络…"}
          </span>
        </button>
      </header>

      {/* 主视图区 */}
      <main className="flex-1 min-h-0 overflow-hidden">
        {tab === "installed" && (
          <InstalledView
            snapshot={snapshot}
            loading={installedLoading}
            singlePerRole={settings.singlePerRole}
            modsPath={settings.modsPath}
            roleOptions={roleOptions}
            isDragging={isDragging}
            presetCount={settings.presets.length}
            selectedRoleKey={selectedRoleKey}
            selectedModRaw={selectedModRaw}
            onSelectRole={setSelectedRoleKey}
            onSelectMod={setSelectedModRaw}
            onToggleSinglePerRole={async (val) => {
              await handlePatchSettings({ singlePerRole: val });
              setStatusMsg(
                val
                  ? "已开启「同角色只生效一个」"
                  : "已关闭单选：同角色允许同时启用多个 Mod"
              );
            }}
            onRefresh={() => {
              refreshInstalled();
            }}
            onActivate={handleActivateMod}
            onDisable={handleDisableMod}
            onUninstall={(m) => handleUninstallMod(m.rawName)}
            onUpdateModMeta={handleUpdateModMeta}
            onUpdateHotkey={handleUpdateHotkey}
            onResolveConflicts={handleResolveConflicts}
            onImportFiles={handleImportFiles}
            onOpenPresets={() => setPresetsOpen(true)}
            onOpenHotkeys={() => setHotkeysOpen(true)}
            onOpenRoles={() => setRolesOpen(true)}
            onLaunchGame={handleLaunchGame}
          />
        )}

        {tab === "market" && (
          <MarketView
            items={marketItems}
            loading={marketLoading}
            pageCursor={pageCursor}
            roleOptions={roleOptions}
            selectedRoleFilter={marketRoleFilter}
            proxyStatus={proxyStatus}
            onChangeRoleFilter={loadMarketByRole}
            onLoadMore={() => loadMarketSubfeed(true)}
            onReload={() =>
              marketRoleFilter === "ALL"
                ? loadMarketSubfeed(false)
                : loadMarketByRole(marketRoleFilter)
            }
            onGoProxySettings={() => setTab("queue")}
            onRetryProxyAndReload={async () => {
              const st = await api.resolveProxy();
              setProxyStatus(st);
              if (marketRoleFilter === "ALL") await loadMarketSubfeed(false);
              else await loadMarketByRole(marketRoleFilter);
            }}
            onEnqueueDownload={handleEnqueueDownload}
            onUninstallByFolder={handleUninstallMod}
            onStatusMessage={setStatusMsg}
          />
        )}

        {tab === "queue" && (
          <QueueView
            tasks={tasks}
            settings={settings}
            proxyStatus={proxyStatus}
            onUpdateSettings={handlePatchSettings}
            onResolveProxy={async () => {
              const st = await api.resolveProxy();
              setProxyStatus(st);
              setStatusMsg(`网络通道已更新：${st.label}`);
              if (marketItems.length === 0) {
                await syncOnlineRolesNow();
                await loadMarketSubfeed(false);
              }
            }}
            onProxyStatusChanged={(st, msg) => {
              setProxyStatus(st);
              setStatusMsg(msg);
            }}
            onGoSettings={() => setTab("settings")}
            onStatusMessage={setStatusMsg}
          />
        )}

        {tab === "settings" && (
          <SettingsView settings={settings} onSave={handleSaveFullSettings} />
        )}
      </main>

      {/* 底部全局进度 + 状态栏 */}
      <footer className="border-t border-slate-800/90 bg-[#0d0f14] shrink-0">
        {activeDownloads.length > 0 && (
          <div className="h-0.5 w-full bg-slate-800">
            <div
              className="h-full bg-sky-400 transition-all duration-200"
              style={{ width: `${avgProgress}%` }}
            />
          </div>
        )}
        <div className="flex items-center justify-between px-4 py-1.5 text-[11px] text-slate-400">
          <span className="truncate">{statusMsg}</span>
          {activeDownloads.length > 0 && (
            <span className="text-sky-300 shrink-0 ml-3">
              活跃下载 {activeDownloads.length} 个 ({avgProgress.toFixed(0)}%)
            </span>
          )}
        </div>
      </footer>

      <PresetsModal
        open={presetsOpen}
        presets={settings.presets}
        currentEnabledCount={snapshot?.enabledCount ?? 0}
        onClose={() => setPresetsOpen(false)}
        onSave={async (name, desc) => {
          const updated = await api.savePreset(name, desc);
          setSettings(updated);
          setStatusMsg(`已保存预设方案「${name}」`);
        }}
        onApply={async (presetId) => {
          const res = await api.applyPreset(presetId);
          setSnapshot(res.snapshot);
          setStatusMsg(res.message);
        }}
        onDelete={async (presetId) => {
          const updated = await api.deletePreset(presetId);
          setSettings(updated);
          setStatusMsg("已删除该预设方案");
        }}
      />

      <HotkeysModal
        open={hotkeysOpen}
        onClose={() => setHotkeysOpen(false)}
        onHotkeyUpdated={handleUpdateHotkey}
      />

      <RolesModal
        open={rolesOpen}
        roleOptions={roleOptions}
        syncing={rolesSyncing}
        onClose={() => setRolesOpen(false)}
        onSyncOnline={async () => {
          await syncOnlineRolesNow();
        }}
        onUpsertRole={async (en, zh, aliases) => {
          const [updatedSettings, nextOptions] = await api.upsertCustomRole(
            en,
            zh,
            aliases
          );
          setSettings(updatedSettings);
          setRoleOptions(nextOptions);
          await refreshInstalled();
          setStatusMsg(`已更新角色「${zh || en}」并重新归类本地 Mod`);
        }}
        onDeleteRole={async (en) => {
          const [updatedSettings, nextOptions] = await api.deleteCustomRole(en);
          setSettings(updatedSettings);
          setRoleOptions(nextOptions);
          await refreshInstalled();
          setStatusMsg(`已移除自定义角色「${en}」`);
        }}
      />
    </div>
  );
}

interface NavTabProps {
  active: boolean;
  onClick: () => void;
  icon: React.ReactNode;
  label: string;
  badge?: string;
  badgeHighlight?: boolean;
}

const NavTab: React.FC<NavTabProps> = ({
  active,
  onClick,
  icon,
  label,
  badge,
  badgeHighlight,
}) => (
  <button
    onClick={onClick}
    className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors cursor-pointer ${
      active
        ? "bg-sky-500/15 text-sky-200 border border-sky-500/40"
        : "text-slate-400 border border-transparent hover:bg-slate-800/60 hover:text-slate-200"
    }`}
  >
    {icon}
    <span>{label}</span>
    {badge && (
      <span
        className={`rounded-full px-1.5 py-0.2 text-[10px] ${
          badgeHighlight
            ? "bg-sky-500 text-white"
            : "bg-slate-800 text-slate-300"
        }`}
      >
        {badge}
      </span>
    )}
  </button>
);
