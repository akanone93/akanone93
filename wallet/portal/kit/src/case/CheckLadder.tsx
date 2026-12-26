// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { AlertTriangle, Check as CheckIcon, Minus, X } from 'lucide-react';
import type { ReactNode } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

export type Rung = { label: string; state: 'passed' | 'look' | 'stopped' | 'not_run'; detail?: ReactNode };

const SIGN = {
  passed: <CheckIcon size={15} className="text-emerald-400" />,
  stopped: <X size={15} className="text-rose-500" />,
  look: <AlertTriangle size={15} className="text-amber-400" />,
  not_run: <Minus size={15} className="text-ink-500" />,
};

/** The checks in the order they ran. One that stopped the payment stands out, and later ones never ran. `look` stops nothing: a person has to judge it. */
export function CheckLadder({ rungs }: { rungs: Rung[] }) {
  return (
    <ol className="bg-ink-850">
      {rungs.map((r) => (
        <li
          key={r.label}
          className={cx(
            'flex items-start gap-3 border-t border-ink-750 px-4 py-2.5 first:border-t-0',
            r.state === 'stopped' && 'border-s-[3px] border-s-rose-500 bg-ink-800',
            r.state === 'look' && 'border-s-[3px] border-s-amber-400 bg-ink-800',
          )}
        >
          <span aria-hidden className="mt-0.5 shrink-0">
            {SIGN[r.state]}
          </span>
          <span className="min-w-0 flex-1">
            <span className={cx('block text-sm', r.state === 'not_run' ? 'text-mist-500' : 'text-mist-100')}>
              {r.label}
            </span>
            {r.detail && <span className="mt-0.5 block text-xs leading-[18px] text-mist-400">{r.detail}</span>}
          </span>
          <span
            className={cx(
              'shrink-0 text-xs',
              r.state === 'look' || r.state === 'stopped' ? 'text-mist-300' : 'text-mist-500',
            )}
          >
            {en.case.rung[r.state]}
          </span>
        </li>
      ))}
    </ol>
  );
}
