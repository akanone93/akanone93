// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/a11y/noStaticElementInteractions: hovering only repeats what the table says
// biome-ignore-all lint/suspicious/noArrayIndexKey: the place is the time
import { useState } from 'react';
import { en } from '../messages/en';
import { niceTicks } from '../ui/charts';
import { useWidth } from './useWidth';
import { Values } from './Values';

export type BandPoint = { label: string; value: number | null; low: number; high: number };

function Grid({ ticks, left, right, y }: { ticks: number[]; left: number; right: number; y: (v: number) => number }) {
  return (
    <>
      {ticks.map((t) => (
        <g key={t}>
          <line x1={left} x2={right} y1={y(t)} y2={y(t)} stroke="#393939" />
          <text x={left - 8} y={y(t)} dy="0.32em" textAnchor="end" className="fill-mist-400 text-[11px]">
            {t}
          </text>
        </g>
      ))}
    </>
  );
}

function Peak({
  out,
  x,
  y,
  width,
  unit,
}: {
  out: { p: BandPoint; i: number }[];
  x: (i: number) => number;
  y: (v: number) => number;
  width: number;
  unit: string;
}) {
  const m = out.reduce((a, b) => ((b.p.value ?? 0) > (a.p.value ?? 0) ? b : a));
  return (
    <text
      x={Math.min(width - 40, Math.max(40, x(m.i)))}
      y={y(m.p.value ?? 0) - 10}
      textAnchor="middle"
      className="fill-mist-100 text-[11px]"
    >
      {en.charts.peak(`${m.p.value}${unit}`, m.p.label)}
    </text>
  );
}

function Hover({ point: h, left, unit }: { point: BandPoint; left: number; unit: string }) {
  return (
    <div
      className="pointer-events-none absolute top-0 z-10 w-44 bg-ink-700 p-3 text-xs shadow-[0_4px_12px_rgba(0,0,0,0.5)]"
      style={{ left }}
    >
      <div className="mb-1 font-semibold text-mist-100">{h.label}</div>
      <div className="tnum text-mist-200">
        {en.charts.measuredAt(h.value === null ? en.signs.notKnown : `${h.value}${unit}`)}
      </div>
      <div className="tnum text-mist-400">{en.charts.normal(h.low, `${h.high}${unit}`)}</div>
    </div>
  );
}

function Legend() {
  return (
    <figcaption className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-mist-400">
      <span className="flex items-center gap-1.5">
        <span className="h-[2px] w-3 bg-accent" /> {en.charts.measured}
      </span>
      <span className="flex items-center gap-1.5">
        <span className="h-2.5 w-3 bg-white/10" /> {en.charts.usual}
      </span>
      <span className="flex items-center gap-1.5">
        <span className="size-[7px] rotate-45 bg-rose-500" /> {en.charts.outside}
      </span>
    </figcaption>
  );
}

/** A measured line over the range that is normal for this hour. Points outside carry a diamond and their value. */
export function BandChart({
  points,
  title,
  unit = '',
  height = 180,
}: {
  points: BandPoint[];
  title: string;
  unit?: string;
  height?: number;
}) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const pad = { top: 18, bottom: 22, left: 34, right: 10 };
  const ticks = niceTicks(Math.max(1, ...points.map((p) => Math.max(p.high, p.value ?? 0))));
  const ymax = ticks.at(-1) ?? 1;
  const x = (i: number) => pad.left + (i / Math.max(1, points.length - 1)) * Math.max(0, w - pad.left - pad.right);
  const y = (v: number) => pad.top + (height - pad.top - pad.bottom) * (1 - v / ymax);
  const line = points
    .map((p, i) => (p.value == null ? '' : `${i && points[i - 1]?.value != null ? 'L' : 'M'}${x(i)},${y(p.value)}`))
    .join('');
  const band = `M${points.map((p, i) => `${x(i)},${y(p.high)}`).join('L')}L${points
    .map((_, i) => points.length - 1 - i)
    .map((i) => `${x(i)},${y(points[i]?.low ?? 0)}`)
    .join('L')}Z`;
  const out = points
    .map((p, i) => ({ p, i }))
    .filter(({ p }) => p.value != null && (p.value > p.high || p.value < p.low));
  const every = Math.max(1, Math.ceil(points.length / Math.max(2, Math.floor(w / 80))));
  const h = hover != null ? points[hover] : null;
  return (
    <figure>
      <div ref={ref} className="relative min-w-0 overflow-hidden" onMouseLeave={() => setHover(null)}>
        {w > 0 && (
          <svg
            width={w}
            height={height}
            role="img"
            aria-label={en.charts.band(title, out.length, `${Math.max(0, ...out.map((o) => o.p.value ?? 0))}${unit}`)}
            onMouseMove={(e) => {
              const left = e.clientX - e.currentTarget.getBoundingClientRect().left - pad.left;
              const at = Math.round((left / Math.max(1, w - pad.left - pad.right)) * (points.length - 1));
              setHover(Math.min(points.length - 1, Math.max(0, at)));
            }}
          >
            <Grid ticks={ticks} left={pad.left} right={w - pad.right} y={y} />
            <path d={band} fill="#ffffff" opacity={0.07} />
            <path d={line} fill="none" stroke="#4589ff" strokeWidth={2} strokeLinejoin="round" />
            {hover != null && (
              <line x1={x(hover)} x2={x(hover)} y1={pad.top} y2={height - pad.bottom} stroke="#8d8d8d" />
            )}
            {out.map(({ p, i }) => (
              <path
                key={p.label}
                d={`M${x(i)},${y(p.value ?? 0) - 6}l6,6l-6,6l-6,-6Z`}
                fill="#fa4d56"
                stroke="#262626"
                strokeWidth={2}
              />
            ))}
            {out.length > 0 && <Peak out={out} x={x} y={y} width={w} unit={unit} />}
            {points.map((p, i) =>
              i % every === 0 ? (
                <text
                  key={p.label + i}
                  x={x(i)}
                  y={height - 6}
                  textAnchor="middle"
                  className="fill-mist-400 text-[11px]"
                >
                  {p.label}
                </text>
              ) : null,
            )}
          </svg>
        )}
        {h && hover != null && (
          <Hover point={h} left={Math.min(Math.max(0, x(hover) + 10), Math.max(0, w - 176))} unit={unit} />
        )}
      </div>
      <Legend />
      <Values
        title={title}
        rows={points.map(
          (p) =>
            [
              p.label,
              en.charts.point(p.value === null ? en.signs.notKnown : `${p.value}${unit}`, p.low, p.high),
            ] as const,
        )}
      />
    </figure>
  );
}
