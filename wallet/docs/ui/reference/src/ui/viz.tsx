/**
 * Charts for money and operations. Same rules as the standard's charts: drawn by hand, one axis,
 * thin marks, 2px gaps, words on the marks. Every series has a shape besides its colour, and
 * series that touch each other do so in the order 1, 3, 2, 4, which stays readable for
 * colour-blind readers.
 */
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { niceTicks, shade } from './charts';
import { Tip } from './kit';
import { SERIES, cx } from './primitives';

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

const short = (n: number) => (Math.abs(n) >= 1e9 ? `${(n / 1e9).toFixed(1)}bn` : Math.abs(n) >= 1e6 ? `${(n / 1e6).toFixed(1)}m` : Math.abs(n) >= 1e3 ? `${Math.round(n / 1e3)}k` : String(Math.round(n)));

/* ---- Series with a shape ------------------------------------------------------------------ */

/** The sign of a series: diamond, circle, triangle, square, in the standard's colour order. */
export function SeriesMark({ n, size = 9 }: { n: number; size?: number }) {
  const c = SERIES[n % 4];
  return (
    <svg viewBox="0 0 10 10" width={size} height={size} aria-hidden className="shrink-0">
      {n % 4 === 0 && <path d="M5 0 10 5 5 10 0 5Z" fill={c} />}
      {n % 4 === 1 && <circle cx="5" cy="5" r="4.4" fill={c} />}
      {n % 4 === 2 && <path d="M5 .6 9.8 9.4H.2Z" fill={c} />}
      {n % 4 === 3 && <rect x=".8" y=".8" width="8.4" height="8.4" fill={c} />}
    </svg>
  );
}

/** Order in which series may touch each other. A series keeps its colour; only neighbours change. */
export const TOUCH_ORDER = [0, 2, 1, 3] as const;

/** One total divided among up to four series: a single bar, and a line of words for each part. */
export function ShareBar({ parts, label, format = short }: { parts: { n: number; label: string; value: number; note?: string }[]; label: string; format?: (v: number) => string }) {
  const total = Math.max(1, parts.reduce((a, p) => a + p.value, 0));
  const drawn = TOUCH_ORDER.map((i) => parts.find((p) => p.n === i)).filter((p): p is (typeof parts)[number] => !!p && p.value > 0);
  return (
    <figure aria-label={label}>
      <div className="flex h-3 gap-[2px]">
        {drawn.map((p, i) => (
          <span key={p.n} className={cx(i === drawn.length - 1 && 'rounded-e-[4px]')} style={{ width: `${(p.value / total) * 100}%`, background: SERIES[p.n] }} />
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
            <span className="tnum w-11 text-end text-xs text-mist-400">{((p.value / total) * 100).toFixed(1)}%</span>
          </li>
        ))}
      </ul>
    </figure>
  );
}

/* ---- Waterfall ------------------------------------------------------------------------------ */

export type FallStep = { label: string; value: number; kind: 'level' | 'in' | 'out' };

/**
 * How one balance became another. Levels are grey, money in is filled, money out is outlined:
 * leaving money is not bad, so neither side is red or green.
 */
