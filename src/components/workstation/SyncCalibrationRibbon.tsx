import React, { useEffect, useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import {
  Check,
  Crosshair,
  Download,
  Edit3,
  Eye,
  History,
  Keyboard,
  Layers,
  Play,
  RefreshCw,
  ScanLine,
  ShieldAlert,
  ShieldCheck,
  Square,
  Trash2,
  Upload,
} from 'lucide-react';
import { formatBackupFilename, pickBackupExportPath } from '@/lib/backup';
import { formatHotkeyDisplay, isHotkeyEnabled } from '@/lib/hotkeys';
import { atlasApi, isTauriRuntime } from '@/lib/ipc';
import { useAtlasStore } from '@/stores/atlasStore';

const HOTKEY_CHOICES = [
  { id: 'F7', label: 'F7' },
  { id: 'F6', label: 'F6' },
  { id: 'F9', label: 'F9' },
  { id: 'Alt+G', label: 'Alt+G' },
  { id: 'disabled', label: '关闭' },
];

const SyncCalibrationRibbonImpl: React.FC = () => {
  const account = useAtlasStore((s) => s.account);
  const accountVerified = useAtlasStore((s) => s.telemetry.accountVerified);
  const elevation = useAtlasStore((s) => s.elevation);
  const ocrState = useAtlasStore((s) => s.ocrState);
  const scanRuns = useAtlasStore((s) => s.scanRuns);
  const automation = useAtlasStore((s) => s.automation);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const toggleHotkey = useAtlasStore((s) => s.toggleHotkey);
  const stopHotkey = useAtlasStore((s) => s.stopHotkey);
  const setGuideHotkey = useAtlasStore((s) => s.setGuideHotkey);
  const openHotkeyModal = useAtlasStore((s) => s.openHotkeyModal);
  const refreshChipoProgress = useAtlasStore((s) => s.refreshChipoProgress);
  const refreshElevationStatus = useAtlasStore((s) => s.refreshElevationStatus);
  const relaunchAsAdmin = useAtlasStore((s) => s.relaunchAsAdmin);
  const exportProgressBackup = useAtlasStore((s) => s.exportProgressBackup);
  const openRestoreConfirm = useAtlasStore((s) => s.openRestoreConfirm);
  const openResetModal = useAtlasStore((s) => s.openResetModal);
  const updateAccountLevels = useAtlasStore((s) => s.updateAccountLevels);
  const setLightboxImage = useAtlasStore((s) => s.setLightboxImage);
  const setNavSection = useAtlasStore((s) => s.setNavSection);
  const pushToast = useAtlasStore((s) => s.pushToast);

  // Calibration controls
  const dataset = useAtlasStore((s) => s.dataset);
  const currentMapId = useAtlasStore((s) => s.currentMapId);
  const autoRegion = useAtlasStore((s) => s.autoRegion);
  const setAutoRegion = useAtlasStore((s) => s.setAutoRegion);
  const triggerRelocate = useAtlasStore((s) => s.triggerRelocate);
  const landmarks = useAtlasStore((s) => s.calibrationLandmarks);
  const pendingMini = useAtlasStore((s) => s.pendingMiniLandmark);
  const setPendingMini = useAtlasStore((s) => s.setPendingMiniLandmark);
  const clearLandmarks = useAtlasStore((s) => s.clearCalibrationLandmarks);
  const applyCalibration = useAtlasStore((s) => s.applyCalibration);
  const setCalibrationOpen = useAtlasStore((s) => s.setCalibrationOpen);
  const desktopMode = useAtlasStore((s) => s.desktopMode);

  const [editingLevels, setEditingLevels] = useState(false);
  const [starInput, setStarInput] = useState(String(account?.starLevel ?? ''));
  const [homeInput, setHomeInput] = useState(String(account?.homeLevel ?? ''));
  const [calTab, setCalTab] = useState<'calibrate' | 'register'>('calibrate');
  const [previewB64, setPreviewB64] = useState<string | null>(null);
  const [selectedAnchorId, setSelectedAnchorId] = useState('');
  const [isDocHidden, setIsDocHidden] = useState<boolean>(
    () => typeof document !== 'undefined' && document.hidden,
  );

  // Reset selected teleport anchor whenever the viewed map changes
  useEffect(() => {
    setSelectedAnchorId('');
  }, [currentMapId]);

  // Track document visibility so background/minimized windows tear down the 350ms preview interval completely
  useEffect(() => {
    if (typeof document === 'undefined') return;
    const handleVisibility = () => {
      setIsDocHidden(document.hidden);
    };
    document.addEventListener('visibilitychange', handleVisibility);
    return () => {
      document.removeEventListener('visibilitychange', handleVisibility);
    };
  }, []);

  // Enable map click landmark picking strictly across component mount / unmount
  useEffect(() => {
    setCalibrationOpen(true);
    void refreshElevationStatus();
    return () => {
      setCalibrationOpen(false);
    };
  }, [setCalibrationOpen, refreshElevationStatus]);

  // Poll live circular minimap preview ONLY when visible and not in overlay mode (0 timer when hidden/overlay)
  useEffect(() => {
    if (desktopMode === 'overlay' || isDocHidden) {
      return;
    }
    let alive = true;
    let inFlight = false;
    const poll = async () => {
      if (inFlight || !alive || document.hidden) {
        return;
      }
      inFlight = true;
      try {
        const b64 = await atlasApi.getMinimapPreview();
        if (alive) setPreviewB64(b64);
      } catch {
        // Ignore transient minimap preview IPC errors
      } finally {
        inFlight = false;
      }
    };
    void poll();
    const id = window.setInterval(poll, 350);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [desktopMode, isDocHidden]);

  const isRunning = automation?.running ?? false;
  const stopHotkeyDisplay = isHotkeyEnabled(stopHotkey) ? formatHotkeyDisplay(stopHotkey) : null;
  const isCustomGuideHotkey =
    isHotkeyEnabled(guideHotkey) &&
    !HOTKEY_CHOICES.some((hk) => hk.id.toLowerCase() === guideHotkey.trim().toLowerCase());
  const latestRun = scanRuns[0] ?? null;
  const latestIncompleteRun =
    latestRun && !latestRun.isComplete && latestRun.confirmedCount > 0 ? latestRun : null;
  const anchors =
    dataset?.points.filter(
      (p) =>
        (p.markerType === 'star_node' || p.markerType === 'teleport') &&
        !p.id.startsWith('world_borthpos.json:'),
    ) ?? [];

  const handleSaveLevels = async () => {
    const s = starInput.trim() ? Number(starInput.trim()) : null;
    const h = homeInput.trim() ? Number(homeInput.trim()) : null;
    if (
      (s != null && (!Number.isInteger(s) || s < 1 || s > 999)) ||
      (h != null && (!Number.isInteger(h) || h < 1 || h > 999))
    ) {
      pushToast({ title: '请输入 1 到 999 的有效整数', tone: 'warning' });
      return;
    }
    await updateAccountLevels(s, h);
    setEditingLevels(false);
  };

  const handleViewStoryImage = async () => {
    const b64 = await atlasApi.getStoryImageB64();
    if (!b64) {
      pushToast({ title: '暂无已截取的主线原图', tone: 'info' });
      return;
    }
    setLightboxImage({
      src: `data:image/png;base64,${b64}`,
      title: `主线进度 · ${account?.mainStoryTitle ?? ''}`,
      subtitle: account?.mainStoryObjective ?? undefined,
    });
  };

  const handleBackupExport = async () => {
    try {
      const filePath = await pickBackupExportPath();
      if (filePath) {
        await exportProgressBackup(filePath);
      }
    } catch (err) {
      pushToast({ title: '无法打开导出对话框', detail: String(err), tone: 'warning' });
    }
  };

  const handleBackupRestorePick = async () => {
    if (!isTauriRuntime()) {
      openRestoreConfirm(formatBackupFilename());
      return;
    }
    try {
      const chosen = await open({
        title: '选择星原探索地图备份文件',
        multiple: false,
        filters: [{ name: '星原探索地图备份', extensions: ['json'] }],
      });
      if (typeof chosen === 'string' && chosen.trim().length > 0) {
        openRestoreConfirm(chosen);
      }
    } catch (err) {
      pushToast({ title: '无法打开备份文件', detail: String(err), tone: 'warning' });
    }
  };

  const handleMiniClick = async (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const mx = ((e.clientX - rect.left) / rect.width) * 186;
    const my = ((e.clientY - rect.top) / rect.height) * 186;
    if (Math.hypot(mx - 92.5, my - 92.5) >= 78) return;
    if (calTab === 'calibrate') {
      if (landmarks.length >= 6) return;
      setPendingMini({ x: mx, y: my });
    } else {
      try {
        await atlasApi.registerCustomEncounter(currentMapId, mx, my, null);
        pushToast({ title: '已采集自定义奇遇模板，图标消失后自动完成', tone: 'success' });
      } catch (err) {
        pushToast({ title: '登记失败', detail: String(err), tone: 'error' });
      }
    }
  };

  return (
    <div className="flex-1 min-h-0 grid grid-cols-3 gap-2.5 p-3 overflow-hidden">
      {/* Column 1: Account, Main Quest, Shortcuts & Data Management */}
      <div className="astral-card rounded-xl p-2.5 flex flex-col justify-between gap-1.5 overflow-hidden">
        <div className="flex items-center justify-between gap-1.5 shrink-0 min-w-0">
          <div className="text-xs font-bold text-[var(--text-primary)] flex items-center gap-1 min-w-0 truncate">
            <ShieldCheck
              className={`w-3.5 h-3.5 shrink-0 ${
                accountVerified ? 'text-emerald-500' : 'text-[var(--text-muted)]'
              }`}
            />
            <span className="truncate">
              {accountVerified ? 'UID 已三帧核实' : '账号与快捷设置'}
            </span>
          </div>
          <div className="flex items-center gap-1 shrink-0">
            {elevation?.needsElevation ? (
              <button
                onClick={() => void relaunchAsAdmin()}
                title={
                  elevation.gameElevated
                    ? '检测到《蓝色星原》以管理员权限运行，点击立即 UAC 提权重启'
                    : '建议以管理员身份运行，点击立即提权重启'
                }
                className="h-6 px-1.5 rounded-md bg-amber-500/15 hover:bg-amber-500/25 border border-amber-500/45 text-amber-800 dark:text-amber-200 text-[10px] font-semibold flex items-center gap-0.5 shrink-0 cursor-pointer"
              >
                <ShieldAlert className="w-3 h-3 text-amber-600 dark:text-amber-400" />
                提权重启
              </button>
            ) : elevation?.appElevated ? (
              <span
                title="当前已以管理员身份运行，嵌套与抓图权限已就绪"
                className="h-5 px-1.5 rounded-full bg-emerald-500/12 border border-emerald-500/35 text-emerald-700 dark:text-emerald-300 text-[10px] font-medium flex items-center gap-0.5 shrink-0"
              >
                <ShieldCheck className="w-2.5 h-2.5" />
                管理员
              </span>
            ) : null}
            {account?.hasStoryImage && (
              <button
                onClick={() => void handleViewStoryImage()}
                className="h-6 px-1.5 rounded-md astral-subtle text-[10px] flex items-center gap-0.5 shrink-0 cursor-pointer"
              >
                <Eye className="w-3 h-3 text-sky-500" />
                主线原图
              </button>
            )}
            <button
              onClick={() => {
                setStarInput(String(account?.starLevel ?? ''));
                setHomeInput(String(account?.homeLevel ?? ''));
                setEditingLevels((v) => !v);
              }}
              className="h-6 px-1.5 rounded-md astral-subtle text-[10px] flex items-center gap-0.5 shrink-0 cursor-pointer"
            >
              <Edit3 className="w-2.5 h-2.5" />
              核对等级
            </button>
          </div>
        </div>

        {editingLevels ? (
          <div className="flex items-center gap-1.5 shrink-0">
            <input
              type="number"
              placeholder="星识"
              value={starInput}
              onChange={(e) => setStarInput(e.target.value)}
              className="w-16 h-6 px-2 rounded-md astral-input text-xs"
            />
            <input
              type="number"
              placeholder="家园"
              value={homeInput}
              onChange={(e) => setHomeInput(e.target.value)}
              className="w-16 h-6 px-2 rounded-md astral-input text-xs"
            />
            <button
              onClick={() => void handleSaveLevels()}
              className="flex-1 h-6 rounded-md bg-sky-500 text-slate-950 font-bold text-xs cursor-pointer"
            >
              保存
            </button>
          </div>
        ) : (
          <div className="rounded-lg bg-[var(--surface-subtle)] border border-[var(--border-subtle)] px-2.5 py-1 text-[11px] truncate shrink-0">
            <span className="text-[var(--text-muted)]">当前主线：</span>
            <span className="font-semibold text-[var(--text-primary)]">
              {account?.mainStoryTitle ?? '尚未自动读取'}
            </span>
          </div>
        )}

        <div className="space-y-1 shrink-0">
          <div className="flex items-center justify-between gap-1 text-[10px] text-[var(--text-muted)]">
            <div className="flex items-center gap-1 min-w-0">
              <Keyboard className="w-3 h-3 text-sky-500 shrink-0" />
              <button
                type="button"
                onClick={() => openHotkeyModal()}
                title={`完成 ${formatHotkeyDisplay(guideHotkey)} · 大地图 ${formatHotkeyDisplay(toggleHotkey)} · 急停 ${formatHotkeyDisplay(stopHotkey)}（点击打开自定义快捷键设置）`}
                className="px-1.5 py-0.5 rounded bg-sky-500/15 hover:bg-sky-500/25 border border-sky-500/40 text-sky-700 dark:text-sky-200 font-semibold leading-none shrink-0 cursor-pointer transition"
              >
                自定义快捷键
              </button>
              <button
                type="button"
                onClick={() => openHotkeyModal()}
                title={`大地图 ${formatHotkeyDisplay(toggleHotkey)} · 急停 ${formatHotkeyDisplay(stopHotkey)}`}
                className="text-[9.5px] font-mono text-[var(--text-muted)] hover:text-[var(--text-primary)] truncate cursor-pointer"
              >
                图:{formatHotkeyDisplay(toggleHotkey)} 停:{formatHotkeyDisplay(stopHotkey)}
              </button>
            </div>
            <button
              onClick={async () => {
                const ok = await atlasApi.moveToGameDesktop();
                pushToast({
                  title: ok ? '已移至游戏虚拟桌面' : '请先连接游戏后再切换虚拟桌面',
                  tone: ok ? 'success' : 'warning',
                });
              }}
              className="text-teal-600 dark:text-teal-400 hover:underline flex items-center gap-0.5 shrink-0 cursor-pointer"
            >
              <Layers className="w-3 h-3" />
              移至游戏桌面
            </button>
          </div>
          <div className="flex items-center gap-1">
            {isCustomGuideHotkey && (
              <button
                type="button"
                onClick={() => openHotkeyModal()}
                title={`当前自定义完成快捷键：${formatHotkeyDisplay(guideHotkey)}（点击修改）`}
                className="h-6 px-1.5 rounded-md text-[10px] font-semibold border bg-sky-500/20 border-sky-500/50 text-sky-700 dark:text-sky-200 truncate max-w-[92px] shrink-0 cursor-pointer"
              >
                {formatHotkeyDisplay(guideHotkey)}
              </button>
            )}
            {HOTKEY_CHOICES.map((hk) => {
              const active = guideHotkey.trim().toLowerCase() === hk.id.toLowerCase();
              return (
                <button
                  key={hk.id}
                  type="button"
                  onClick={() => void setGuideHotkey(hk.id)}
                  className={`flex-1 min-w-0 h-6 rounded-md text-[10px] font-medium border truncate cursor-pointer ${
                    active
                      ? 'bg-sky-500/20 border-sky-500/45 text-sky-700 dark:text-sky-200'
                      : 'astral-subtle'
                  }`}
                >
                  {hk.label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="grid grid-cols-3 gap-1 shrink-0">
          <button
            onClick={() => void handleBackupExport()}
            title="导出全部账号的点位、奇波与扫描档案为 JSON 备份"
            className="h-6 rounded-md astral-subtle hover:border-sky-500/45 text-[10px] font-medium flex items-center justify-center gap-1 cursor-pointer"
          >
            <Download className="w-3 h-3 text-sky-500 shrink-0" />
            <span className="truncate">备份进度</span>
          </button>
          <button
            onClick={() => void handleBackupRestorePick()}
            title="从本地 JSON 备份覆盖恢复点位、奇波与扫描档案"
            className="h-6 rounded-md astral-subtle hover:border-teal-500/45 text-[10px] font-medium flex items-center justify-center gap-1 cursor-pointer"
          >
            <Upload className="w-3 h-3 text-teal-500 shrink-0" />
            <span className="truncate">恢复备份</span>
          </button>
          <button
            onClick={() => openResetModal()}
            title="按范围安全清空探索点位或奇波进度（含二次确认）"
            className="h-6 rounded-md bg-rose-500/8 hover:bg-rose-500/18 border border-rose-500/35 text-rose-700 dark:text-rose-300 text-[10px] font-medium flex items-center justify-center gap-1 transition cursor-pointer"
          >
            <Trash2 className="w-3 h-3 shrink-0" />
            <span className="truncate">重置进度</span>
          </button>
        </div>
      </div>

      {/* Column 2: Catalog Auto Scanner, Supplement & Archives */}
      <div className="astral-card rounded-xl p-2.5 flex flex-col justify-between gap-2 overflow-hidden">
        <div className="flex items-center justify-between gap-2">
          <div className="text-xs font-bold text-[var(--text-primary)] flex items-center gap-1.5 min-w-0">
            <ScanLine className="w-3.5 h-3.5 text-sky-500 shrink-0" />
            <span className="truncate">
              图鉴扫描与续扫{stopHotkeyDisplay ? `（按 ${stopHotkeyDisplay} 急停）` : ''}
            </span>
          </div>
          <span
            className={`text-[10px] px-1.5 py-0.5 rounded-full border ${
              ocrState === 'ready'
                ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border-emerald-500/35'
                : 'bg-amber-500/15 text-amber-700 dark:text-amber-300 border-amber-500/35'
            }`}
          >
            {ocrState === 'ready' ? 'OCR 就绪' : '缺中文 OCR'}
          </span>
        </div>

        {!isRunning ? (
          <div className="grid grid-cols-2 gap-1.5">
            <button
              onClick={() =>
                void atlasApi.startReadAccountInfo().catch((err) => {
                  useAtlasStore.getState().pushToast({
                    title: '读取账号信息失败',
                    detail: String(err),
                    tone: 'warning',
                  });
                })
              }
              className="h-8 rounded-lg astral-subtle text-[11px] font-semibold flex items-center justify-center gap-1 cursor-pointer"
            >
              <Play className="w-3 h-3 text-sky-500" />
              自动读账号
            </button>
            <button
              onClick={() =>
                void atlasApi.startCatalogScan(null).catch((err) => {
                  useAtlasStore.getState().pushToast({
                    title: '启动图鉴扫描失败',
                    detail: String(err),
                    tone: 'warning',
                  });
                })
              }
              className="h-8 rounded-lg bg-gradient-to-r from-sky-500 to-teal-400 text-slate-950 font-bold text-[11px] flex items-center justify-center gap-1 cursor-pointer"
            >
              <ScanLine className="w-3.5 h-3.5" />
              全扫星临图志
            </button>
            {latestIncompleteRun ? (
              <button
                onClick={() =>
                  void atlasApi.startCatalogScan(latestIncompleteRun.runId).catch((err) => {
                    useAtlasStore.getState().pushToast({
                      title: '启动补扫失败',
                      detail: String(err),
                      tone: 'warning',
                    });
                  })
                }
                className="col-span-2 h-7 rounded-lg bg-amber-500/15 hover:bg-amber-500/25 border border-amber-500/40 text-amber-800 dark:text-amber-200 text-[11px] font-semibold flex items-center justify-center gap-1 cursor-pointer"
              >
                <RefreshCw className="w-3 h-3" />
                补扫漏项续读（{latestIncompleteRun.confirmedCount}/{latestIncompleteRun.totalCount}）
              </button>
            ) : latestRun?.isComplete ? (
              <div className="col-span-2 h-7 rounded-lg bg-emerald-500/12 border border-emerald-500/35 text-emerald-700 dark:text-emerald-300 text-[11px] font-semibold flex items-center justify-center gap-1 tabular-nums">
                <Check className="w-3.5 h-3.5" />
                图鉴已全部确认（{latestRun.confirmedCount}/{latestRun.totalCount}）
              </div>
            ) : null}
          </div>
        ) : (
          <div className="space-y-1.5">
            <div className="text-[11px] text-sky-700 dark:text-sky-200 truncate">
              {automation?.stage} ({automation?.confirmed}/{automation?.total})
            </div>
            <div className="h-1.5 rounded-full bg-[var(--surface-track)] overflow-hidden">
              <div
                className="h-full bg-gradient-to-r from-sky-500 to-teal-400 transition-all"
                style={{
                  width: `${
                    automation && automation.total > 0
                      ? Math.min(100, Math.round((automation.confirmed / automation.total) * 100))
                      : 10
                  }%`,
                }}
              />
            </div>
            <button
              onClick={() => void atlasApi.stopAutomation()}
              className="w-full h-7 rounded-lg bg-rose-500 text-white font-bold text-[11px] flex items-center justify-center gap-1 cursor-pointer"
            >
              <Square className="w-3 h-3 fill-white" />
              立即停止{stopHotkeyDisplay ? ` (${stopHotkeyDisplay})` : ''}
            </button>
          </div>
        )}

        <div className="flex items-center gap-1.5 text-[10px] text-[var(--text-muted)] overflow-x-auto">
          <History className="w-3 h-3 shrink-0" />
          {scanRuns.length === 0 ? (
            <span className="truncate">首次扫描后将自动存档，支持随时切换查看</span>
          ) : (
            scanRuns.slice(0, 3).map((r) => (
              <button
                key={r.runId}
                onClick={() => {
                  void refreshChipoProgress(r.runId);
                  setNavSection('chipo');
                }}
                className="px-2 py-0.5 rounded-md astral-subtle shrink-0 tabular-nums cursor-pointer"
              >
                {r.confirmedCount}/{r.totalCount}
              </button>
            ))
          )}
        </div>
      </div>

      {/* Column 3: Live Circular Minimap Calibration & Anchor Reset */}
      <div className="astral-card rounded-xl p-2.5 flex items-center gap-2.5 overflow-hidden">
        <div
          onClick={(e) => void handleMiniClick(e)}
          title="点击小地图固定地标后，再点左侧大地图同一位置完成双点校准"
          className="relative w-28 h-28 rounded-full shrink-0 border-2 border-amber-500/60 bg-slate-900 dark:bg-slate-950 overflow-hidden cursor-crosshair shadow-inner"
        >
          {previewB64 ? (
            <img
              src={`data:image/png;base64,${previewB64}`}
              alt="小地图"
              className="w-full h-full object-cover pointer-events-none"
            />
          ) : (
            <div className="w-full h-full flex items-center justify-center text-[10px] text-slate-400 text-center px-2">
              等待小地图画面
            </div>
          )}
          {calTab === 'calibrate' &&
            landmarks.map((lm, i) => (
              <div
                key={i}
                style={{ left: `${(lm.from.x / 186) * 100}%`, top: `${(lm.from.y / 186) * 100}%` }}
                className="absolute -translate-x-1/2 -translate-y-1/2 w-4 h-4 rounded-full bg-amber-400 text-slate-950 text-[9px] font-bold flex items-center justify-center"
              >
                {i + 1}
              </div>
            ))}
          {calTab === 'calibrate' && pendingMini && (
            <div
              style={{ left: `${(pendingMini.x / 186) * 100}%`, top: `${(pendingMini.y / 186) * 100}%` }}
              className="absolute -translate-x-1/2 -translate-y-1/2 w-3.5 h-3.5 rounded-full bg-sky-400 border-2 border-white animate-ping"
            />
          )}
        </div>

        <div className="flex-1 min-w-0 h-full flex flex-col justify-between gap-1.5">
          <div className="flex items-center justify-between gap-1">
            <div className="flex items-center gap-1 text-[11px] font-bold text-[var(--text-primary)]">
              <Crosshair className="w-3.5 h-3.5 text-amber-500" />
              定位与校准
            </div>
            <label className="flex items-center gap-1 text-[10px] text-[var(--text-secondary)] cursor-pointer">
              <input
                type="checkbox"
                checked={autoRegion}
                onChange={(e) => void setAutoRegion(e.target.checked)}
                className="accent-sky-500"
              />
              自动切区
            </label>
          </div>

          <div className="flex items-center gap-1">
            <button
              onClick={() => setCalTab('calibrate')}
              className={`flex-1 h-6 rounded-md text-[10px] font-medium cursor-pointer ${
                calTab === 'calibrate'
                  ? 'bg-amber-500/20 text-amber-800 dark:text-amber-200 border border-amber-500/40'
                  : 'astral-subtle'
              }`}
            >
              地标校准 ({landmarks.length})
            </button>
            <button
              onClick={() => {
                setCalTab('register');
                setPendingMini(null);
              }}
              className={`flex-1 h-6 rounded-md text-[10px] font-medium cursor-pointer ${
                calTab === 'register'
                  ? 'bg-sky-500/20 text-sky-700 dark:text-sky-200 border border-sky-500/40'
                  : 'astral-subtle'
              }`}
            >
              登记奇遇
            </button>
          </div>

          <div className="flex items-center gap-1">
            <select
              value={selectedAnchorId}
              onChange={(e) => setSelectedAnchorId(e.target.value)}
              className="flex-1 min-w-0 h-6 rounded-md astral-input px-1.5 text-[10px]"
            >
              <option value="" className="bg-white text-slate-900 dark:bg-slate-900 dark:text-slate-100">
                全图重定位 / 选锚点…
              </option>
              {anchors.map((a) => (
                <option
                  key={a.id}
                  value={a.id}
                  className="bg-white text-slate-900 dark:bg-slate-900 dark:text-slate-100"
                >
                  {a.name}
                </option>
              ))}
            </select>
            <button
              onClick={() => void triggerRelocate(selectedAnchorId || null)}
              className="h-6 px-2 rounded-md astral-subtle text-[10px] shrink-0 cursor-pointer"
            >
              重定位
            </button>
          </div>

          <div className="flex items-center gap-1">
            <button
              disabled={landmarks.length < 2 || Boolean(pendingMini)}
              onClick={() => void applyCalibration()}
              className="flex-1 h-6 rounded-md bg-amber-400 hover:bg-amber-300 disabled:opacity-35 text-slate-950 font-bold text-[10px] flex items-center justify-center gap-1 cursor-pointer"
            >
              <Check className="w-3 h-3" />
              应用校准
            </button>
            <button
              onClick={clearLandmarks}
              title="清空地标"
              className="w-6 h-6 rounded-md astral-subtle flex items-center justify-center cursor-pointer"
            >
              <Trash2 className="w-3 h-3" />
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};

export const SyncCalibrationRibbon = React.memo(SyncCalibrationRibbonImpl);
