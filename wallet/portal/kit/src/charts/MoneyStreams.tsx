// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useState } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';
import { percent } from './percent';
import { useWidth } from './useWidth';
import { Values } from './Values';

export type Stream = { key: string; label: string; value: bigint };

type Format = (v: bigint) => string;
type Placed = { s: Stream; y: number; c: number; t: number };
type Pick = { hot: string | null; setHot: (key: string | null) => void; onPick?: (key: string) => void };

const GAP = 12;
const LABEL = 150;
const BAR = 10;
const sum = (list: Stream[]) => list.reduce((a, s) => a + s.value, 0n);

/** Heights of the streams and where each starts on its side and at the middle. */
function layout(sources: Stream[], uses: Stream[], height: number) {
  const max = [1n, sum(sources), sum(uses)].reduce((a, b) => (b > a ? b : a));
  const room = height - GAP * (Math.max(sources.length, uses.length) - 1);
  const h = (v: bigint) => (percent(v, max) / 100) * room;
  // A thin stream still gets the room of its two lines of text, so labels never touch.
  const cell = (s: Stream) => Math.max(h(s.value), 34);
  const need = (list: Stream[]) => list.reduce((a, s) => a + cell(s), 0) + GAP * (list.length - 1);
  const H = Math.max(height, need(sources), need(uses));
  const lay = (list: Stream[]): Placed[] => {
    let y = (H - need(list)) / 2;
    let c = (H - h(sum(list))) / 2;
    return list.map((s) => {
      const t = h(s.value);
      const placed = { s, y: y + (cell(s) - t) / 2, c, t };
      y += cell(s) + GAP;
      c += t;
      return placed;
    });
  };
  return { H, max, middle: h(max), sources: lay(sources), uses: lay(uses) };
}

function ribbon(x0: number, y0: number, x1: number, y1: number, t: number): string {
  const k = (x1 - x0) * 0.5;
  return `M${x0},${y0}C${x0 + k},${y0} ${x1 - k},${y1} ${x1},${y1}V${y1 + t}C${x1 - k},${y1 + t} ${x0 + k},${y0 + t} ${x0},${y0 + t}Z`;
}

/** In is filled, out is outlined, the same as in the waterfall. */
function Ribbon({
  placed: { s, y, c, t },
  width,
  out,
  text,
  hot,
  setHot,
  onPick,
}: Pick & { placed: Placed; width: number; out: boolean; text: string }) {
  const mid = width / 2;
  const x = out ? width : 0;
  const anchor = out ? 'end' : 'start';
  return (
    // biome-ignore lint/a11y/noStaticElementInteractions: the drawing highlights; the table under it says the same
    <g
      onMouseEnter={() => setHot(s.key)}
      onClick={() => onPick?.(s.key)}
      className={onPick && 'cursor-pointer'}
      opacity={hot && hot !== s.key ? 0.35 : 1}
    >
      {out ? (
        <>
          <path
            d={ribbon(mid + BAR / 2 + 2, c, width - LABEL, y, t)}
            fill="#4589ff"
            fillOpacity={hot === s.key ? 0.2 : 0.07}
            stroke="#4589ff"
            strokeWidth={1}
          />
          <rect
            x={width - LABEL}
            y={y + 0.75}
            width={4}
            height={Math.max(1, t - 1.5)}
            fill="none"
            stroke="#4589ff"
            strokeWidth={1.5}
          />
        </>
      ) : (
        <>
          <path d={ribbon(LABEL, y, mid - BAR / 2 - 2, c, t)} fill="#4589ff" opacity={hot === s.key ? 0.55 : 0.32} />
          <rect x={LABEL - 4} y={y} width={4} height={Math.max(1, t)} fill="#4589ff" />
        </>
      )}
      <text x={x} y={y + t / 2 - 2} textAnchor={anchor} className="fill-mist-200 text-[13px]">
        {s.label}
      </text>
      <text
        x={x}
        y={y + t / 2 + 14}
        textAnchor={anchor}
        className="fill-mist-400 text-[12px]"
        style={{ fontVariantNumeric: 'tabular-nums' }}
      >
        {out ? '−' : '+'}
        {text}
      </text>
    </g>
  );
}

/** On phones the two sides stand under each other as bars. */
function Side({
  list,
  head,
  max,
  filled,
  format,
}: {
  list: Stream[];
  head: string;
  max: bigint;
  filled: boolean;
  format: Format;
}) {
  return (
    <div>
      <div className="flex justify-between text-xs text-mist-400">
        <span>{head}</span>
        <span className="tnum">{format(sum(list))}</span>
      </div>
      <ul className="mt-2 space-y-2.5">
        {list.map((s) => (
          <li key={s.key} className="text-sm">
            <div className="flex justify-between gap-3">
              <span className="truncate text-mist-200">{s.label}</span>
              <span className="tnum text-mist-100">{format(s.value)}</span>
            </div>
            <div
              className={cx('mt-1 h-2', filled ? 'bg-accent' : 'border border-accent')}
              style={{ width: `${percent(s.value, max)}%` }}
            />
          </li>
        ))}
      </ul>
    </div>
  );
}

type Props = {
  sources: Stream[];
  uses: Stream[];
  centre: string;
  title: string;
  height?: number;
  format: Format;
  onPick?: (key: string) => void;
};

/** Money streams: sources on the left, uses on the right, the balance in the middle. The width is the amount. */
export function MoneyStreams({ sources, uses, centre, title, height = 320, format, onPick }: Props) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const [hot, setHot] = useState<string | null>(null);
  const [inn, out] = [sum(sources), sum(uses)];
  const at = layout(sources, uses, height);
  const listed = (list: Stream[]) => list.map((s) => `${s.label} ${format(s.value)}`).join(', ');
  const rows = [
    ...sources.map((s) => [s.label, format(s.value)] as const),
    ...uses.map((s) => [s.label, en.charts.minus(format(s.value))] as const),
  ];
  const change = inn >= out ? en.charts.grew : en.charts.fell;
  return (
    <figure ref={ref} className="min-w-0 overflow-hidden">
      {w > 0 && w < 620 && (
        <div className="grid gap-6">
          <Side list={sources} head={en.charts.in} max={at.max} filled format={format} />
          <Side list={uses} head={en.charts.out} max={at.max} filled={false} format={format} />
        </div>
      )}
      {w >= 620 && (
        <svg
          width={w}
          height={at.H}
          role="img"
          aria-label={en.charts.streams(title, listed(sources), listed(uses))}
          onMouseLeave={() => setHot(null)}
        >
          {at.sources.map((p) => (
            <Ribbon
              key={p.s.key}
              placed={p}
              width={w}
              out={false}
              text={format(p.s.value)}
              hot={hot}
              setHot={setHot}
              onPick={onPick}
            />
          ))}
          {at.uses.map((p) => (
            <Ribbon
              key={p.s.key}
              placed={p}
              width={w}
              out
              text={format(p.s.value)}
              hot={hot}
              setHot={setHot}
              onPick={onPick}
            />
          ))}
          <rect x={w / 2 - BAR / 2} y={(at.H - at.middle) / 2} width={BAR} height={at.middle} fill="#c6c6c6" />
        </svg>
      )}
      <figcaption className="tnum mt-3 flex flex-wrap justify-center gap-x-6 text-xs text-mist-400">
        <span>
          {en.charts.in} {format(inn)}
        </span>
        <span className="text-mist-100">{change(centre, format(inn >= out ? inn - out : out - inn))}</span>
        <span>
          {en.charts.out} {format(out)}
        </span>
      </figcaption>
      <Values title={title} rows={rows} />
    </figure>
  );
}
