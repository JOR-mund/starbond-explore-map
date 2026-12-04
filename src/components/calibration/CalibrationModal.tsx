import React, { useEffect, useState } from 'react';
import { Check, Crosshair, MapPin, PlusCircle, RefreshCw, Trash2, X } from 'lucide-react';
import { atlasApi } from '@/lib/ipc';
import { useAtlasStore } from '@/stores/atlasStore';

export const CalibrationModal: React.FC = () => {
  const open = useAtlasStore((s) => s.calibrationOpen);
  const setOpen = useAtlasStore((s) => s.setCalibrationOpen);
  const landmarks = useAtlasStore((s) => s.calibrationLandmarks);
  const pendingMini = useAtlasStore((s) => s.pendingMiniLandmark);
  const setPendingMini = useAtlasStore((s) => s.setPendingMiniLandmark);
  const clearLandmarks = useAtlasStore((s) => s.clearCalibrationLandmarks);
  const applyCalibration = useAtlasStore((s) => s.applyCalibration);
  const triggerRelocate = useAtlasStore((s) => s.triggerRelocate);
  const dataset = useAtlasStore((s) => s.dataset);
  const autoRegion = useAtlasStore((s) => s.autoRegion);
  const setAutoRegion = useAtlasStore((s) => s.setAutoRegion);
  const currentMapId = useAtlasStore((s) => s.currentMapId);
  const pushToast = useAtlasStore((s) => s.pushToast);

  const [tab, setTab] = useState<'calibrate' | 'register'>('calibrate');
  const [previewB64, setPreviewB64] = useState<string | null>(null);
  const [selectedAnchorId, setSelectedAnchorId] = useState('');
  const [customLabel, setCustomLabel] = useState('');

  useEffect(() => {
    if (!open) return;
    let alive = true;
    const poll = async () => {
      const b64 = await atlasApi.getMinimapPreview();
      if (alive) setPreviewB64(b64);
    };
    void poll();
    const id = window.setInterval(poll, 350);
    return () => {
      alive = false;
      window.clearInterval(id);
    };
  }, [open]);

  if (!open) return null;

  const anchors =
    dataset?.points.filter(
      (p) =>
        (p.markerType === 'star_node' || p.markerType === 'teleport') &&
        !p.id.startsWith('world_borthpos.json:'),
    ) ?? [];

  const handleMiniClick = async (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const mx = ((e.clientX - rect.left) / rect.width) * 186;
    const my = ((e.clientY - rect.top) / rect.height) * 186;
    const distFromCenter = Math.hypot(mx - 92.5, my - 92.5);
    if (distFromCenter >= 84) return;

    if (tab === 'calibrate') {
      if (landmarks.length >= 6) {
        pushToast({ title: '已标记 6 对地标，可直接应用校准', tone: 'info' });
        return;
      }
      setPendingMini({ x: mx, y: my });
    } else {
      try {
        await atlasApi.registerCustomEncounter(
          currentMapId,
          mx,
          my,
          customLabel.trim() || null,
        );
        setCustomLabel('');
        pushToast({ title: '已登记自定义奇遇模板，图标消失后将自动记录完成', tone: 'success' });
      } catch (err) {
        pushToast({ title: '登记失败', detail: String(err), tone: 'error' });
      }
    }
  };

  return (
    <div className="absolute left-4 bottom-16 z-30 w-[356px] max-w-[calc(100%-32px)] astral-glass rounded-2xl overflow-hidden">
      {/* Header */}
      <div className="px-3.5 py-2.5 border-b border-[var(--border-subtle)] flex items-center justify-between">
        <div className="flex items-center gap-2">
          <Crosshair className="w-4 h-4 text-amber-500 dark:text-amber-400" />
          <span className="text-xs font-bold text-[var(--text-primary)]">定位控制与地标校准</span>
        </div>
        <button
          onClick={() => setOpen(false)}
          className="w-6 h-6 rounded-lg flex items-center justify-center text-[var(--text-muted)] hover:bg-[var(--surface-subtle-hover)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>

      <div className="p-3.5 space-y-3">
        {/* Quick relocate & auto region */}
        <div className="flex items-center justify-between gap-2">
          <button
            onClick={() => void triggerRelocate(null)}
            className="flex-1 h-8 rounded-xl bg-sky-500/15 hover:bg-sky-500/25 border border-sky-500/40 text-sky-700 dark:text-sky-200 text-xs font-medium flex items-center justify-center gap-1.5 cursor-pointer"
          >
            <RefreshCw className="w-3.5 h-3.5" />
            全图自动重定位
          </button>
          <label className="flex items-center gap-1.5 text-xs text-[var(--text-secondary)] cursor-pointer shrink-0">
            <input
              type="checkbox"
              checked={autoRegion}
              onChange={(e) => void setAutoRegion(e.target.checked)}
              className="accent-sky-500"
            />
            自动切区
          </label>
        </div>

        {/* Anchor reset */}
        {anchors.length > 0 && (
          <div className="flex items-center gap-1.5">
            <select
              value={selectedAnchorId}
              onChange={(e) => setSelectedAnchorId(e.target.value)}
              className="flex-1 h-8 rounded-lg astral-input px-2 text-xs"
            >
              <option value="" className="bg-white text-slate-900 dark:bg-slate-900 dark:text-slate-100">
                选择传送锚点辅助定位…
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
              disabled={!selectedAnchorId}
              onClick={() => void triggerRelocate(selectedAnchorId)}
              className="h-8 px-2.5 rounded-lg astral-subtle disabled:opacity-40 text-xs cursor-pointer"
            >
              锚点重置
            </button>
          </div>
        )}

        {/* Mode Tabs: Calibrate vs Register Custom Encounter */}
        <div className="grid grid-cols-2 p-0.5 rounded-xl bg-[var(--surface-subtle)] border border-[var(--border-subtle)]">
          <button
            onClick={() => setTab('calibrate')}
            className={`h-7 rounded-lg text-xs font-medium cursor-pointer transition ${
              tab === 'calibrate'
                ? 'bg-amber-500/20 text-amber-800 dark:text-amber-200'
                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
            }`}
          >
            地标手动校准
          </button>
          <button
            onClick={() => setTab('register')}
            className={`h-7 rounded-lg text-xs font-medium cursor-pointer transition ${
              tab === 'register'
                ? 'bg-sky-500/20 text-sky-700 dark:text-sky-200'
                : 'text-[var(--text-muted)] hover:text-[var(--text-primary)]'
            }`}
          >
            登记小地图奇遇
          </button>
        </div>

        {/* Circular Live Minimap Interactive Preview */}
        <div className="flex items-center gap-3">
          <div
            onClick={(e) => void handleMiniClick(e)}
            className="relative w-36 h-36 rounded-full shrink-0 border-2 border-amber-500/60 bg-slate-900 dark:bg-slate-950 overflow-hidden cursor-crosshair shadow-inner"
          >
            {previewB64 ? (
              <img
                src={`data:image/png;base64,${previewB64}`}
                alt="游戏小地图"
                className="w-full h-full object-cover pointer-events-none"
              />
            ) : (
              <div className="w-full h-full flex items-center justify-center text-[11px] text-slate-400 text-center px-3">
                等待游戏小地图画面
              </div>
            )}

            {tab === 'calibrate' &&
              landmarks.map((lm, i) => (
                <div
                  key={i}
                  style={{
                    left: `${(lm.from.x / 186) * 100}%`,
                    top: `${(lm.from.y / 186) * 100}%`,
                  }}
                  className="absolute -translate-x-1/2 -translate-y-1/2 w-4 h-4 rounded-full bg-amber-400 text-slate-950 text-[10px] font-bold flex items-center justify-center shadow"
                >
                  {i + 1}
                </div>
              ))}

            {tab === 'calibrate' && pendingMini && (
              <div
                style={{
                  left: `${(pendingMini.x / 186) * 100}%`,
                  top: `${(pendingMini.y / 186) * 100}%`,
                }}
                className="absolute -translate-x-1/2 -translate-y-1/2 w-4 h-4 rounded-full bg-sky-400 border-2 border-white animate-ping"
              />
            )}
          </div>

          <div className="flex-1 min-w-0 space-y-2 text-xs">
            {tab === 'calibrate' ? (
              <>
                <p className="text-[11px] text-[var(--text-secondary)] leading-relaxed">
                  {pendingMini
                    ? '① 已选小地图点，现在点击右侧大地图的同一固定地标。'
                    : `先点左侧小地图固定地标，再点大地图相同位置（已标记 ${landmarks.length}/2+ 对）。`}
                </p>
                <div className="flex gap-1.5">
                  <button
                    disabled={landmarks.length < 2 || Boolean(pendingMini)}
                    onClick={() => void applyCalibration()}
                    className="flex-1 h-8 rounded-lg bg-amber-400 hover:bg-amber-300 disabled:opacity-35 text-slate-950 font-bold text-xs flex items-center justify-center gap-1 cursor-pointer"
                  >
                    <Check className="w-3.5 h-3.5" />
                    应用校准
                  </button>
                  <button
                    onClick={clearLandmarks}
                    title="清空已选地标"
                    className="w-8 h-8 rounded-lg astral-subtle flex items-center justify-center cursor-pointer"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </div>
              </>
            ) : (
              <>
                <p className="text-[11px] text-[var(--text-secondary)] leading-relaxed">
                  定位稳定后，输入名称并点击左侧小地图上清晰可见的奇遇图标即可采集模板。
                </p>
                <div className="relative">
                  <MapPin className="w-3.5 h-3.5 text-[var(--text-muted)] absolute left-2 top-1/2 -translate-y-1/2" />
                  <input
                    type="text"
                    value={customLabel}
                    onChange={(e) => setCustomLabel(e.target.value)}
                    placeholder="可选：点位名称"
                    className="w-full h-8 pl-7 pr-2 rounded-lg astral-input text-xs"
                  />
                </div>
                <div className="text-[10px] text-sky-600 dark:text-sky-400 flex items-center gap-1">
                  <PlusCircle className="w-3 h-3" />
                  直接点击小地图图标即可登记
                </div>
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
