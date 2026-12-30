// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { ArrowRight } from 'lucide-react';
import type { ReactNode } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

export type DiffRow = { label: string; before?: ReactNode; after?: ReactNode; note?: ReactNode };

function DiffCards({ rows }: { rows: DiffRow[] }) {
  return (
    <ul className="divide-y divide-ink-750 md:hidden">
      {rows.map((r) => (
        <li key={r.label} className="px-4 py-3 text-sm">
          <div className="text-mist-300">{r.label}</div>
          {r.note && <div className="text-xs text-mist-500">{r.note}</div>}
          <div className="tnum mt-1 flex flex-wrap items-center gap-x-2 text-mist-100">
            <span
              className={cx(
                r.before === undefined ? 'text-mist-500' : 'text-mist-400',
                r.before !== undefined && r.after !== undefined && 'line-through decoration-ink-500',
              )}
            >
              {r.before ?? en.case.notSet}
            </span>
            <ArrowRight size={14} aria-hidden className="text-accent" />
            {r.after ?? <span className="text-mist-400">{en.case.removed}</span>}
          </div>
        </li>
      ))}
    </ul>
  );
}

function DiffTable({ rows, caption }: { rows: DiffRow[]; caption: string }) {
  return (
    <table className="hidden w-full border-collapse text-start text-sm md:table">
      <caption className="sr-only">{caption}</caption>
      <thead className="bg-ink-750 text-xs text-mist-300">
        <tr>
          <th scope="col" className="h-10 w-[34%] px-4 text-start font-normal">
            {en.case.what}
          </th>
          <th scope="col" className="h-10 w-[30%] px-4 text-start font-normal">
            {en.case.now}
          </th>
          <th scope="col" className="h-10 px-4 text-start font-normal">
            {en.case.after}
          </th>
        </tr>
      </thead>
      <tbody>
        {rows.map((r) => (
          <tr key={r.label} className="border-t border-ink-750 align-top first:border-t-0">
            <th scope="row" className="px-4 py-3 text-start font-normal text-mist-300">
              {r.label}
              {r.note && <span className="mt-0.5 block text-xs text-mist-500">{r.note}</span>}
            </th>
            <td className="tnum px-4 py-3 text-mist-400">
              {r.before === undefined ? (
                <span className="text-mist-500">{en.case.notSet}</span>
              ) : (
                <span className={cx(r.after !== undefined && 'decoration-ink-500 line-through')}>{r.before}</span>
              )}
            </td>
            <td className="tnum px-4 py-3 text-mist-100">
              <span className="flex items-start gap-2">
                <ArrowRight size={14} aria-hidden className="mt-[3px] shrink-0 text-accent" />
                {r.after === undefined ? (
                  <span className="text-mist-400">{en.case.removed}</span>
                ) : (
                  <span>{r.after}</span>
                )}
              </span>
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/** Before and after, line by line. Only what changes is shown; the rest is counted. */
export function Diff({ rows, same, caption }: { rows: DiffRow[]; same?: number; caption: string }) {
  return (
    <div className="bg-ink-850">
      <DiffCards rows={rows} />
      <DiffTable rows={rows} caption={caption} />
      {same !== undefined && (
        <div className="border-t border-ink-750 px-4 py-2.5 text-xs text-mist-500">{en.sign.unchanged(same)}</div>
      )}
    </div>
  );
}
