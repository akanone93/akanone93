// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The frame of the safety console: its own name and band, and Stop on every page. */
import { Dialog } from '@base-ui/react/dialog';
import { type LucideIcon, OctagonX } from 'lucide-react';
import { type ReactNode, useRef, useState } from 'react';
import { NavLink } from 'react-router';
import type { Send } from '../act/once';
import { useOnce } from '../act/useOnce';
import { en } from '../messages/en';
import { Button, cx } from '../ui/primitives';

export type Stoppable = { id: string; label: string };
export type StopRequest = { target: string; reason: string };

/** Two presses and a reason: "Stop", then "Stop now". */
export function Stop({ targets, send }: { targets: readonly Stoppable[]; send: Send<StopRequest> }) {
  const [target, setTarget] = useState(targets[0]?.id ?? '');
  const [reason, setReason] = useState('');
  const [progress, once] = useOnce(send);
  const field = useRef<HTMLTextAreaElement>(null);
  return (
    <Dialog.Root onOpenChange={(open) => !open && once.clear()}>
      <Dialog.Trigger className="flex h-8 cursor-pointer items-center gap-3 border border-white px-4 text-sm text-white outline-none hover:bg-mist-100 hover:text-ink-900 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white">
        {en.safety.stop}
        <OctagonX size={15} aria-hidden />
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 bg-black/60" />
        <Dialog.Popup initialFocus={field} className="fixed inset-x-4 top-16 mx-auto max-w-[420px] bg-ink-850 p-6">
          <Dialog.Title className="text-lg text-mist-100">{en.safety.stop}</Dialog.Title>
          <form
            className="mt-3 space-y-3"
            onSubmit={(e) => {
              e.preventDefault();
              if (target && reason.trim()) once.start({ target, reason: reason.trim() });
            }}
          >
            <label className="flex flex-col gap-1 text-xs text-mist-400">
              {en.safety.what}
              <select value={target} onChange={(e) => setTarget(e.target.value)} className="min-h-10 bg-ink-750 px-2">
                {targets.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="flex flex-col gap-1 text-xs text-mist-400">
              {en.safety.reason}
              <textarea
                ref={field}
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                className="bg-ink-750 p-2 text-sm text-mist-100"
              />
            </label>
            <p role="status" className="text-sm text-mist-100">
              {progress.step === 'unknown' && en.safety.unknown}
              {progress.step === 'answered' &&
                (progress.answer.ok ? en.safety.done : `${en.safety.failed} ${progress.answer.text}`)}
            </p>
            <div className="flex gap-3">
              <Button variant="primary" type="submit" disabled={!reason.trim() || progress.step !== 'ready'}>
                {en.safety.now}
              </Button>
              <Dialog.Close className="min-h-8 text-sm text-link">{en.safety.close}</Dialog.Close>
            </div>
          </form>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export type SafetyItem = { to: string; label: string; icon: LucideIcon; count?: number; end?: boolean };

const ROW =
  'relative flex shrink-0 items-center gap-3 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white';
const HERE =
  'font-semibold text-mist-100 after:absolute after:inset-x-4 after:bottom-0 after:h-[3px] after:bg-accent lg:bg-ink-750 lg:after:hidden lg:before:absolute lg:before:inset-y-0 lg:before:start-0 lg:before:w-[3px] lg:before:bg-accent';

function Pages({ items }: { items: readonly SafetyItem[] }) {
  return (
    <nav
      aria-label={en.safety.name}
      className="no-bar sticky top-12 z-20 flex overflow-x-auto border-b border-ink-750 bg-ink-900 lg:h-[calc(100dvh-48px)] lg:flex-col lg:border-b-0 lg:border-e lg:py-2"
    >
      {items.map((i) => (
        <NavLink
          key={i.to}
          to={i.to}
          end={i.end}
          className={({ isActive }) =>
            cx(ROW, 'h-11 px-4 lg:h-10', isActive ? HERE : 'text-mist-300 hover:bg-ink-800 hover:text-mist-100')
          }
        >
          <i.icon size={16} strokeWidth={1.75} aria-hidden />
          <span className="lg:flex-1">{i.label}</span>
          {!!i.count && <span className="tnum text-xs text-mist-400">{i.count}</span>}
        </NavLink>
      ))}
    </nav>
  );
}

type FrameProps = {
  institution: string;
  person: string;
  items: readonly SafetyItem[];
  targets: readonly Stoppable[];
  send: Send<StopRequest>;
  children: ReactNode;
};

/** One list of pages and one action in the middle that is always there: stop. No find box. */
export function SafetyFrame({ institution, person, items, targets, send, children }: FrameProps) {
  return (
    <div data-part="safety">
      <header className="sticky top-0 z-40 border-b border-ink-750 bg-ink-900">
        <div aria-hidden data-part="band" className="hatch h-[5px] [--hatch:#c6c6c6]" />
        <div className="grid h-[43px] grid-cols-[minmax(max-content,1fr)_auto_minmax(max-content,1fr)] items-center">
          <div className="flex items-baseline gap-3 ps-4 text-sm">
            <span className="font-semibold text-mist-100">{en.safety.name}</span>
            <span className="hidden text-mist-400 sm:inline">{institution}</span>
          </div>
          <Stop targets={targets} send={send} />
          <div className="truncate pe-4 text-end text-xs text-mist-400">
            <span className="hidden md:inline">{person}</span>
          </div>
        </div>
      </header>
      <div className="grid min-h-[calc(100dvh-48px)] grid-cols-1 lg:grid-cols-[216px_minmax(0,1fr)]">
        <Pages items={items} />
        <div className="min-w-0 px-4 pb-12 pt-5 sm:px-6 lg:px-8 lg:pt-6">{children}</div>
      </div>
    </div>
  );
}
