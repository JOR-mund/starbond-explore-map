import React from 'react';
import { LocateFixed } from 'lucide-react';
import type { OverlayTeleportHint } from '@/types/atlas';

export interface TeleportGuidanceBadgeProps {
  hint: OverlayTeleportHint;
  compact?: boolean;
  onLocate?: () => void;
}

const TeleportGuidanceBadgeImpl: React.FC<TeleportGuidanceBadgeProps> = ({
  hint,
  compact = false,
  onLocate,
}) => {
  const canLocate = Boolean(
    onLocate && (hint.facilityPos || hint.landingPos || hint.entryLineTo || hint.isCrossMap),
  );

  const badgeClassName = compact
    ? 'w-full h-6 px-2 rounded-lg bg-cyan-500/12 border border-cyan-400/45 text-cyan-800 dark:text-cyan-200 flex items-center gap-1.5 text-[10.5px] leading-none transition min-w-0'
    : 'w-full px-2.5 py-1.5 rounded-xl bg-cyan-500/12 border border-cyan-400/45 text-cyan-800 dark:text-cyan-200 flex items-center gap-2 text-[11px] leading-snug transition min-w-0';

  const content = (
    <>
      <span className="w-1.5 h-1.5 rounded-full bg-cyan-500 dark:bg-cyan-400 shadow-[0_0_6px_rgba(34,211,238,0.85)] shrink-0" />
      <span className="font-semibold truncate flex-1 text-left">{hint.headline}</span>
      {canLocate && (
        <span className="inline-flex items-center gap-0.5 text-[9.5px] font-semibold text-cyan-700 dark:text-cyan-300 shrink-0 opacity-90">
          <LocateFixed className="w-2.5 h-2.5 shrink-0" />
          <span>定位节点</span>
        </span>
      )}
    </>
  );

  if (canLocate) {
    return (
      <button
        type="button"
        onClick={onLocate}
        title={`${hint.headline}（点击定位到目标传送节点）`}
        className={`${badgeClassName} hover:bg-cyan-500/20 hover:border-cyan-400/70 cursor-pointer`}
      >
        {content}
      </button>
    );
  }

  return (
    <div title={hint.headline} className={badgeClassName}>
      {content}
    </div>
  );
};

export const TeleportGuidanceBadge = React.memo(TeleportGuidanceBadgeImpl);