export function Waterfall({ steps, title, height = 260, format = short }: { steps: FallStep[]; title: string; height?: number; format?: (v: number) => string }) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  let run = 0;
  const bars = steps.map((s) => {
    const from = s.kind === 'level' ? 0 : run;
    const to = s.kind === 'level' ? s.value : run + (s.kind === 'in' ? s.value : -s.value);
    run = to;
    return { ...s, from, to };
  });
  const lows = bars.filter((b) => b.kind !== 'level').flatMap((b) => [b.from, b.to]);
  const max = Math.max(...bars.flatMap((b) => [b.from, b.to]));
  const low = Math.min(...lows, ...bars.filter((b) => b.kind === 'level').map((b) => b.to));
  // The axis is cut below the smallest level, and says so with a break on every level.
  const base = low > max * 0.5 ? low - (max - low) * 0.9 : 0;
  const pad = { top: 26, bottom: 40, left: 4, right: 4 };
  const H = height;
  const y = (v: number) => pad.top + (H - pad.top - pad.bottom) * (1 - (v - base) / (max - base));
  const slot = (w - pad.left - pad.right) / steps.length;
  const bw = Math.min(56, slot * 0.62);
  return (
    <figure>
      <div ref={ref} className="relative" onMouseLeave={() => setHover(null)}>
        {w > 0 && (
          <svg width={w} height={H} role="img" aria-label={`${title}. ${steps.map((s) => `${s.label} ${s.kind === 'out' ? 'minus ' : ''}${format(s.value)}`).join(', ')}`}>
            <line x1={0} x2={w} y1={H - pad.bottom} y2={H - pad.bottom} stroke="#6f6f6f" />
            {bars.map((b, i) => {
              const x = pad.left + i * slot + (slot - bw) / 2;
              const top = y(Math.max(b.from, b.to));
              const bottom = b.kind === 'level' ? H - pad.bottom : y(Math.min(b.from, b.to));
              const h = Math.max(2, bottom - top);
              const next = bars[i + 1];
              return (
                <g key={b.label} opacity={hover == null || hover === i ? 1 : 0.5} onMouseEnter={() => setHover(i)}>
                  <rect x={pad.left + i * slot} y={0} width={slot} height={H} fill="transparent" />
                  {b.kind === 'out' ? (
                    <rect x={x + 0.75} y={top + 0.75} width={bw - 1.5} height={Math.max(1, h - 1.5)} fill="#262626" stroke="#4589ff" strokeWidth={1.5} />
                  ) : (
                    <rect x={x} y={top} width={bw} height={h} fill={b.kind === 'level' ? '#6f6f6f' : '#4589ff'} />
                  )}
                  {b.kind === 'level' && base > 0 && <path d={`M${x - 3},${bottom - 13} l${bw / 2 + 3},-6 l${bw / 2 + 3},6`} fill="none" stroke="#262626" strokeWidth={4} />}
                  {next && <line x1={x + bw} x2={x + slot} y1={y(b.to)} y2={y(b.to)} stroke="#6f6f6f" strokeDasharray="2 3" />}
                  <text x={x + bw / 2} y={top - 8} textAnchor="middle" className="fill-mist-100 text-[12px]" style={{ fontVariantNumeric: 'tabular-nums' }}>
                    {b.kind === 'in' ? '+' : b.kind === 'out' ? '−' : ''}
                    {format(b.value)}
                  </text>
                  <foreignObject x={pad.left + i * slot} y={H - pad.bottom + 6} width={slot} height={34}>
                    <div className="px-0.5 text-center text-[11px] leading-[14px] text-mist-400">{b.label}</div>
                  </foreignObject>
                </g>
              );
            })}
          </svg>
        )}
      </div>
      <figcaption className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-mist-400">
        <span className="flex items-center gap-1.5"><span className="size-2.5 bg-accent" /> Money in</span>
        <span className="flex items-center gap-1.5"><span className="size-2.5 shadow-[inset_0_0_0_1.5px_#4589ff]" /> Money out</span>
        <span className="flex items-center gap-1.5"><span className="size-2.5 bg-ink-500" /> Balance{base > 0 && ', shown from a raised base'}</span>
      </figcaption>
    </figure>
  );
}

/* ---- What is normal ---------------------------------------------------------------------------- */

export type BandPoint = { label: string; value: number | null; low: number; high: number };

