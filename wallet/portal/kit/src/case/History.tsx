// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import type { ReactNode } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

export type HistoryEntry = {
  at: string;
  who: 'customer' | 'team' | 'staff' | 'system' | 'outside';
  name?: string;
  title: ReactNode;
  detail?: ReactNode;
};
const WHO: Record<HistoryEntry['who'], { label: string; mark: string }> = {
  customer: { label: en.case.who.customer, mark: 'rounded-full bg-mist-200' },
  team: { label: en.case.who.team, mark: 'rounded-full bg-mist-200' },
  staff: { label: en.case.who.staff, mark: 'bg-accent' },
  system: { label: en.case.who.system, mark: 'border border-mist-500 bg-ink-900' },
  outside: { label: en.case.who.outside, mark: 'rotate-45 bg-mist-500' },
};

/** Who did what, newest first. The mark says who: circle customer or user of a company, square staff, hollow system, diamond outside. */
export function History({ entries }: { entries: HistoryEntry[] }) {
  return (
    <ol className="relative">
      {entries.map((e, i) => (
        <li key={`${e.at}-${e.who}-${e.name}`} className="relative flex gap-3 pb-5 last:pb-0">
          {i < entries.length - 1 && (
            <span aria-hidden className="absolute bottom-0 start-[4.5px] top-4 w-px bg-ink-700" />
          )}
          <span aria-hidden className={cx('relative z-10 mt-[5px] size-[10px] shrink-0', WHO[e.who].mark)} />
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-baseline gap-x-3 text-sm">
              <span className="text-mist-100">{e.title}</span>
              <span className="tnum ms-auto text-xs text-mist-500">{e.at}</span>
            </div>
            <div className="mt-0.5 text-xs leading-[18px] text-mist-400">
              {WHO[e.who].label}
              {e.name && ` · ${e.name}`}
              {e.detail && <> · {e.detail}</>}
            </div>
          </div>
        </li>
      ))}
    </ol>
  );
}
