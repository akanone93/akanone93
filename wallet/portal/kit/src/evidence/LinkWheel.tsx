// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/a11y/noStaticElementInteractions: the drawing only highlights; the list under it offers the same by keyboard
import { ArrowRight, UserRound } from 'lucide-react';
import { useState } from 'react';
import { en } from '../messages/en';

export type LinkThing = {
  key: string;
  label: string;
  kind: string;
  parties: { key: string; label: string; flagged?: boolean }[];
};

const S = 340;
const c = S / 2;
const at = (r: number, a: number) => [c + r * Math.cos(a), c + r * Math.sin(a)] as const;

function place(things: LinkThing[]) {
  const n = things.reduce((a, t) => a + Math.max(1, t.parties.length), 0);
  let slot = 0;
  return things.map((t) => {
    const size = Math.max(1, t.parties.length);
    const from = slot;
    slot += size;
    const mid = ((from + size / 2) / n) * Math.PI * 2 - Math.PI / 2;
    return {
      t,
      a: mid,
      parties: t.parties.map((p, i) => ({ p, a: ((from + i + 0.5) / n) * Math.PI * 2 - Math.PI / 2 })),
    };
  });
}
type Placed = ReturnType<typeof place>[number];
type Hot = (key: string | null) => void;

function Spoke({ placed: { t, a, parties }, hot, setHot }: { placed: Placed; hot: string | null; setHot: Hot }) {
  const [x, y] = at(74, a);
  const on = !hot || hot === t.key;
  return (
    <g opacity={on ? 1 : 0.25} onMouseEnter={() => setHot(t.key)} onMouseLeave={() => setHot(null)}>
      <line x1={c} y1={c} x2={x} y2={y} stroke="#8d8d8d" strokeWidth={1.5} />
      {parties.map(({ p, a: b }) => {
        const [px, py] = at(140, b);
        return (
          <g key={p.key}>
            <line x1={x} y1={y} x2={px} y2={py} stroke="#6f6f6f" />
            {p.flagged ? (
              <path d={`M${px} ${py - 8}l8 8l-8 8l-8-8Z`} fill="#fa4d56" stroke="#262626" strokeWidth={2} />
            ) : (
              <circle cx={px} cy={py} r={6} fill="#c6c6c6" stroke="#262626" strokeWidth={2} />
            )}
          </g>
        );
      })}
      <rect x={x - 8} y={y - 8} width={16} height={16} fill="#4589ff" stroke="#262626" strokeWidth={2} />
    </g>
  );
}

function Wheel({
  centre,
  things,
  placed,
  hot,
  setHot,
}: {
  centre: string;
  things: LinkThing[];
  placed: Placed[];
  hot: string | null;
  setHot: Hot;
}) {
  return (
    <svg
      viewBox={`0 0 ${S} ${S}`}
      className="mx-auto w-full max-w-[340px]"
      role="img"
      aria-label={en.evidence.shares(
        centre,
        things.map((t) => en.evidence.shared(t.label, t.parties.length)).join(', '),
      )}
    >
      <circle cx={c} cy={c} r={74} fill="none" stroke="#393939" />
      <circle cx={c} cy={c} r={140} fill="none" stroke="#2e2e2e" />
      {placed.map((p) => (
        <Spoke key={p.t.key} placed={p} hot={hot} setHot={setHot} />
      ))}
      <circle cx={c} cy={c} r={20} fill="#393939" />
      <foreignObject x={c - 10} y={c - 10} width={20} height={20}>
        <UserRound size={20} strokeWidth={1.6} className="text-mist-100" />
      </foreignObject>
    </svg>
  );
}

function Shared({ thing: t, setHot, onOpen }: { thing: LinkThing; setHot: Hot; onOpen?: (key: string) => void }) {
  return (
    <li>
      <button
        type="button"
        onMouseEnter={() => setHot(t.key)}
        onMouseLeave={() => setHot(null)}
        onFocus={() => setHot(t.key)}
        onBlur={() => setHot(null)}
        onClick={() => onOpen?.(t.key)}
        className="flex w-full cursor-pointer items-center gap-3 px-2 py-2.5 text-start text-sm outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
      >
        <span className="min-w-0 flex-1">
          <span className="block text-mist-100">{t.label}</span>
          <span className="block text-xs text-mist-400">{t.kind}</span>
        </span>
        <span className="tnum shrink-0 text-end text-xs text-mist-300">
          {en.evidence.others(t.parties.length)}
          {t.parties.some((p) => p.flagged) && (
            <span className="flex items-center justify-end gap-1.5 text-rose-300">
              <span aria-hidden className="size-[7px] rotate-45 bg-rose-500" />
              {en.evidence.withCase(t.parties.filter((p) => p.flagged).length)}
            </span>
          )}
        </span>
        <ArrowRight size={14} aria-hidden className="text-mist-500 rtl:rotate-180" />
      </button>
    </li>
  );
}

/**
 * What a customer shares with others: devices, payees, addresses. The customer is in the middle,
 * shared things are squares on the inner ring, other customers are circles outside, diamonds have
 * an open case. The list under it says the same in words.
 */
export function LinkWheel({
  centre,
  things,
  onOpen,
}: {
  centre: string;
  things: LinkThing[];
  onOpen?: (key: string) => void;
}) {
  const [hot, setHot] = useState<string | null>(null);
  const placed = place(things);
  return (
    <figure className="@container">
      <div className="grid grid-cols-1 items-center gap-6 @min-[640px]:grid-cols-[340px_minmax(0,1fr)]">
        <Wheel centre={centre} things={things} placed={placed} hot={hot} setHot={setHot} />
        <figcaption>
          <ul className="divide-y divide-ink-750 border-y border-ink-750">
            {things.map((t) => (
              <Shared key={t.key} thing={t} setHot={setHot} onOpen={onOpen} />
            ))}
          </ul>
        </figcaption>
      </div>
    </figure>
  );
}
