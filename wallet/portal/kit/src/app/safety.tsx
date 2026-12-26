// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The frame of the safety console: its own name and band, and Stop on every page. */
import { Dialog } from '@base-ui/react/dialog';
import { type ReactNode, useRef, useState } from 'react';
import type { Send } from '../act/once';
import { useOnce } from '../act/useOnce';
import { en } from '../messages/en';
import { Button } from '../ui/primitives';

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
      <Dialog.Trigger className="min-h-10 bg-rose-500 px-4 text-sm font-semibold text-ink-900">
        {en.safety.stop}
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

export function SafetyFrame({
  targets,
  send,
  children,
}: {
  targets: readonly Stoppable[];
  send: Send<StopRequest>;
  children: ReactNode;
}) {
  return (
    <div data-part="safety">
      <div aria-hidden data-part="band" className="hatch h-2 bg-ink-750" />
      <div className="flex h-12 items-center justify-between border-b border-ink-750 px-4">
        <span className="text-base font-semibold text-mist-100">{en.safety.name}</span>
        <Stop targets={targets} send={send} />
      </div>
      {children}
    </div>
  );
}