/** A measured line over the range that is normal for this hour. Points outside carry a diamond and their value. */
export function BandChart({ points, title, unit = '', height = 180 }: { points: BandPoint[]; title: string; unit?: string; height?: number }) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const pad = { top: 18, bottom: 22, left: 34, right: 10 };
  const ticks = niceTicks(Math.max(1, ...points.map((p) => Math.max(p.high, p.value ?? 0))));
  const ymax = ticks[ticks.length - 1];
  const x = (i: number) => pad.left + (i / Math.max(1, points.length - 1)) * Math.max(0, w - pad.left - pad.right);
  const y = (v: number) => pad.top + (height - pad.top - pad.bottom) * (1 - v / ymax);
  const line = points.map((p, i) => (p.value == null ? '' : `${i && points[i - 1].value != null ? 'L' : 'M'}${x(i)},${y(p.value)}`)).join('');
  const band = `M${points.map((p, i) => `${x(i)},${y(p.high)}`).join('L')}L${points.map((_, i) => points.length - 1 - i).map((i) => `${x(i)},${y(points[i].low)}`).join('L')}Z`;
  const out = points.map((p, i) => ({ p, i })).filter(({ p }) => p.value != null && (p.value > p.high || p.value < p.low));
  const every = Math.max(1, Math.ceil(points.length / Math.max(2, Math.floor(w / 80))));
  const h = hover != null ? points[hover] : null;
  return (
    <figure>
      <div ref={ref} className="relative" onMouseLeave={() => setHover(null)}>
        {w > 0 && (
          <svg
            width={w}
            height={height}
            role="img"
            aria-label={`${title}. ${out.length ? `${out.length} points outside the normal range, highest ${Math.max(...out.map((o) => o.p.value!))}${unit}` : 'All points inside the normal range'}.`}
            onMouseMove={(e) => {
              const r = e.currentTarget.getBoundingClientRect();
              setHover(Math.min(points.length - 1, Math.max(0, Math.round(((e.clientX - r.left - pad.left) / Math.max(1, w - pad.left - pad.right)) * (points.length - 1)))));
            }}
          >
            {ticks.map((t) => (
              <g key={t}>
                <line x1={pad.left} x2={w - pad.right} y1={y(t)} y2={y(t)} stroke="#393939" />
                <text x={pad.left - 8} y={y(t)} dy="0.32em" textAnchor="end" className="fill-mist-400 text-[11px]">{t}</text>
              </g>
            ))}
            <path d={band} fill="#ffffff" opacity={0.07} />
            <path d={line} fill="none" stroke="#4589ff" strokeWidth={2} strokeLinejoin="round" />
            {hover != null && <line x1={x(hover)} x2={x(hover)} y1={pad.top} y2={height - pad.bottom} stroke="#8d8d8d" />}
            {out.map(({ p, i }) => (
              <path key={i} d={`M${x(i)},${y(p.value!) - 6}l6,6l-6,6l-6,-6Z`} fill="#fa4d56" stroke="#262626" strokeWidth={2} />
            ))}
            {out.length > 0 && (() => { const m = out.reduce((a, b) => (b.p.value! > a.p.value! ? b : a)); return <text x={Math.min(w - 40, Math.max(40, x(m.i)))} y={y(m.p.value!) - 10} textAnchor="middle" className="fill-mist-100 text-[11px]">{m.p.value}{unit} at {m.p.label}</text>; })()}
            {points.map((p, i) => (i % every === 0 ? <text key={p.label + i} x={x(i)} y={height - 6} textAnchor="middle" className="fill-mist-400 text-[11px]">{p.label}</text> : null))}
          </svg>
        )}
        {h && hover != null && (
          <div className="pointer-events-none absolute top-0 z-10 w-44 bg-ink-700 p-3 text-xs shadow-[0_4px_12px_rgba(0,0,0,0.5)]" style={{ left: Math.min(Math.max(0, x(hover) + 10), Math.max(0, w - 176)) }}>
            <div className="mb-1 font-semibold text-mist-100">{h.label}</div>
            <div className="tnum text-mist-200">Measured {h.value ?? 'nothing yet'}{h.value != null && unit}</div>
            <div className="tnum text-mist-400">Normal {h.low} to {h.high}{unit}</div>
          </div>
        )}
      </div>
      <figcaption className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-mist-400">
        <span className="flex items-center gap-1.5"><span className="h-[2px] w-3 bg-accent" /> Measured</span>
        <span className="flex items-center gap-1.5"><span className="h-2.5 w-3 bg-white/10" /> Normal for this hour</span>
        <span className="flex items-center gap-1.5"><span className="size-[7px] rotate-45 bg-rose-500" /> Outside</span>
      </figcaption>
    </figure>
  );
}

