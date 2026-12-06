import React from 'react';
import type { OverlayTeleportHint } from '@/types/atlas';

export interface OverlayTeleportPillProps {
  hint: OverlayTeleportHint | null | undefined;
  interactive?: boolean;
  expanded?: boolean;
  onClick?: () => void;
}

const OverlayTeleportPillImpl: React.FC<OverlayTeleportPillProps> = ({
  hint,
  interactive = false,
  expanded = false,
  onClick,
}) => {
  if (!hint) return null;

  const clickable = Boolean(interactive && onClick);
  const sharedClass =
    'h-[22px] px-2 rounded-full bg-[#0b1220]/92 border inline-flex items-center gap-1.5 text-[10px] font-semibold text-rose-100 shadow-[0_2px_10px_rgba(244,63,94,0.28)] max-w-full transition';

  const content = (
    <>
      <span className="w-1.5 h-1.5 rounded-full bg-rose-500 shadow-[0_0_8px_#f43f5e] shrink-0" />
      <span className="truncate">{hint.headline}</span>
    </>
  );

  if (clickable) {
    return (
      <button
        type="button"
        onClick={onClick}
        onMouseDown={(e) => e.stopPropagation()}
        title={expanded ? `${hint.headline}（点击收起全图定位）` : `${hint.headline}（点击放大全图定位）`}
        className={`${sharedClass} pointer-events-auto cursor-pointer ${
          expanded
            ? 'border-rose-400/90 bg-rose-950/92 ring-1 ring-rose-400/50'
            : 'border-rose-400/65 hover:border-rose-300/90 hover:bg-rose-950/88'
        }`}
      >
        {content}
      </button>
    );
  }

  return (
    <div title={hint.headline} className={`${sharedClass} border-rose-400/65`}>
      {content}
    </div>
  );
};

export const OverlayTeleportPill = React.memo(OverlayTeleportPillImpl);
