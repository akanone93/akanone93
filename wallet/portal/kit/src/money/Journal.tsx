// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { AlertTriangle, CheckCircle2 } from 'lucide-react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';
import { Amount } from './Amount';
import { units } from './format';

export type JournalLine = {
  id: string;
  account: string;
  name: string;
  owner?: string;
  minor: bigint | number | string;
  note?: string;
};

function sum(lines: JournalLine[]): bigint | null {
  let total = 0n;
  for (const line of lines) {
    const n = units(line.minor);
    if (n === null) return null;
    total += n;
  }
  return total;
}

function Side({ title, lines, currency }: { title: string; lines: JournalLine[]; currency: string }) {
  const t = en.signs;
  const total = sum(lines);
  return (
    <div className="flex min-w-0 flex-col bg-ink-850">
      <div className="flex h-10 items-center justify-between bg-ink-750 px-4 text-sm font-semibold text-mist-100">
        {title}
        <span className="text-xs font-normal text-mist-300">{t.lines(lines.length)}</span>
      </div>
      <ul className="flex-1 divide-y divide-ink-750">
        {lines.map((l) => (
          <li key={l.id} className="flex flex-wrap items-start gap-x-3 px-4 py-2.5">
            <span className="mt-px font-mono text-xs leading-5 text-mist-400">{l.account}</span>
            <span className="min-w-0 flex-1">
              <span className="block text-sm leading-5 text-mist-200">{l.name}</span>
              {(l.owner || l.note) && (
                <span className="block text-[11px] text-mist-400">{[l.owner, l.note].filter(Boolean).join(' · ')}</span>
              )}
            </span>
            <Amount money={{ minor: l.minor, currency }} className="ms-auto" />
          </li>
        ))}
      </ul>
      <div className="flex items-baseline justify-between border-t border-ink-600 px-4 py-3">
        <span className="text-xs text-mist-400">{t.total}</span>
        <Amount money={total === null ? null : { minor: total, currency }} className="font-medium" />
      </div>
    </div>
  );
}

/** One journal. The line of light under the totals appears only when both sides are known and equal. */
export function Journal({
  debit,
  credit,
  currency,
}: {
  debit: JournalLine[];
  credit: JournalLine[];
  currency: string;
}) {
  const t = en.signs;
  const d = sum(debit);
  const c = sum(credit);
  const known = d !== null && c !== null && debit.length > 0 && credit.length > 0;
  const equal = known && d === c;
  const sentence = !known ? t.notChecked : equal ? t.equal : t.notEqual;
  return (
    <figure aria-label={t.journal(currency, sentence)}>
      <div className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-2">
        <Side title={t.debit} lines={debit} currency={currency} />
        <Side title={t.credit} lines={credit} currency={currency} />
      </div>
      <div className="horizon">
        <span data-state={equal ? 'proven' : known ? 'broken' : 'expected'} />
      </div>
      <figcaption
        className={cx(
          'flex items-center gap-2 bg-ink-850 px-4 py-2.5 text-xs',
          equal ? 'text-mist-400' : 'text-rose-200',
        )}
      >
        {equal ? (
          <CheckCircle2 size={14} className="text-emerald-400" aria-hidden />
        ) : (
          <AlertTriangle size={14} className="text-rose-500" aria-hidden />
        )}
        {sentence}
      </figcaption>
    </figure>
  );
}
