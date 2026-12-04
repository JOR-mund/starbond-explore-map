import React, { useState } from 'react';
import {
  CheckCircle2,
  Edit3,
  Eye,
  History,
  Keyboard,
  Layers,
  Play,
  RefreshCw,
  ScanLine,
  ShieldCheck,
  Sparkles,
  Square,
  UserCheck,
} from 'lucide-react';
import { atlasApi } from '@/lib/ipc';
import { useAtlasStore } from '@/stores/atlasStore';

const HOTKEY_CHOICES = [
  { id: 'F7', label: 'F7' },
  { id: 'F6', label: 'F6' },
  { id: 'F9', label: 'F9' },
  { id: 'Alt+G', label: 'Alt+G' },
  { id: 'disabled', label: '关闭' },
];

export const ScannerDrawer: React.FC = () => {
  const account = useAtlasStore((s) => s.account);
  const telemetry = useAtlasStore((s) => s.telemetry);
  const ocrState = useAtlasStore((s) => s.ocrState);
  const scanRuns = useAtlasStore((s) => s.scanRuns);
  const automation = useAtlasStore((s) => s.automation);
  const activeArchiveRunId = useAtlasStore((s) => s.activeArchiveRunId);
  const guideHotkey = useAtlasStore((s) => s.guideHotkey);
  const setGuideHotkey = useAtlasStore((s) => s.setGuideHotkey);
  const refreshChipoProgress = useAtlasStore((s) => s.refreshChipoProgress);
  const updateAccountLevels = useAtlasStore((s) => s.updateAccountLevels);
  const setLightboxImage = useAtlasStore((s) => s.setLightboxImage);
  const setNavSection = useAtlasStore((s) => s.setNavSection);
  const pushToast = useAtlasStore((s) => s.pushToast);

  const [editingLevels, setEditingLevels] = useState(false);
  const [starInput, setStarInput] = useState(String(account?.starLevel ?? ''));
  const [homeInput, setHomeInput] = useState(String(account?.homeLevel ?? ''));

  const isRunning = automation?.running ?? false;
  const latestRun = scanRuns[0] ?? null;
  const latestIncompleteRun =
    latestRun && !latestRun.isComplete && latestRun.confirmedCount > 0 ? latestRun : null;

  const handleSaveLevels = async () => {
    const s = starInput.trim() ? Number(starInput.trim()) : null;
    const h = homeInput.trim() ? Number(homeInput.trim()) : null;
    if (
      (s != null && (!Number.isInteger(s) || s < 1 || s > 999)) ||
      (h != null && (!Number.isInteger(h) || h < 1 || h > 999))
    ) {
      pushToast({ title: '请输入 1 到 999 的有效整数等级', tone: 'warning' });
      return;
    }
    await updateAccountLevels(s, h);
    setEditingLevels(false);
  };

  const handleViewStoryImage = async () => {
    const b64 = await atlasApi.getStoryImageB64();
    if (!b64) {
      pushToast({ title: '暂无已截取的主线任务原图', tone: 'info' });
      return;
    }
    setLightboxImage({
      src: `data:image/png;base64,${b64}`,
      title: `主线进度 · ${account?.mainStoryTitle ?? ''}`,
      subtitle: account?.mainStoryObjective ?? undefined,
    });
  };

  const handleMoveToGameDesktop = async () => {
    const ok = await atlasApi.moveToGameDesktop();
    pushToast({
      title: ok ? '已将地图窗口移至游戏所在虚拟桌面' : '未能切换虚拟桌面（请先连接运行中的游戏）',
      tone: ok ? 'success' : 'warning',
    });
  };

  return (
    <div className="h-full flex flex-col gap-3 p-3.5 overflow-y-auto">
      {/* Account Summary Card */}
      <div className="astral-card rounded-2xl p-3.5 space-y-3 shrink-0">
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <div className="w-8 h-8 rounded-xl bg-sky-500/15 border border-sky-500/35 flex items-center justify-center text-sky-600 dark:text-sky-300">
              <UserCheck className="w-4 h-4" />
            </div>
            <div>
              <div className="text-xs font-bold text-[var(--text-primary)]">
                {account?.alias ?? '当前游戏账号'}
              </div>
              <div className="text-[10px] text-[var(--text-muted)] flex items-center gap-1">
                {telemetry.accountVerified ? (
                  <>
                    <ShieldCheck className="w-3 h-3 text-emerald-500 dark:text-emerald-400" />
                    <span className="text-emerald-600 dark:text-emerald-300">UID 已三帧核实</span>
                  </>
                ) : (
                  <span>本地会话（连游戏后自动核实 UID）</span>
                )}
              </div>
            </div>
          </div>

          <button
            onClick={() => {
              setStarInput(String(account?.starLevel ?? ''));
              setHomeInput(String(account?.homeLevel ?? ''));
              setEditingLevels((v) => !v);
            }}
            className="px-2 py-1 rounded-lg astral-subtle text-[11px] flex items-center gap-1 cursor-pointer"
          >
            <Edit3 className="w-3 h-3" />
            核对等级
          </button>
        </div>

        <div className="grid grid-cols-2 gap-2">
          <div className="rounded-xl bg-[var(--surface-subtle)] border border-[var(--border-subtle)] p-2.5">
            <div className="text-[10px] text-[var(--text-muted)]">星识等级</div>
            <div className="text-xl font-bold text-sky-600 dark:text-sky-300 tabular-nums mt-0.5">
              {account?.starLevel ?? '—'}
            </div>
          </div>
          <div className="rounded-xl bg-[var(--surface-subtle)] border border-[var(--border-subtle)] p-2.5">
            <div className="text-[10px] text-[var(--text-muted)]">家园等级</div>
            <div className="text-xl font-bold text-teal-600 dark:text-teal-300 tabular-nums mt-0.5">
              {account?.homeLevel ?? '—'}
            </div>
          </div>
        </div>

        {editingLevels && (
          <div className="rounded-xl bg-sky-500/8 border border-sky-500/30 p-2.5 space-y-2">
            <div className="grid grid-cols-2 gap-2">
              <input
                type="number"
                placeholder="星识"
                value={starInput}
                onChange={(e) => setStarInput(e.target.value)}
                className="h-8 px-2.5 rounded-lg astral-input text-xs"
              />
              <input
                type="number"
                placeholder="家园"
                value={homeInput}
                onChange={(e) => setHomeInput(e.target.value)}
                className="h-8 px-2.5 rounded-lg astral-input text-xs"
              />
            </div>
            <button
              onClick={() => void handleSaveLevels()}
              className="w-full h-7 rounded-lg bg-sky-500 hover:bg-sky-400 text-slate-950 text-xs font-bold cursor-pointer"
            >
              保存等级
            </button>
          </div>
        )}

        {/* Main story progress */}
        <div className="rounded-xl bg-[var(--surface-subtle)] border border-[var(--border-subtle)] p-2.5 space-y-1">
          <div className="flex items-center justify-between">
            <span className="text-[10px] text-[var(--text-muted)]">星之旅谣 · 当前主线</span>
            {account?.hasStoryImage && (
              <button
                onClick={() => void handleViewStoryImage()}
                className="text-[10px] text-sky-600 dark:text-sky-400 hover:underline flex items-center gap-1 cursor-pointer"
              >
                <Eye className="w-3 h-3" />
                查看原图
              </button>
            )}
          </div>
          <div className="text-xs font-semibold text-[var(--text-primary)]">
            {account?.mainStoryTitle ?? '尚未自动读取'}
          </div>
          {account?.mainStoryObjective && (
            <div className="text-[11px] text-[var(--text-muted)]">{account.mainStoryObjective}</div>
          )}
        </div>
      </div>

      {/* Automation Controls */}
      <div className="astral-card rounded-2xl p-3.5 space-y-2.5 shrink-0">
        <div className="flex items-center justify-between">
          <div className="text-xs font-bold text-[var(--text-primary)] flex items-center gap-1.5">
            <Sparkles className="w-4 h-4 text-amber-500 dark:text-amber-400" />
            游戏自动读取与图鉴扫描
          </div>
          <span
            className={`text-[10px] px-2 py-0.5 rounded-full border ${
              ocrState === 'ready'
                ? 'bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border-emerald-500/35'
                : 'bg-amber-500/15 text-amber-700 dark:text-amber-300 border-amber-500/35'
            }`}
          >
            {ocrState === 'ready' ? '中文 OCR 就绪' : '缺少中文 OCR'}
          </span>
        </div>

        <p className="text-[11px] text-[var(--text-muted)] leading-relaxed">
          启动后会将 16:9 游戏窗口切到前台操作。随时点击「停止」或在游戏内按住{' '}
          <kbd className="px-1 py-0.5 rounded bg-[var(--surface-subtle)] border border-[var(--border-subtle)] text-[var(--text-primary)] font-mono text-[10px]">
            F8
          </kbd>{' '}
          立即中止。
        </p>

        {!isRunning ? (
          <div className="space-y-2">
            <button
              onClick={() => void atlasApi.startReadAccountInfo()}
              className="w-full h-9 rounded-xl astral-subtle text-xs font-semibold flex items-center justify-center gap-2 cursor-pointer"
            >
              <Play className="w-3.5 h-3.5 text-sky-500 dark:text-sky-400" />
              自动读取星识 / 家园 / 主线
            </button>

            <button
              onClick={() => void atlasApi.startCatalogScan(null)}
              className="w-full h-10 rounded-xl bg-gradient-to-r from-sky-500 to-teal-400 hover:from-sky-400 hover:to-teal-300 text-slate-950 font-bold text-xs flex items-center justify-center gap-2 shadow-lg shadow-sky-500/20 transition cursor-pointer"
            >
              <ScanLine className="w-4 h-4" />
              全自动扫描「星临图志」
            </button>

            {latestIncompleteRun && (
              <button
                onClick={() => void atlasApi.startCatalogScan(latestIncompleteRun.runId)}
                className="w-full h-9 rounded-xl bg-amber-500/15 hover:bg-amber-500/25 border border-amber-500/40 text-amber-800 dark:text-amber-200 text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer"
              >
                <RefreshCw className="w-3.5 h-3.5" />
                补扫漏项（上次 {latestIncompleteRun.confirmedCount}/{latestIncompleteRun.totalCount}）
              </button>
            )}
          </div>
        ) : (
          <div className="space-y-2.5">
            <div className="rounded-xl bg-sky-500/10 border border-sky-500/35 p-3 space-y-2">
              <div className="flex items-center justify-between text-xs">
                <span className="font-semibold text-sky-800 dark:text-sky-200 truncate">
                  {automation?.stage}
                </span>
                <span className="text-sky-700 dark:text-sky-300 tabular-nums shrink-0 ml-2">
                  {automation?.confirmed}/{automation?.total}
                </span>
              </div>
              <div className="h-1.5 rounded-full bg-[var(--surface-track)] overflow-hidden">
                <div
                  className="h-full bg-gradient-to-r from-sky-500 to-teal-400 transition-all duration-200"
                  style={{
                    width: `${
                      automation && automation.total > 0
                        ? Math.min(100, Math.round((automation.confirmed / automation.total) * 100))
                        : 10
                    }%`,
                  }}
                />
              </div>
            </div>

            <button
              onClick={() => void atlasApi.stopAutomation()}
              className="w-full h-9 rounded-xl bg-rose-500 hover:bg-rose-600 text-white font-bold text-xs flex items-center justify-center gap-2 cursor-pointer"
            >
              <Square className="w-3.5 h-3.5 fill-white" />
              立即停止操作 (F8)
            </button>
          </div>
        )}

        {automation && !automation.running && (
          <div
            className={`rounded-xl px-3 py-2 text-xs border ${
              automation.error
                ? 'bg-rose-500/10 border-rose-500/35 text-rose-700 dark:text-rose-200'
                : 'bg-emerald-500/10 border-emerald-500/35 text-emerald-700 dark:text-emerald-200'
            }`}
          >
            <div className="flex items-center gap-1.5 font-medium">
              <CheckCircle2 className="w-3.5 h-3.5 shrink-0" />
              <span>{automation.stage}</span>
            </div>
          </div>
        )}
      </div>

      {/* Hotkey & Virtual Desktop Preferences */}
      <div className="astral-card rounded-2xl p-3.5 space-y-2.5 shrink-0">
        <div className="text-xs font-bold text-[var(--text-primary)] flex items-center gap-1.5">
          <Keyboard className="w-3.5 h-3.5 text-sky-500 dark:text-sky-400" />
          快捷操作与多桌面助手
        </div>
        <div>
          <div className="text-[11px] text-[var(--text-muted)] mb-1.5">
            全局快速完成快捷键（配合 <kbd className="font-mono">Alt+M</kbd> 呼出大地图）
          </div>
          <div className="grid grid-cols-5 gap-1">
            {HOTKEY_CHOICES.map((hk) => (
              <button
                key={hk.id}
                onClick={() => void setGuideHotkey(hk.id)}
                className={`h-7 rounded-lg text-[11px] font-medium border transition cursor-pointer ${
                  guideHotkey === hk.id
                    ? 'bg-sky-500/20 border-sky-500/45 text-sky-700 dark:text-sky-200'
                    : 'astral-subtle'
                }`}
              >
                {hk.label}
              </button>
            ))}
          </div>
        </div>
        <button
          onClick={() => void handleMoveToGameDesktop()}
          className="w-full h-8 rounded-lg astral-subtle text-[11px] font-medium flex items-center justify-center gap-1.5 cursor-pointer"
        >
          <Layers className="w-3.5 h-3.5 text-teal-600 dark:text-teal-400" />
          移至游戏所在的 Windows 虚拟桌面
        </button>
      </div>

      {/* Historical Scan Archives */}
      <div className="astral-card rounded-2xl p-3.5 space-y-2 shrink-0">
        <div className="flex items-center justify-between">
          <span className="text-xs font-bold text-[var(--text-primary)] flex items-center gap-1.5">
            <History className="w-3.5 h-3.5 text-[var(--text-muted)]" />
            历史扫描档案
          </span>
          {activeArchiveRunId && (
            <button
              onClick={() => void refreshChipoProgress(null)}
              className="text-[11px] text-sky-600 dark:text-sky-400 hover:underline cursor-pointer"
            >
              回到当前账号
            </button>
          )}
        </div>

        {scanRuns.length === 0 ? (
          <div className="text-[11px] text-[var(--text-muted)] py-3 text-center">
            完成首次「星临图志」扫描后，每轮记录会自动存档于此。
          </div>
        ) : (
          <div className="space-y-1.5 max-h-44 overflow-y-auto pr-1">
            {scanRuns.map((run) => {
              const active = activeArchiveRunId === run.runId;
              return (
                <button
                  key={run.runId}
                  onClick={() => {
                    void refreshChipoProgress(run.runId);
                    setNavSection('chipo');
                  }}
                  className={`w-full rounded-xl px-2.5 py-2 text-left text-xs flex items-center justify-between transition cursor-pointer ${
                    active ? 'astral-card-active' : 'astral-subtle'
                  }`}
                >
                  <div>
                    <div className="font-medium text-[var(--text-primary)] tabular-nums">
                      {run.confirmedCount}/{run.totalCount} 种
                      {run.isSupplement ? ' · 补扫' : ''}
                    </div>
                    <div className="text-[10px] text-[var(--text-muted)] tabular-nums">
                      {new Date(run.createdAt).toLocaleString('zh-CN')} · {(run.elapsedMs / 1000).toFixed(1)}s
                    </div>
                  </div>
                  <span className="text-[10px] text-sky-600 dark:text-sky-400">查看</span>
                </button>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
};
