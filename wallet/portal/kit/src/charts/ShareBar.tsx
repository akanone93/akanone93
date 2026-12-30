// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { cx, SERIES } from '../ui/primitives';
import { percent } from './percent';
import { SeriesMark } from './SeriesMark';

/** Order in which series may touch each other. A series keeps its colour; only neighbours change. */
export const TOUCH_ORDER = [0, 2, 1, 3] as const;

/** One total divided among up to four series: a single bar, and a line of words for each part. */
export function ShareBar({
  parts,
  label,
  format,
}: {
  parts: { n: number; label: string; value: bigint; note?: string }[];
  label: string;
  format: (v: bigint) => string;
}) {
  const total = parts.reduce((a, p) => a + p.value, 0n);
  const drawn = TOUCH_ORDER.map((i) => parts.find((p) => p.n === i)).filter(
    (p): p is (typeof parts)[number] => !!p && p.value > 0n,
  );
  return (
    <figure aria-label={label}>
      <div className="ltr flex h-3 gap-[2px]">
        {drawn.map((p, i) => (
          <span
            key={p.n}
            className={cx(i === drawn.length - 1 && 'rounded-r-[4px]')}
            style={{ width: `${percent(p.value, total)}%`, background: SERIES[p.n] }}
          />
        ))}
      </div>
      <ul className="mt-3 divide-y divide-ink-750">
        {parts.map((p) => (
          <li key={p.n} className="flex items-center gap-2.5 py-2 text-sm">
            <SeriesMark n={p.n} />
            <span className="min-w-0 flex-1 truncate text-mist-200">
              {p.label}
              {p.note && <span className="ms-2 text-xs text-mist-500">{p.note}</span>}
            </span>
            <span className="tnum text-mist-100">{format(p.value)}</span>
            <span className="tnum w-11 text-end text-xs text-mist-400">{percent(p.value, total).toFixed(1)}%</span>
          </li>
        ))}
      </ul>
    </figure>
  );
}
