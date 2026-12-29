// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { AlertTriangle, CheckCircle2, CircleDashed, Loader2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';
import { type ProofPart, type Shown, shownState } from './proof';

const LINE: Record<Shown, string> = {
  proven: 'proven',
  running: 'running',
  broken: 'broken',
  waiting: 'expected',
  stale: 'expected',
};

function useNow(given: number | undefined): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (given !== undefined) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [given]);
  return given ?? now;
}

function useSweep(all: boolean): boolean {
  const [sweep, setSweep] = useState(false);
  const was = useRef(all);
  useEffect(() => {
    const before = was.current;
    was.current = all;
    if (!all || before) return;
    setSweep(true);
    const t = setTimeout(() => setSweep(false), 1200);
    return () => clearTimeout(t);
  }, [all]);
  return sweep;
}

function words(part: ProofPart, state: Shown): string {
  const t = en.signs;
  const last = part.provenText;
  if (state === 'stale') return last ? t.lastProven(last) : t.notKnown;
  if (state === 'broken') return part.difference ? t.differenceOf(part.difference) : t.difference;
  const word = { proven: t.proven, running: t.running, waiting: t.waiting }[state];
  return part.detail ? `${word} · ${part.detail}` : word;
}

function Icon({ state }: { state: Shown }) {
  if (state === 'proven') return <CheckCircle2 size={14} className="text-emerald-400" />;
  if (state === 'broken') return <AlertTriangle size={14} className="text-rose-500" />;
  if (state === 'running') return <Loader2 size={14} className="animate-spin text-mist-400" />;
  return <CircleDashed size={14} className="text-mist-400" />;
}

function Part({ part, state }: { part: ProofPart; state: Shown }) {
  return (
    <li data-state={state}>
      <button
        type="button"
        onClick={part.onOpen}
        disabled={!part.onOpen}
        className="flex h-full w-full cursor-pointer items-start gap-2 px-4 pb-4 pt-2 text-start outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white disabled:cursor-default disabled:hover:bg-transparent"
      >
        <span className="mt-0.5 shrink-0" aria-hidden>
          <Icon state={state} />
        </span>
        <span className="min-w-0">
          <span className="block text-sm text-mist-200">{part.label}</span>
          <span
            className={cx('tnum block text-xs leading-[18px]', state === 'broken' ? 'text-rose-300' : 'text-mist-400')}
          >
            {words(part, state)}
          </span>
        </span>
      </button>
    </li>
  );
}

function heading(states: Shown[]): string {
  const t = en.signs;
  const broken = states.filter((s) => s === 'broken').length;
  if (broken) return t.differences(broken);
  if (states.some((s) => s === 'stale') || !states.length) return t.notProven;
  return states.every((s) => s === 'proven') ? t.balanced : t.checking;
}

/**
 * The proof line: one still line of light, one part per proof. A part is lit only while the server's
 * proof of it is young enough; the flare burns only when every part is lit.
 */
export function ProofLine({ parts, checked, now }: { parts: ProofPart[]; checked: string; now?: number }) {
  const time = useNow(now);
  const states = parts.map((p) => shownState(p, time));
  const all = states.length > 0 && states.every((s) => s === 'proven');
  const sweep = useSweep(all);
  return (
    <section aria-label={en.signs.proofRegion} className="relative bg-ink-850">
      {all && <span aria-hidden className="horizon-glow" />}
      <div className={cx('horizon', sweep && 'sweep')} aria-hidden>
        {parts.map((p, i) => (
          <span key={p.key} data-state={LINE[states[i] ?? 'stale']} />
        ))}
      </div>
      {all && (
        <span
          aria-hidden
          className="flare flare-live"
          style={{ left: '50%', top: 0, ['--flare-size' as string]: 0.5 }}
        />
      )}
      <div className="relative flex flex-wrap items-baseline gap-x-4 gap-y-1 px-4 pb-1 pt-4">
        <h2 className={cx('text-base leading-6', states.includes('broken') ? 'text-rose-200' : 'text-mist-100')}>
          {heading(states)}
        </h2>
        <span className="tnum ms-auto text-xs text-mist-400">{en.signs.checked(checked)}</span>
      </div>
      <ul className="relative grid grid-cols-1 sm:grid-cols-2 lg:auto-cols-fr lg:grid-flow-col lg:grid-cols-none">
        {parts.map((p, i) => (
          <Part key={p.key} part={p} state={states[i] ?? 'stale'} />
        ))}
      </ul>
    </section>
  );
}
