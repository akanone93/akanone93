// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Charts, drawn by hand in SVG and HTML: no chart library. One axis, thin marks, 2px gaps,
 * 4px rounded data ends, a legend for two or more series, a hover tooltip, and a hidden table.
 */
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Tip } from './kit';
import { cx } from './primitives';

export type Series = { key: string; label: string; short?: string; color: string };

function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [w, setW] = useState(0);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setW(Math.round(e.contentRect.width)));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, w] as const;
}

/** Three or four round steps from zero to a little above the maximum. */
export function niceTicks(max: number): number[] {
  const raw = max / 3;
  const mag = 10 ** Math.floor(Math.log10(Math.max(raw, 1)));
  const step = [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? mag * 10;
  const top = Math.max(step, Math.ceil(max / step) * step);
  const out: number[] = [];
  for (let v = 0; v <= top + 1e-9; v += step) out.push(v);
  return out;
}

/** A column with only its top corners rounded: square at the baseline. */
function topRounded(x: number, y: number, w: number, h: number, r: number) {
  const rr = Math.min(r, w / 2, h);
  return `M${x},${y + h}V${y + rr}Q${x},${y} ${x + rr},${y}H${x + w - rr}Q${x + w},${y} ${x + w},${y + rr}V${y + h}Z`;
}

export function Legend({ series }: { series: Series[] }) {
  return (
    <div className="mb-3 flex flex-wrap gap-x-4 gap-y-1" aria-label="Legend">
      {series.map((s) => (
        <span key={s.key} className="flex items-center gap-1.5 text-xs text-mist-300">
          <span className="size-2.5 rounded-[2px]" style={{ background: s.color }} />
          {s.label}
        </span>
      ))}
    </div>
  );
}

export type ColumnPoint = { label: string; longLabel?: string; values: Record<string, number> };

/** Stacked columns over time: one slot per point, series stacked in their fixed order. */
export function ColumnChart({ points, series, height = 230, title, emptyText = 'Nothing in this window.' }: { points: ColumnPoint[]; series: Series[]; height?: number; title: string; emptyText?: string }) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const H = height;
  const pad = { top: 10, bottom: 24, left: 34, right: 4 };
  const plotH = H - pad.top - pad.bottom;
  const total = (p: ColumnPoint) => series.reduce((a, s) => a + (p.values[s.key] ?? 0), 0);
  const max = Math.max(1, ...points.map(total));
  const ticks = niceTicks(max);
  const ymax = ticks[ticks.length - 1];
  const plotW = Math.max(0, w - pad.left - pad.right);
  const slot = points.length ? plotW / points.length : 0;
  const bw = Math.max(2, Math.min(24, slot * 0.7));
  const y = (v: number) => pad.top + plotH * (1 - v / ymax);
  const used = series.filter((s) => points.some((p) => (p.values[s.key] ?? 0) > 0));
  const empty = points.every((p) => total(p) === 0);
  const labelEvery = Math.max(1, Math.ceil(points.length / Math.max(2, Math.floor(plotW / 70))));
  const h = hover != null ? points[hover] : null;

  return (
    <div>
      {series.length > 1 && <Legend series={used.length ? used : series} />}
      <div ref={ref} className="relative" onMouseLeave={() => setHover(null)}>
        {w > 0 && (
          <svg width={w} height={H} role="img" aria-label={`${title}, ${points.reduce((a, p) => a + total(p), 0)} in total`}>
            {ticks.map((t) => (
              <g key={t}>
                <line x1={pad.left} x2={w - pad.right} y1={y(t)} y2={y(t)} stroke="#393939" strokeWidth={1} />
                <text x={pad.left - 8} y={y(t)} dy="0.32em" textAnchor="end" className="fill-mist-400 text-[11px]" style={{ fontVariantNumeric: 'tabular-nums' }}>
                  {t}
                </text>
              </g>
            ))}
            {hover != null && <rect x={pad.left + hover * slot} y={pad.top} width={slot} height={plotH} fill="#ffffff" opacity={0.05} />}
            {points.map((p, i) => {
              const x = pad.left + i * slot + (slot - bw) / 2;
              let cum = 0;
              const segs = series.map((s) => ({ s, c: p.values[s.key] ?? 0 })).filter((x) => x.c > 0);
              return (
                <g key={p.label + i} opacity={hover == null || hover === i ? 1 : 0.45}>
                  {segs.map(({ s, c }, j) => {
                    const y0 = y(cum);
                    cum += c;
                    const y1 = y(cum);
                    const gap = j > 0 ? 2 : 0;
                    const hh = Math.max(1, y0 - y1 - gap);
                    return j === segs.length - 1 ? <path key={s.key} d={topRounded(x, y1, bw, hh, 4)} fill={s.color} /> : <rect key={s.key} x={x} y={y1} width={bw} height={hh} fill={s.color} />;
                  })}
                </g>
              );
            })}
            <line x1={pad.left} x2={w - pad.right} y1={y(0)} y2={y(0)} stroke="#6f6f6f" strokeWidth={1} />
            {points.map((p, i) =>
              i % labelEvery === 0 ? (
                <text key={p.label + i} x={pad.left + i * slot + slot / 2} y={H - 6} textAnchor="middle" className="fill-mist-400 text-[11px]">
                  {p.label}
                </text>
              ) : null,
            )}
            {points.map((p, i) => (
              <rect key={'hit' + p.label + i} x={pad.left + i * slot} y={pad.top} width={slot} height={plotH} fill="transparent" onMouseEnter={() => setHover(i)} onClick={() => setHover(i)} />
            ))}
          </svg>
        )}
        {empty && w > 0 && <div className="pointer-events-none absolute inset-0 flex items-center justify-center pb-6 text-sm text-mist-400">{emptyText}</div>}
        {h && hover != null && (
          <div className="pointer-events-none absolute top-2 z-10 w-52 bg-ink-700 p-3 text-xs shadow-[0_4px_12px_rgba(0,0,0,0.5)]" style={{ left: Math.min(Math.max(0, pad.left + hover * slot + slot / 2 - 104), Math.max(0, w - 208)) }}>
            <div className="mb-2 font-semibold text-mist-100">{h.longLabel ?? h.label}</div>
            {series
              .filter((s) => (h.values[s.key] ?? 0) > 0)
              .map((s) => (
                <div key={s.key} className="flex items-center gap-2 py-0.5 text-mist-200">
                  <span className="size-2 rounded-[2px]" style={{ background: s.color }} />
                  <span className="flex-1">{s.short ?? s.label}</span>
                  <span className="tnum">{h.values[s.key]}</span>
                </div>
              ))}
            <div className="mt-1.5 flex border-t border-ink-600 pt-1.5 text-mist-100">
              <span className="flex-1">Total</span>
              <span className="tnum font-semibold">{total(h)}</span>
            </div>
          </div>
        )}
      </div>
      <div className="sr-only">
        <table>
          <caption>{title}</caption>
          <tbody>
            {points
              .filter((p) => total(p) > 0)
              .map((p, i) => (
                <tr key={p.label + i}>
                  <td>{p.longLabel ?? p.label}</td>
                  <td>{total(p)}</td>
                  <td>{series.filter((s) => p.values[s.key]).map((s) => `${s.short ?? s.label} ${p.values[s.key]}`).join(', ')}</td>
                </tr>
              ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

/** A ranked list: label, count, share, a thin bar in the series colour, one line of detail. Rows open the data behind them. */
export function BarList({ rows, onPick }: { rows: { key: string; label: string; color: string; value: number; detail?: string }[]; onPick?: (key: string) => void }) {
  const total = rows.reduce((a, r) => a + r.value, 0);
  const max = Math.max(1, ...rows.map((r) => r.value));
  return (
    <ul className="space-y-1">
      {rows.map((r) => (
        <li key={r.key}>
          <button type="button" disabled={!r.value || !onPick} onClick={() => onPick?.(r.key)} className="w-full cursor-pointer px-2 py-2 text-left outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:outline-white disabled:cursor-default disabled:hover:bg-transparent">
            <div className="flex items-baseline gap-2 text-sm">
              <span className="size-2.5 shrink-0 self-center rounded-[2px]" style={{ background: r.color }} />
              <span className={cx('flex-1 truncate', r.value ? 'text-mist-100' : 'text-mist-500')}>{r.label}</span>
              <span className="tnum text-mist-100">{r.value}</span>
              <span className="tnum w-10 text-right text-xs text-mist-400">{total ? `${Math.round((r.value / total) * 100)}%` : ''}</span>
            </div>
            <div className="mt-1.5 h-2 bg-ink-750">
              <div className="h-full rounded-r-[4px] transition-[width] duration-500" style={{ width: `${(r.value / max) * 100}%`, background: r.color }} />
            </div>
            {r.detail && <div className="mt-1 text-[11px] text-mist-400">{r.detail}</div>}
          </button>
        </li>
      ))}
    </ul>
  );
}

/** One bar per row, one hue, the value written at the end. For time spent, counts, shares. */
export function Bars({ rows, format = String, empty = 'Nothing recorded yet.' }: { rows: { label: string; value: number; note?: string }[]; format?: (v: number) => string; empty?: string }) {
  const max = Math.max(1, ...rows.map((r) => r.value));
  if (!rows.length) return <p className="py-6 text-sm text-mist-400">{empty}</p>;
  return (
    <div className="flex flex-col gap-2.5">
      {rows.map((r) => (
        <div key={r.label} className="grid grid-cols-[minmax(84px,120px)_1fr_auto] items-center gap-3 text-sm">
          <span className="truncate text-mist-200">{r.label}</span>
          <span className="h-4 bg-ink-800">
            <span className="block h-full rounded-r-[4px] bg-accent" style={{ width: `${Math.max(2, (r.value / max) * 100)}%` }} />
          </span>
          <span className="tnum min-w-[88px] text-right text-mist-300">
            {format(r.value)}
            {r.note && <span className="ml-1 text-xs text-mist-500">{r.note}</span>}
          </span>
        </div>
      ))}
    </div>
  );
}

/** Sequential shade of the accent blue over the card colour: p from 0 to 1. */
export function shade(p: number) {
  return `color-mix(in oklab, #4589ff ${Math.round(14 + p * 76)}%, #262626)`;
}

/** A from-by-to matrix: one cell per pair, shaded by count, the diagonal hatched. Cells open the rows behind them. */
export function Heatmap({
  keys,
  head,
  count,
  tip,
  onPick,
  legend = ['Fewer', 'More'],
}: {
  keys: string[];
  head: (k: string) => ReactNode;
  count: (from: string, to: string) => number;
  tip: (from: string, to: string, n: number) => ReactNode;
  onPick?: (from: string, to: string) => void;
  legend?: [string, string];
}) {
  const max = Math.max(1, ...keys.flatMap((f) => keys.map((t) => (f === t ? 0 : count(f, t)))));
  return (
    <div>
      <div className="grid gap-[2px] text-xs" style={{ gridTemplateColumns: `52px repeat(${keys.length}, minmax(0, 1fr))` }}>
        <div className="flex items-end justify-start pb-1 text-[10px] leading-3 text-mist-500">
          from ↓<br />to →
        </div>
        {keys.map((t) => (
          <div key={t} className="flex flex-col items-center gap-1 pb-1 text-[10px] text-mist-400">
            {head(t)}
          </div>
        ))}
        {keys.map((f) => (
          <Row key={f} f={f} keys={keys} head={head} count={count} tip={tip} max={max} onPick={onPick} />
        ))}
      </div>
      <div className="mt-3 flex items-center gap-2 text-[11px] text-mist-400">
        <span>{legend[0]}</span>
        <span className="h-2 w-24" style={{ background: `linear-gradient(90deg, ${shade(0.08)}, ${shade(1)})` }} />
        <span>{legend[1]}</span>
      </div>
    </div>
  );
}

function Row({ f, keys, head, count, tip, max, onPick }: { f: string; keys: string[]; head: (k: string) => ReactNode; count: (a: string, b: string) => number; tip: (a: string, b: string, n: number) => ReactNode; max: number; onPick?: (a: string, b: string) => void }) {
  return (
    <>
      <div className="flex items-center gap-1.5 text-[10px] text-mist-400">{head(f)}</div>
      {keys.map((t) => {
        if (f === t)
          return (
            <div key={t} className="flex aspect-[4/3] items-center justify-center bg-[repeating-linear-gradient(135deg,#262626_0_4px,#2e2e2e_4px_8px)] text-mist-600">
              ·
            </div>
          );
        const n = count(f, t);
        const p = n / max;
        return (
          <Tip key={t} side="top" content={tip(f, t, n)}>
            <button
              type="button"
              onClick={() => onPick?.(f, t)}
              aria-label={`${f} to ${t}: ${n}`}
              className="tnum flex aspect-[4/3] cursor-pointer items-center justify-center text-sm outline-none transition-[filter] hover:brightness-125 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
              style={{ background: n ? shade(p) : '#2a2a2a', color: n ? (p > 0.45 ? '#ffffff' : '#e0e0e0') : '#6f6f6f', fontWeight: n ? 600 : 400 }}
            >
              {n || '0'}
            </button>
          </Tip>
        );
      })}
    </>
  );
}

/** A measured value against a reference, as one bar; `flare` bursts at its end when it lands. */
export function CompareBar({ label, value, width, color, strong, hollow, flare, sub }: { label: string; value: string; width: number; color: string; strong?: boolean; hollow?: boolean; flare?: boolean; sub?: string }) {
  return (
    <div>
      <div className="flex items-baseline gap-2">
        <span className={cx('text-[13px]', strong ? 'font-semibold text-white' : 'text-mist-200')}>{label}</span>
        <span className={cx('tnum ml-auto text-[13px]', strong ? 'font-semibold text-accent' : 'font-medium text-mist-100')}>{value}</span>
      </div>
      <div className="relative mt-1 h-2 bg-ink-750">
        <div
          className="h-full transition-[width] duration-700 ease-out"
          style={{ width: `${Math.max(width, width > 0 ? 1.5 : 0)}%`, background: hollow ? 'transparent' : color, boxShadow: hollow ? `inset 0 0 0 1.5px ${color}` : undefined }}
        />
        {flare && width > 0 && <span key={width} aria-hidden className="flare flare-burst top-1" style={{ left: `${Math.max(width, 1.5)}%`, ['--flare-size' as string]: 0.7 }} />}
      </div>
      {sub && <div className="mt-0.5 text-[11px] text-mist-500">{sub}</div>}
    </div>
  );
}
