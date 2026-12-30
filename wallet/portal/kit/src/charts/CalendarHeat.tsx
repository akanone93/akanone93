// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/suspicious/noArrayIndexKey: the place is the week
// biome-ignore-all lint/complexity/useMathMinMax: Math takes no bigint
import { en } from '../messages/en';
import { shade } from '../ui/charts';
import { Tip } from '../ui/kit';
import { cx } from '../ui/primitives';
import { percent } from './percent';
import { Values } from './Values';

type Day = { date: string; row: number; week: number; value: bigint | null; note?: string };

const told = (d: Day, format: (v: bigint) => string) => (d.value === null ? en.charts.closed : format(d.value));

function range(days: Day[]) {
  // Shades run from the smallest to the largest day, and the legend names both.
  const seen = days.flatMap((d) => (d.value === null ? [] : [d.value]));
  const min = seen.reduce((a, b) => (b < a ? b : a), seen[0] ?? 0n);
  const max = seen.reduce((a, b) => (b > a ? b : a), seen[0] ?? 0n);
  const at01 = (v: bigint) => (max > min ? 0.06 + (0.94 * percent(v - min, max - min)) / 100 : 1);
  return { min, max, at01 };
}

function Cell({ day: d, at01, format }: { day: Day; at01: (v: bigint) => number; format: (v: bigint) => string }) {
  return (
    <Tip side="top" content={`${d.date}: ${told(d, format)}${d.note ? `, ${d.note}` : ''}`}>
      <button
        type="button"
        aria-label={`${d.date}: ${told(d, format)}`}
        className={cx(
          'relative h-6 outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
          d.value == null && 'hatch bg-ink-800 [--hatch:#474747]',
        )}
        style={d.value == null ? undefined : { background: shade(at01(d.value)) }}
      >
        {d.note && <span aria-hidden className="absolute end-[3px] top-[3px] size-[4px] rotate-45 bg-white" />}
      </button>
    </Tip>
  );
}

function Legend({ from, to }: { from: string; to: string }) {
  return (
    <figcaption className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-[11px] text-mist-400">
      <span className="tnum flex items-center gap-2">
        {from}{' '}
        <span className="h-2 w-20" style={{ background: `linear-gradient(90deg, ${shade(0.06)}, ${shade(1)})` }} /> {to}
      </span>
      <span className="flex items-center gap-1.5">
        <span className="hatch size-2.5 bg-ink-800 [--hatch:#474747]" /> {en.charts.closed}
      </span>
      <span className="flex items-center gap-1.5">
        <span className="size-[5px] rotate-45 bg-white" /> {en.charts.hasNote}
      </span>
    </figcaption>
  );
}

/** One cell per day, one column per week: shows salary days, weekends and holidays at a glance. */
export function CalendarHeat({
  days,
  rowLabels,
  label,
  format,
}: {
  days: Day[];
  rowLabels: string[];
  label: string;
  format: (v: bigint) => string;
}) {
  const { min, max, at01 } = range(days);
  const weeks = Math.max(...days.map((d) => d.week)) + 1;
  const at = new Map(days.map((d) => [`${d.row}-${d.week}`, d]));
  return (
    <figure aria-label={label}>
      <div className="grid gap-[2px]" style={{ gridTemplateColumns: `36px repeat(${weeks}, minmax(0, 1fr))` }}>
        {rowLabels.map((r, row) => (
          <div key={r} className="contents">
            <span className="flex items-center text-[10px] text-mist-500">{r}</span>
            {Array.from({ length: weeks }, (_, week) => {
              const d = at.get(`${row}-${week}`);
              return d ? <Cell key={week} day={d} at01={at01} format={format} /> : <span key={week} />;
            })}
          </div>
        ))}
      </div>
      <Legend from={format(min)} to={format(max)} />
      <Values title={label} rows={days.map((d) => [d.date, told(d, format)] as const)} />
    </figure>
  );
}
