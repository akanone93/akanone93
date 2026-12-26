// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { cx } from '../ui/primitives';

export type TrackStep = { key: string; label: string; at?: string; state: 'done' | 'now' | 'next' | 'bad' };

/** The road of one thing through its states: passed, present and expected, with times. */
export function StateTrack({ steps, label }: { steps: TrackStep[]; label: string }) {
  return (
    <ol aria-label={label} className="flex flex-col sm:flex-row">
      {steps.map((s, i) => {
        const last = i === steps.length - 1;
        const passed = s.state === 'done';
        return (
          <li
            key={s.key}
            aria-current={s.state === 'now' ? 'step' : undefined}
            className={cx('relative flex min-w-0 gap-3 pb-4 sm:block sm:pb-0', !last && 'sm:flex-1')}
          >
            {!last && (
              <span
                aria-hidden
                className={cx(
                  'absolute start-[5px] top-3 h-full w-px sm:start-3 sm:top-[5.5px] sm:h-px sm:w-full',
                  passed ? 'bg-mist-500' : 'border-s border-dashed border-ink-500 sm:border-s-0 sm:border-t',
                )}
              />
            )}
            <span
              aria-hidden
              className={cx(
                'relative z-10 mt-0.5 block size-[11px] shrink-0 sm:mt-0',
                s.state === 'done' && 'bg-mist-400',
                s.state === 'now' && 'bg-accent shadow-[0_0_0_4px_rgba(69,137,255,0.35)]',
                s.state === 'next' && 'border border-ink-500 bg-ink-900',
                s.state === 'bad' && 'rotate-45 bg-rose-500',
              )}
            />
            <span className="block min-w-0 pe-4 sm:mt-2.5">
              <span
                className={cx(
                  'block text-sm',
                  s.state === 'next' ? 'text-mist-500' : s.state === 'bad' ? 'text-rose-200' : 'text-mist-100',
                )}
              >
                {s.label}
              </span>
              {s.at && <span className="tnum block text-xs text-mist-400">{s.at}</span>}
            </span>
          </li>
        );
      })}
    </ol>
  );
}
