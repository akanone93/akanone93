// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { AlertTriangle, CheckCircle2, CircleDashed, Minus } from 'lucide-react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

export type Proof = {
  key: string;
  label: string;
  by: string;
  at?: string;
  state: 'proven' | 'expected' | 'broken' | 'none';
  note?: string;
  onOpen?: () => void;
};

const SIGN = {
  proven: <CheckCircle2 size={14} className="text-emerald-400" />,
  expected: <CircleDashed size={14} className="text-mist-400" />,
  broken: <AlertTriangle size={14} className="text-rose-500" />,
  none: <Minus size={14} className="text-mist-500" />,
};

/** The signatures behind one movement, in the order in which they are made. Each one opens what was signed. */
export function ProofStrip({ proofs, label = en.proof.strip }: { proofs: Proof[]; label?: string }) {
  return (
    <section aria-label={label} className="bg-ink-850">
      <div className="horizon" aria-hidden>
        {proofs.map((p) => (
          <span key={p.key} data-state={p.state} />
        ))}
      </div>
      <ol className="grid grid-cols-1 md:auto-cols-fr md:grid-flow-col md:grid-cols-none">
        {proofs.map((p) => (
          <li key={p.key} className="border-t border-ink-750 first:border-t-0 md:border-t-0">
            <button
              type="button"
              onClick={p.onOpen}
              disabled={!p.onOpen}
              className="flex h-full w-full cursor-pointer items-start gap-2 px-4 py-3 text-start outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white disabled:cursor-default disabled:hover:bg-transparent"
            >
              <span className="mt-0.5 shrink-0" aria-hidden>
                {SIGN[p.state]}
              </span>
              <span className="min-w-0">
                <span className={cx('block text-sm', p.state === 'none' ? 'text-mist-400' : 'text-mist-100')}>
                  {p.label}
                </span>
                <span className="block text-xs leading-[18px] text-mist-400">{p.by}</span>
                <span
                  className={cx(
                    'tnum block text-[11px] leading-4',
                    p.state === 'broken' ? 'text-rose-300' : 'text-mist-500',
                  )}
                >
                  {en.proof.word[p.state]}
                  {p.at && ` · ${p.at}`}
                  {p.note && ` · ${p.note}`}
                </span>
              </span>
            </button>
          </li>
        ))}
      </ol>
    </section>
  );
}
