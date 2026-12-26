// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/a11y/noStaticElementInteractions: hovering only dims the other steps
import { useState } from 'react';
import { en } from '../messages/en';
import { useWidth } from './useWidth';
import { Values } from './Values';

export type FallStep = { label: string; value: bigint; kind: 'level' | 'in' | 'out' };

type Bar = FallStep & { from: number; to: number };
type Frame = { H: number; bottom: number; slot: number; bw: number; y: (v: number) => number; cut: boolean };

const said = (s: FallStep, format: (v: bigint) => string) =>
  s.kind === 'out' ? en.charts.minus(format(s.value)) : format(s.value);

function scale(steps: FallStep[]) {
  let run = 0n;
  const bars = steps.map((s) => {
    const from = s.kind === 'level' ? 0n : run;
    const to = s.kind === 'level' ? s.value : run + (s.kind === 'in' ? s.value : -s.value);
    run = to;
    return { ...s, from: Number(from), to: Number(to) };
  });
  const lows = bars.filter((b) => b.kind !== 'level').flatMap((b) => [b.from, b.to]);
  const max = Math.max(...bars.flatMap((b) => [b.from, b.to]));
  const low = Math.min(...lows, ...bars.filter((b) => b.kind === 'level').map((b) => b.to));
  // The axis is cut below the smallest level, and says so with a break on every level.
  const base = low > max * 0.5 ? low - (max - low) * 0.9 : 0;
  return { bars, base, max };
}

function Step({
  step: b,
  next,
  left,
  frame,
  dim,
  enter,
  value,
}: {
  step: Bar;
  next?: Bar;
  left: number;
  frame: Frame;
  dim: boolean;
  enter: () => void;
  value: string;
}) {
  const { H, slot, bw, y } = frame;
  const x = left + (slot - bw) / 2;
  const top = y(Math.max(b.from, b.to));
  const bottom = b.kind === 'level' ? H - frame.bottom : y(Math.min(b.from, b.to));
  const h = Math.max(2, bottom - top);
  return (
    <g opacity={dim ? 0.5 : 1} onMouseEnter={enter}>
      <rect x={left} y={0} width={slot} height={H} fill="transparent" />
      <Shape out={b.kind === 'out'} x={x} top={top} width={bw} height={h} level={b.kind === 'level'} />
      {b.kind === 'level' && frame.cut && (
        <path
          d={`M${x - 3},${bottom - 13} l${bw / 2 + 3},-6 l${bw / 2 + 3},6`}
          fill="none"
          stroke="#262626"
          strokeWidth={4}
        />
      )}
      {next && <line x1={x + bw} x2={x + slot} y1={y(b.to)} y2={y(b.to)} stroke="#6f6f6f" strokeDasharray="2 3" />}
      <text
        x={x + bw / 2}
        y={top - 8}
        textAnchor="middle"
        className="fill-mist-100 text-[12px]"
        style={{ fontVariantNumeric: 'tabular-nums' }}
      >
        {b.kind === 'in' ? '+' : b.kind === 'out' ? '−' : ''}
        {value}
      </text>
      <foreignObject x={left} y={H - frame.bottom + 6} width={slot} height={34}>
        <div className="px-0.5 text-center text-[11px] leading-[14px] text-mist-400">{b.label}</div>
      </foreignObject>
    </g>
  );
}

function Shape({
  out,
  level,
  x,
  top,
  width,
  height,
}: {
  out: boolean;
  level: boolean;
  x: number;
  top: number;
  width: number;
  height: number;
}) {
  if (!out) return <rect x={x} y={top} width={width} height={height} fill={level ? '#6f6f6f' : '#4589ff'} />;
  return (
    <rect
      x={x + 0.75}
      y={top + 0.75}
      width={width - 1.5}
      height={Math.max(1, height - 1.5)}
      fill="#262626"
      stroke="#4589ff"
      strokeWidth={1.5}
    />
  );
}

function Legend({ raised }: { raised: boolean }) {
  return (
    <figcaption className="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-mist-400">
      <span className="flex items-center gap-1.5">
        <span className="size-2.5 bg-accent" /> {en.signs.moneyIn}
      </span>
      <span className="flex items-center gap-1.5">
        <span className="size-2.5 border border-accent" /> {en.signs.moneyOut}
      </span>
      <span className="flex items-center gap-1.5">
        <span className="size-2.5 bg-ink-500" /> {raised ? en.charts.raised : en.charts.balance}
      </span>
    </figcaption>
  );
}

/**
 * How one balance became another. Levels are grey, money in is filled, money out is outlined:
 * leaving money is not bad, so neither side is red or green.
 */
export function Waterfall({
  steps,
  title,
  height = 260,
  format,
}: {
  steps: FallStep[];
  title: string;
  height?: number;
  format: (v: bigint) => string;
}) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const { bars, base, max } = scale(steps);
  const pad = { top: 26, bottom: 40, left: 4, right: 4 };
  const H = height;
  const y = (v: number) => pad.top + (H - pad.top - pad.bottom) * (1 - (v - base) / (max - base));
  const slot = (w - pad.left - pad.right) / steps.length;
  const bw = Math.min(56, slot * 0.62);
  return (
    <figure>
      <div ref={ref} className="relative min-w-0 overflow-hidden" onMouseLeave={() => setHover(null)}>
        {w > 0 && (
          <svg
            width={w}
            height={H}
            role="img"
            aria-label={`${title}. ${steps.map((s) => `${s.label} ${said(s, format)}`).join(', ')}`}
          >
            <line x1={0} x2={w} y1={H - pad.bottom} y2={H - pad.bottom} stroke="#6f6f6f" />
            {bars.map((b, i) => (
              <Step
                key={b.label}
                step={b}
                next={bars[i + 1]}
                left={pad.left + i * slot}
                frame={{ H, bottom: pad.bottom, slot, bw, y, cut: base > 0 }}
                dim={hover != null && hover !== i}
                enter={() => setHover(i)}
                value={format(b.value)}
              />
            ))}
          </svg>
        )}
      </div>
      <Legend raised={base > 0} />
      <Values title={title} rows={steps.map((s) => [s.label, said(s, format)] as const)} />
    </figure>
  );
}