/** The last hours in a table cell: a line without axis, its last value marked. The number stands beside it. */
export function Spark({ values, label, bad }: { values: number[]; label: string; bad?: boolean }) {
  const max = Math.max(...values);
  const min = Math.min(...values);
  const p = values.map((v, i) => `${2 + (i / (values.length - 1)) * 72},${18 - ((v - min) / Math.max(1e-9, max - min)) * 14}`);
  const [lx, ly] = p[p.length - 1].split(',');
  return (
    <svg width={80} height={22} role="img" aria-label={label} className="shrink-0">
      <polyline points={p.join(' ')} fill="none" stroke="#8d8d8d" strokeWidth={1.5} strokeLinejoin="round" />
      {bad ? <path d={`M${lx},${+ly - 4}l4,4l-4,4l-4,-4Z`} fill="#fa4d56" /> : <circle cx={lx} cy={ly} r={2.5} fill="#4589ff" />}
    </svg>
  );
}

/** Sixty thin columns for sixty minutes. The last one is brighter: it is still filling. */
export function MinuteStrip({ values, label, height = 40 }: { values: number[]; label: string; height?: number }) {
  const max = Math.max(1, ...values);
  return (
    <div role="img" aria-label={`${label}: between ${Math.min(...values)} and ${max}, now ${values[values.length - 1]}`} className="flex items-end gap-[2px]" style={{ height }}>
      {values.map((v, i) => (
        <span key={i} className={cx('min-w-0 flex-1 rounded-t-[1px]', i === values.length - 1 ? 'bg-white' : 'bg-accent')} style={{ height: `${Math.max(2, (v / max) * 100)}%`, opacity: i === values.length - 1 ? 1 : 0.45 + 0.4 * (i / values.length) }} />
      ))}
    </div>
  );
}

/* ---- Where people stop ------------------------------------------------------------------------------ */

/** Steps of a journey: the filled part went on, the hatched part stopped there. */
export function Funnel({ steps, label }: { steps: { label: string; value: number; note?: string }[]; label: string }) {
  const first = Math.max(1, steps[0]?.value ?? 1);
  return (
    <ol aria-label={label} className="space-y-3">
      {steps.map((s, i) => {
        const before = i ? steps[i - 1].value : s.value;
        const lost = before - s.value;
        return (
          <li key={s.label}>
            <div className="flex items-baseline gap-3 text-sm">
              <span className="min-w-0 flex-1 truncate text-mist-200">{s.label}</span>
              <span className="tnum text-mist-100">{s.value.toLocaleString('en-GB')}</span>
              <span className="tnum w-24 text-end text-xs text-mist-400">{i ? (lost ? `${lost.toLocaleString('en-GB')} stopped` : 'Nobody stopped') : 'Started'}</span>
            </div>
            <div className="mt-1.5 flex h-3 gap-[2px]">
              <span className="bg-accent" style={{ width: `${(s.value / first) * 100}%` }} />
              {lost > 0 && <span className="hatch bg-ink-800" style={{ width: `${(lost / first) * 100}%` }} />}
            </div>
            {s.note && <div className="mt-1 text-[11px] text-mist-500">{s.note}</div>}
          </li>
        );
      })}
    </ol>
  );
}

/* ---- Weeks ------------------------------------------------------------------------------------------------- */

/** One cell per day, one column per week: shows salary days, weekends and holidays at a glance. */
export function CalendarHeat({ days, rowLabels, label, format = short }: { days: { date: string; row: number; week: number; value: number | null; note?: string }[]; rowLabels: string[]; label: string; format?: (v: number) => string }) {
  // Shades run from the smallest to the largest day, and the legend names both.
  const seen = days.flatMap((d) => (d.value == null ? [] : [d.value]));
  const min = Math.min(...seen);
  const max = Math.max(...seen);
  const at01 = (v: number) => (max > min ? 0.06 + (0.94 * (v - min)) / (max - min) : 1);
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
              if (!d) return <span key={week} />;
              return (
                <Tip key={week} side="top" content={`${d.date}: ${d.value == null ? 'closed' : format(d.value)}${d.note ? `, ${d.note}` : ''}`}>
                  <button type="button" aria-label={`${d.date}: ${d.value == null ? 'closed' : format(d.value)}`} className={cx('relative h-6 outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white', d.value == null && 'hatch bg-ink-800 [--hatch:#474747]')} style={d.value == null ? undefined : { background: shade(at01(d.value)) }}>
                    {d.note && <span aria-hidden className="absolute end-[3px] top-[3px] size-[4px] rotate-45 bg-white" />}
                  </button>
                </Tip>
              );
            })}
          </div>
        ))}
      </div>
      <figcaption className="mt-3 flex flex-wrap items-center gap-x-4 gap-y-1 text-[11px] text-mist-400">
        <span className="tnum flex items-center gap-2">{format(min)} <span className="h-2 w-20" style={{ background: `linear-gradient(90deg, ${shade(0.06)}, ${shade(1)})` }} /> {format(max)}</span>
        <span className="flex items-center gap-1.5"><span className="hatch size-2.5 bg-ink-800 [--hatch:#474747]" /> Closed</span>
        <span className="flex items-center gap-1.5"><span className="size-[5px] rotate-45 bg-white" /> Has a note</span>
      </figcaption>
    </figure>
  );
}

