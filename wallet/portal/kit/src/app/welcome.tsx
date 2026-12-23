// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The first-visit card ("billboard"): what the site is, what is real and what is not, and one
 * button into the page tour. Shown once (remember it in localStorage); never on recordings.
 */
import type { ReactNode } from 'react';
import { Dialog } from '@base-ui/react/dialog';
import { ArrowRight, Compass, X } from 'lucide-react';

export type BillboardColumn = { tone: 'real' | 'sim' | 'you'; head: string; body: string };

export function Billboard({
  open,
  onStart,
  onClose,
  mark,
  name,
  line,
  badge,
  title,
  flow,
  columns,
  startLabel = 'Show me around',
}: {
  open: boolean;
  onStart: () => void;
  onClose: () => void;
  mark: ReactNode;
  name: string;
  line?: string;
  badge?: ReactNode;
  title: string;
  flow?: string[];
  columns: BillboardColumn[];
  startLabel?: string;
}) {
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-[90] bg-ink-950/80 backdrop-blur-[2px] transition-opacity duration-300 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <Dialog.Viewport className="fixed inset-0 z-[91] flex items-end justify-center sm:items-center sm:p-6">
          <Dialog.Popup className="edge-flare relative max-h-[92dvh] w-full max-w-[880px] overflow-y-auto bg-ink-850 text-mist-100 outline-none shadow-[0_24px_80px_rgba(0,0,0,0.7)] transition-[opacity,transform] duration-300 ease-[var(--ease-expressive)] data-ending-style:translate-y-4 data-ending-style:opacity-0 data-starting-style:translate-y-4 data-starting-style:opacity-0">
            <div className="grid-bg pointer-events-none absolute inset-0 opacity-60" />
            <Dialog.Close aria-label="Close" className="absolute right-2 top-2 z-10 flex size-10 cursor-pointer items-center justify-center text-mist-300 hover:bg-ink-750 hover:text-white">
              <X size={18} />
            </Dialog.Close>
            <div className="relative px-6 pb-6 pt-7 sm:px-10 sm:pb-8 sm:pt-9">
              <div className="flex items-center gap-3">
                {mark}
                <span className="text-xl font-semibold tracking-[0.2px]">{name}</span>
                {line && <span className="hidden text-sm text-mist-300 sm:inline">{line}</span>}
                {badge && <span className="hidden sm:inline">{badge}</span>}
              </div>
              {badge && <div className="mt-4 sm:hidden">{badge}</div>}
              <Dialog.Title className="mt-6 max-w-[30ch] text-[28px] font-light leading-9 text-mist-100 sm:text-[34px] sm:leading-[42px]">{title}</Dialog.Title>
              {flow && <Flow steps={flow} />}
              <div className="mt-5 grid grid-cols-1 gap-px bg-ink-700 sm:grid-cols-3">
                {columns.map((c) => (
                  <Column key={c.head} {...c} />
                ))}
              </div>
              <div className="sticky bottom-0 z-10 -mx-6 mt-7 flex flex-wrap items-center gap-3 border-t border-ink-700 bg-ink-850/95 px-6 py-3 backdrop-blur sm:static sm:mx-0 sm:border-0 sm:bg-transparent sm:p-0 sm:backdrop-blur-none">
                <button
                  onClick={onStart}
                  autoFocus
                  className="inline-flex h-12 min-w-[220px] cursor-pointer items-center justify-between gap-6 bg-accent-strong px-4 text-sm text-white outline-none hover:bg-[#0050e6] focus-visible:outline-2 focus-visible:-outline-offset-4 focus-visible:outline-white"
                >
                  {startLabel} <Compass size={17} />
                </button>
                <button onClick={onClose} className="inline-flex h-12 cursor-pointer items-center px-4 text-sm text-mist-200 outline-none hover:bg-ink-750 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
                  Skip
                </button>
              </div>
            </div>
          </Dialog.Popup>
        </Dialog.Viewport>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** The whole job in three moves, on its own strip so it reads first. */
export function Flow({ steps, label = 'The flow' }: { steps: string[]; label?: string }) {
  return (
    <div className="mt-6 border-l-2 border-accent bg-ink-900/70 px-4 py-3">
      <div className="text-xs font-semibold uppercase tracking-[0.32px] text-mist-400">{label}</div>
      <ol className="mt-2 flex flex-col gap-1.5 text-sm leading-5 text-mist-100 sm:flex-row sm:items-center sm:gap-2">
        {steps.map((t, i) => (
          <li key={t} className="flex items-center gap-2">
            {i > 0 && <ArrowRight size={14} className="hidden shrink-0 text-mist-500 sm:block" aria-hidden />}
            <span className="tnum flex size-5 shrink-0 items-center justify-center bg-ink-700 text-xs text-mist-200">{i + 1}</span>
            <span>{t}</span>
          </li>
        ))}
      </ol>
    </div>
  );
}

function Column({ tone, head, body }: BillboardColumn) {
  const dot = tone === 'real' ? 'bg-emerald-400' : tone === 'sim' ? 'bg-amber-300' : 'bg-blue-400';
  return (
    <div className="bg-ink-900 p-4 sm:p-5">
      <div className="flex items-center gap-2 text-sm font-semibold text-mist-100">
        <span className={`size-2 ${dot}`} aria-hidden />
        {head}
      </div>
      <p className="mt-2 text-sm leading-5 text-mist-300">{body}</p>
    </div>
  );
}
