// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';
import { cx } from '../ui/primitives';
import { moneyText, share, units } from './format';
import { NotKnown } from './NotKnown';

export type LimitRow = {
  id: string;
  label: string;
  used: bigint | number | null;
  add?: bigint | number;
  limit: bigint | number | null;
  note?: string;
};

function Row({ row, currency }: { row: LimitRow; currency: string }) {
  const used = units(row.used);
  const limit = units(row.limit);
  const add = units(row.add ?? 0n);
  const left = used === null || limit === null || add === null ? null : limit - used - add;
  const text = (n: bigint) => moneyText({ minor: n, currency });
  const over = left !== null && left < 0n;
  const known = left !== null && limit !== null && text(limit) !== null;
  return (
    <li>
      <div className="flex flex-wrap items-baseline justify-between gap-x-3 text-sm">
        <span className="text-mist-300">{row.label}</span>
        {known ? (
          <span className={cx('tnum text-xs', over ? 'text-rose-300' : 'text-mist-400')}>
            {over ? en.signs.over(text(-left) ?? '') : en.signs.left(text(left) ?? '', text(limit) ?? '')}
          </span>
        ) : (
          <NotKnown className="text-xs" />
        )}
      </div>
      {known && (
        <div aria-hidden className="mt-1.5 flex h-2 gap-[2px] bg-ink-750">
          <span className="bg-mist-500" style={{ width: `${share(used ?? 0n, limit)}%` }} />
          {(add ?? 0n) > 0n && (
            <span
              className={cx('rounded-r-[4px]', over ? 'bg-rose-500' : 'bg-accent')}
              style={{ width: `${Math.max(1, Math.min(100 - share(used ?? 0n, limit), share(add ?? 0n, limit)))}%` }}
            />
          )}
        </div>
      )}
      {row.note && <div className="mt-1 text-[11px] text-mist-400">{row.note}</div>}
    </li>
  );
}

/** Limits one under the other: what is left, or by how much a payment goes above. */
export function LimitRows({ rows, currency }: { rows: LimitRow[]; currency: string }) {
  return (
    <ul className="space-y-4">
      {rows.map((row) => (
        <Row key={row.id} row={row} currency={currency} />
      ))}
    </ul>
  );
}
