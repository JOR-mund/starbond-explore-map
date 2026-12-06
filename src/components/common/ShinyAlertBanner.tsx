import React from 'react';
import { LocateFixed, Sparkles, Volume2, VolumeX, X } from 'lucide-react';
import {
  formatShinyLocationSummary,
  type ShinySightingEvent,
} from '@/types/atlas';

export interface ShinyAlertBannerProps {
  variant: 'canvas' | 'overlay';
  sighting: ShinySightingEvent;
  soundEnabled: boolean;
  interactive?: boolean;
  /** Compact left-aligned layout when the top-right red takeoff card is expanded on AtlasCanvas */
  avoidTopRightCard?: boolean;
  onLocate?: () => void;
  onToggleSound?: () => void;
  onDismiss?: () => void;
}

export const ShinyAlertBanner: React.FC<ShinyAlertBannerProps> = React.memo(({
  variant,
  sighting,
  soundEnabled,
  interactive = true,
  avoidTopRightCard = false,
  onLocate,
  onToggleSound,
  onDismiss,
}) => {
  const summary = formatShinyLocationSummary(sighting, variant === 'overlay');
  const soundTooltip = soundEnabled
    ? '星彩音效：指引时发声（点击切换静音）'
    : '星彩音效：静音（点击开启指引时发声）';

  if (variant === 'overlay') {
    return (
      <div
        onMouseDown={(e) => e.stopPropagation()}
        className="h-[26px] w-full rounded-xl px-2 border border-fuchsia-300/60 bg-[#190e2e]/95 bg-gradient-to-r from-[#190e2e]/96 via-[#2b105c]/95 to-[#3d1547]/95 shadow-[0_0_16px_rgba(167,139,250,0.36),0_4px_12px_rgba(2,6,23,0.65)] flex items-center justify-between gap-1.5 text-[10.5px] leading-none text-amber-50 select-none"
      >
        <div className="flex items-center gap-1 min-w-0 flex-1">
          <Sparkles className="w-3 h-3 text-amber-300 shrink-0" />
          <span className="font-bold bg-gradient-to-r from-amber-200 via-fuchsia-200 to-violet-200 bg-clip-text text-transparent shrink-0">
            星彩奇波
          </span>
          <span className="text-fuchsia-200/80 shrink-0">·</span>
          <span className="text-amber-100/95 font-medium truncate tabular-nums">
            {summary}
          </span>
        </div>

        {interactive && (
          <div className="flex items-center gap-0.5 shrink-0">
            {onToggleSound && (
              <button
                type="button"
                onClick={onToggleSound}
                onMouseDown={(e) => e.stopPropagation()}
                title={soundTooltip}
                aria-label={soundTooltip}
                className={`w-[20px] h-[20px] rounded-md border flex items-center justify-center transition cursor-pointer ${
                  soundEnabled
                    ? 'bg-amber-400/20 border-amber-300/60 text-amber-200 hover:bg-amber-400/30'
                    : 'bg-slate-950/60 border-violet-400/35 text-violet-200/75 hover:text-white hover:border-violet-300/60'
                }`}
              >
                {soundEnabled ? (
                  <Volume2 className="w-2.5 h-2.5" />
                ) : (
                  <VolumeX className="w-2.5 h-2.5" />
                )}
              </button>
            )}
            {onDismiss && (
              <button
                type="button"
                onClick={onDismiss}
                onMouseDown={(e) => e.stopPropagation()}
                title="隐藏本次横幅"
                aria-label="关闭星彩横幅"
                className="w-[20px] h-[20px] rounded-md border border-violet-400/30 bg-slate-950/55 hover:bg-violet-900/75 text-violet-200/80 hover:text-white flex items-center justify-center transition cursor-pointer"
              >
                <X className="w-2.5 h-2.5" />
              </button>
            )}
          </div>
        )}
      </div>
    );
  }

  return (
    <div
      onMouseDown={(e) => e.stopPropagation()}
      className={`pointer-events-auto w-fit max-w-full rounded-full border border-fuchsia-300/65 bg-[#190e2e]/95 bg-gradient-to-r from-[#190e2e]/96 via-[#2b105c]/95 to-[#41164a]/95 shadow-[0_0_20px_rgba(167,139,250,0.40),0_8px_22px_rgba(2,6,23,0.6)] flex items-center text-amber-50 select-none ${
        avoidTopRightCard
          ? 'pl-2 pr-1.5 py-1 gap-1.5 text-[11px]'
          : 'pl-3 pr-2 py-1.5 gap-2 text-xs'
      }`}
    >
      <div className={`flex items-center min-w-0 ${avoidTopRightCard ? 'gap-1' : 'gap-1.5'}`}>
        <span
          className={`rounded-full bg-gradient-to-br from-violet-400/35 via-fuchsia-400/35 to-amber-300/40 border border-amber-300/60 flex items-center justify-center shrink-0 ${
            avoidTopRightCard ? 'w-4 h-4' : 'w-5 h-5'
          }`}
        >
          <Sparkles
            className={`text-amber-300 ${avoidTopRightCard ? 'w-2.5 h-2.5' : 'w-3 h-3'}`}
          />
        </span>
        <span className="font-bold bg-gradient-to-r from-amber-200 via-fuchsia-200 to-violet-200 bg-clip-text text-transparent whitespace-nowrap shrink-0">
          {avoidTopRightCard ? '星彩奇波' : '发现星彩奇波'}
        </span>
        <span className="text-fuchsia-300/80 shrink-0">·</span>
        <span
          className={`font-semibold text-amber-100 truncate tabular-nums ${
            avoidTopRightCard ? 'max-w-[130px]' : 'max-w-[180px]'
          }`}
        >
          {summary}
        </span>
      </div>

      <div className="flex items-center gap-1 shrink-0">
        {onLocate && (
          <button
            type="button"
            onClick={onLocate}
            title="定位大地图到星彩奇波坐标"
            className={`h-6 rounded-full border border-amber-300/65 bg-gradient-to-r from-amber-400/25 to-fuchsia-400/25 hover:from-amber-400/40 hover:to-fuchsia-400/40 text-amber-100 font-semibold flex items-center gap-1 transition whitespace-nowrap cursor-pointer ${
              avoidTopRightCard ? 'px-1.5 text-[10.5px]' : 'px-2 text-[11px]'
            }`}
          >
            <LocateFixed className="w-3 h-3 text-amber-300 shrink-0" />
            <span>定位</span>
          </button>
        )}

        {onToggleSound && (
          <button
            type="button"
            onClick={onToggleSound}
            title={soundTooltip}
            aria-label={soundTooltip}
            className={`h-6 rounded-full border text-[11px] font-medium flex items-center justify-center gap-1 transition whitespace-nowrap cursor-pointer ${
              avoidTopRightCard ? 'w-6 px-0' : 'px-2'
            } ${
              soundEnabled
                ? 'bg-amber-400/20 border-amber-300/60 text-amber-100 hover:bg-amber-400/30'
                : 'bg-slate-950/55 border-violet-400/40 text-violet-200/85 hover:text-white hover:border-violet-300/65'
            }`}
          >
            {soundEnabled ? (
              <>
                <Volume2 className="w-3 h-3 text-amber-300 shrink-0" />
                {!avoidTopRightCard && <span className="hidden sm:inline">指引时发声</span>}
              </>
            ) : (
              <>
                <VolumeX className="w-3 h-3 text-violet-300 shrink-0" />
                {!avoidTopRightCard && <span className="hidden sm:inline">静音</span>}
              </>
            )}
          </button>
        )}

        {onDismiss && (
          <button
            type="button"
            onClick={onDismiss}
            title="关闭横幅（地图信标与发现记录仍保留）"
            aria-label="关闭星彩提示横幅"
            className="w-6 h-6 rounded-full border border-violet-400/35 bg-slate-950/55 hover:bg-violet-900/80 text-violet-200/80 hover:text-white flex items-center justify-center transition cursor-pointer"
          >
            <X className="w-3 h-3" />
          </button>
        )}
      </div>
    </div>
  );
});
