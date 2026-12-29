// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';
import { cx } from '../ui/primitives';
import { percent } from './percent';

/** The last hours in a table cell: a line without axis, its last value marked. The number stands beside it. */
export function Spark({ values, label, bad }: { values: number[]; label: string; bad?: boolean }) {
  const max = Math.max(...values);
  const min = Math.min(...values);
  const p = values.map(
    (v, i) => `${2 + (i / (values.length - 1)) * 72},${18 - ((v - min) / Math.max(1e-9, max - min)) * 14}`,
  );
  const [lx = '0', ly = '0'] = (p.at(-1) ?? '').split(',');
  return (
    <svg width={80} height={22} role="img" aria-label={label} className="shrink-0">
      <polyline points={p.join(' ')} fill="none" stroke="#8d8d8d" strokeWidth={1.5} strokeLinejoin="round" />
      {bad ? (
        <path d={`M${lx},${+ly - 4}l4,4l-4,4l-4,-4Z`} fill="#fa4d56" />
      ) : (
        <circle cx={lx} cy={ly} r={2.5} fill="#4589ff" />
      )}
    </svg>
  );
}

/** Sixty thin columns for sixty minutes. The last one is brighter: it is still filling. */
export function MinuteStrip({ values, label, height = 40 }: { values: number[]; label: string; height?: number }) {
  const max = Math.max(1, ...values);
  return (
    <div
      role="img"
      aria-label={en.charts.minutes(label, Math.min(...values), max, values.at(-1) ?? 0)}
      className="flex items-end gap-[2px]"
      style={{ height }}
    >
      {values.map((v, i) => (
        <span
          // biome-ignore lint/suspicious/noArrayIndexKey: the place is the minute
          key={i}
          className={cx('min-w-0 flex-1', i === values.length - 1 ? 'bg-white' : 'bg-accent')}
          style={{
            height: `${Math.max(2, (v / max) * 100)}%`,
            opacity: i === values.length - 1 ? 1 : 0.45 + 0.4 * (i / values.length),
          }}
        />
      ))}
    </div>
  );
}

/** How much of a cap is used, for a table cell: the share in words, a thin bar, a sign from 80 percent on. */
export function CapBar({ used, cap, label }: { used: bigint; cap: bigint; label: string }) {
  const p = cap > 0n ? Math.min(100, percent(used, cap)) / 100 : 1;
  return (
    <span className="inline-flex items-center justify-end gap-2.5" title={label}>
      <span className="tnum text-sm text-mist-200">{Math.round(p * 100)}%</span>
      <span className="flex h-1.5 w-14 bg-ink-750" aria-hidden>
        <span
          className={cx('rounded-r-[4px]', p >= 0.8 ? 'bg-amber-400' : 'bg-accent')}
          style={{ width: `${p * 100}%` }}
        />
      </span>
    </span>
  );
}