/** A small caption with a title over any chart, so that every chart says what it shows and how to read it. */
export function ChartHead({ title, sub, right }: { title: string; sub?: ReactNode; right?: ReactNode }) {
  return (
    <div className="mb-4 flex items-start gap-3">
      <div className="min-w-0">
        <h2 className="text-base font-normal leading-6 text-mist-100">{title}</h2>
        {sub && <p className="mt-0.5 text-xs leading-[18px] text-mist-400">{sub}</p>}
      </div>
      {right && <div className="ms-auto shrink-0">{right}</div>}
    </div>
  );
}

/* ---- Where the money came from and went to ------------------------------------------------------- */

export type Stream = { key: string; label: string; value: number; to?: string };

/**
 * Money streams: sources on the left, uses on the right, the balance in the middle. The width of a
 * stream is its amount. In is filled, out is outlined, the same as in the waterfall. On phones the
 * two sides stand under each other as bars.
 */
export function MoneyStreams({ sources, uses, centre, title, height = 320, format = short, onPick }: { sources: Stream[]; uses: Stream[]; centre: string; title: string; height?: number; format?: (v: number) => string; onPick?: (key: string) => void }) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const [hot, setHot] = useState<string | null>(null);
  const sum = (l: Stream[]) => l.reduce((a, s) => a + s.value, 0);
  const inn = sum(sources);
  const out = sum(uses);
  const max = Math.max(1, inn, out);
  const gap = 12;
  const label = 150;
  const mid = w / 2;
  const bar = 10;
  const h = (v: number) => (v / max) * (height - gap * (Math.max(sources.length, uses.length) - 1));
  // A thin stream still gets the room of its two lines of text, so labels never touch.
  const cell = (s: Stream) => Math.max(h(s.value), 34);
  const need = (l: Stream[]) => l.reduce((a, s) => a + cell(s), 0) + gap * (l.length - 1);
  const H = Math.max(height, need(sources), need(uses));
  const lay = (l: Stream[], total: number) => {
    let y = (H - need(l)) / 2;
    let c = (H - h(total)) / 2;
    return l.map((s) => {
      const t = h(s.value);
      const r = { s, y: y + (cell(s) - t) / 2, c, t };
      y += cell(s) + gap;
      c += t;
      return r;
    });
  };
  const L = lay(sources, inn);
  const R = lay(uses, out);
  const ribbon = (x0: number, y0: number, x1: number, y1: number, t: number) => {
    const k = (x1 - x0) * 0.5;
    return `M${x0},${y0}C${x0 + k},${y0} ${x1 - k},${y1} ${x1},${y1}V${y1 + t}C${x1 - k},${y1 + t} ${x0 + k},${y0 + t} ${x0},${y0 + t}Z`;
  };
  const text = `${title}. In: ${sources.map((s) => `${s.label} ${format(s.value)}`).join(', ')}. Out: ${uses.map((s) => `${s.label} ${format(s.value)}`).join(', ')}.`;
  const list = (l: Stream[], head: string, total: number, filled: boolean) => (
    <div>
      <div className="flex justify-between text-xs text-mist-400"><span>{head}</span><span className="tnum">{format(total)}</span></div>
      <ul className="mt-2 space-y-2.5">
        {l.map((s) => (
          <li key={s.key} className="text-sm">
            <div className="flex justify-between gap-3"><span className="truncate text-mist-200">{s.label}</span><span className="tnum text-mist-100">{format(s.value)}</span></div>
            <div className={cx('mt-1 h-2', filled ? 'bg-accent' : 'shadow-[inset_0_0_0_1.5px_#4589ff]')} style={{ width: `${(s.value / max) * 100}%` }} />
          </li>
        ))}
      </ul>
    </div>
  );
  return (
    <figure ref={ref}>
      {w > 0 && w < 620 && <div className="grid gap-6">{list(sources, 'In', inn, true)}{list(uses, 'Out', out, false)}</div>}
      {w >= 620 && (
        <svg width={w} height={H} role="img" aria-label={text} onMouseLeave={() => setHot(null)}>
          {L.map(({ s, y, c, t }) => (
            <g key={s.key} onMouseEnter={() => setHot(s.key)} onClick={() => onPick?.(s.key)} className={onPick && 'cursor-pointer'} opacity={hot && hot !== s.key ? 0.35 : 1}>
              <path d={ribbon(label, y, mid - bar / 2 - 2, c, t)} fill="#4589ff" opacity={hot === s.key ? 0.55 : 0.32} />
              <rect x={label - 4} y={y} width={4} height={Math.max(1, t)} fill="#4589ff" />
              <text x={0} y={y + t / 2 - 2} className="fill-mist-200 text-[13px]">{s.label}</text>
              <text x={0} y={y + t / 2 + 14} className="fill-mist-400 text-[12px]" style={{ fontVariantNumeric: 'tabular-nums' }}>+{format(s.value)}</text>
            </g>
          ))}
          {R.map(({ s, y, c, t }) => (
            <g key={s.key} onMouseEnter={() => setHot(s.key)} onClick={() => onPick?.(s.key)} className={onPick && 'cursor-pointer'} opacity={hot && hot !== s.key ? 0.35 : 1}>
              <path d={ribbon(mid + bar / 2 + 2, c, w - label, y, t)} fill="#4589ff" fillOpacity={hot === s.key ? 0.2 : 0.07} stroke="#4589ff" strokeWidth={1} />
              <rect x={w - label} y={y + 0.75} width={4} height={Math.max(1, t - 1.5)} fill="none" stroke="#4589ff" strokeWidth={1.5} />
              <text x={w} y={y + t / 2 - 2} textAnchor="end" className="fill-mist-200 text-[13px]">{s.label}</text>
              <text x={w} y={y + t / 2 + 14} textAnchor="end" className="fill-mist-400 text-[12px]" style={{ fontVariantNumeric: 'tabular-nums' }}>−{format(s.value)}</text>
            </g>
          ))}
          <rect x={mid - bar / 2} y={(H - h(Math.max(inn, out))) / 2} width={bar} height={h(Math.max(inn, out))} fill="#c6c6c6" />
        </svg>
      )}
      <figcaption className="tnum mt-3 flex flex-wrap justify-center gap-x-6 text-xs text-mist-400">
        <span>In {format(inn)}</span>
        <span className="text-mist-100">{centre} {inn >= out ? 'grew' : 'fell'} by {format(Math.abs(inn - out))}</span>
        <span>Out {format(out)}</span>
      </figcaption>
    </figure>
  );
}

/** How much of a cap is used, for a table cell: the share in words, a thin bar, a sign from 80 percent on. */
export function CapBar({ used, cap, label }: { used: number; cap: number; label: string }) {
  const p = cap ? Math.min(1, used / cap) : 1;
  return (
    <span className="inline-flex items-center justify-end gap-2.5" title={label}>
      <span className="tnum text-sm text-mist-200">{Math.round(p * 100)}%</span>
      <span className="flex h-1.5 w-14 bg-ink-750" aria-hidden>
        <span className={cx('rounded-r-[4px]', p >= 0.8 ? 'bg-amber-400' : 'bg-accent')} style={{ width: `${p * 100}%` }} />
      </span>
    </span>
  );
}
