import React, { useState } from 'react';
import { Info } from 'lucide-react';

interface InfoTipProps {
  text: string;
}

/** Accessible, beginner-friendly `(i)` tooltip icon inspired by clean desktop forms. */
export const InfoTip: React.FC<InfoTipProps> = ({ text }) => {
  const [open, setOpen] = useState(false);

  return (
    <span className="relative inline-flex items-center align-middle">
      <button
        type="button"
        aria-label={text}
        onClick={(e) => {
          e.stopPropagation();
          setOpen((v) => !v);
        }}
        onMouseEnter={() => setOpen(true)}
        onMouseLeave={() => setOpen(false)}
        onFocus={() => setOpen(true)}
        onBlur={() => setOpen(false)}
        className="w-4 h-4 rounded-full inline-flex items-center justify-center text-[var(--cr-subtle-ink)] hover:text-[var(--cr-ink)] cursor-help focus-visible:outline-2"
      >
        <Info size={12} />
      </button>
      {open && (
        <span
          role="tooltip"
          className="absolute z-50 bottom-full mb-1.5 start-0 w-60 p-2 rounded-lg border border-[var(--cr-border)] bg-[var(--cr-surface)] text-[11px] leading-relaxed font-normal text-[var(--cr-ink-secondary)] shadow-md pointer-events-none"
        >
          {text}
        </span>
      )}
    </span>
  );
};
