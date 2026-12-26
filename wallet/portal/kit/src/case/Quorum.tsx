// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Clock, Minus, UserCheck, UserRound, UserX } from 'lucide-react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

export type Voter = {
  name: string;
  role: string;
  state: 'asked' | 'yes' | 'no' | 'waiting' | 'barred';
  at?: string;
  note?: string;
};

const ICON = { asked: UserRound, yes: UserCheck, no: UserX, waiting: Clock, barred: Minus };
const R = 34;
const C = 2 * Math.PI * R;

function Ring({ need, yes, no }: { need: number; yes: number; no: boolean }) {
  const done = yes >= need && !no;
  const gap = need > 1 ? 5 : 0;
  const part = C / need - gap;
  return (
    <div className="relative size-[88px] shrink-0">
      <svg viewBox="0 0 88 88" className="size-full -rotate-90" role="img" aria-label={en.case.agreed(yes, need, no)}>
        {Array.from({ length: need }, (_, i) => i).map((i) => (
          <circle
            key={i}
            cx="44"
            cy="44"
            r={R}
            fill="none"
            strokeWidth="6"
            stroke={no ? '#525252' : i < yes ? '#4589ff' : '#393939'}
            strokeDasharray={`${part} ${C - part}`}
            strokeDashoffset={-(i * (part + gap))}
            className="transition-[stroke] duration-500"
          />
        ))}
      </svg>
      <span className="tnum absolute inset-0 flex items-center justify-center text-lg font-light text-mist-100">
        {yes}
        <span className="mx-1 text-xs text-mist-500">{en.case.of}</span>
        {need}
      </span>
      {done && (
        <span
          aria-hidden
          key={yes}
          className="flare"
          style={{ left: '50%', top: 10, ['--flare-size' as string]: 0.42 }}
        />
      )}
    </div>
  );
}

function Vote({ voter: v }: { voter: Voter }) {
  const I = ICON[v.state];
  return (
    <li className="flex items-start gap-3 py-2.5 text-sm">
      <I
        size={15}
        aria-hidden
        className={cx(
          'mt-0.5 shrink-0',
          v.state === 'yes' ? 'text-accent' : v.state === 'no' ? 'text-rose-400' : 'text-mist-500',
        )}
      />
      <span className="min-w-0 flex-1">
        <span className={v.state === 'barred' ? 'text-mist-500' : 'text-mist-100'}>{v.name}</span>
        <span className="block text-xs text-mist-400">{v.note ?? v.role}</span>
      </span>
      <span className="tnum shrink-0 text-end text-xs text-mist-400">
        {en.case.voter[v.state]}
        {v.at && <span className="block text-mist-500">{v.at}</span>}
      </span>
    </li>
  );
}

/**
 * How many people have agreed, as a ring with one part per person needed. The ring closes when
 * the last one agrees: a still light stays on it, because from then on the decision stands.
 */
export function Quorum({ need, voters, title = en.case.agreement }: { need: number; voters: Voter[]; title?: string }) {
  const yes = voters.filter((v) => v.state === 'yes').length;
  const no = voters.some((v) => v.state === 'no');
  const done = yes >= need && !no;
  return (
    <section aria-label={title}>
      <div className="flex items-center gap-5">
        <Ring need={need} yes={yes} no={no} />
        <div className="min-w-0">
          <div className="text-base leading-6 text-mist-100">
            {no ? en.case.declined : done ? en.case.all : en.case.more(need - yes)}
          </div>
          <p className="mt-0.5 text-xs leading-[18px] text-mist-400">{en.case.rule}</p>
        </div>
      </div>
      <ul className="mt-4 divide-y divide-ink-750 border-y border-ink-750">
        {voters.map((v) => (
          <Vote key={v.name} voter={v} />
        ))}
      </ul>
    </section>
  );
}
