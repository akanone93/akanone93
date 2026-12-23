/**
 * Proofs: what makes a movement believable, who signed it, and up to which minute the records can
 * be trusted. A lit line is proven, a dashed line is expected, a broken line does not fit.
 */
import { Fragment } from 'react';
import { AlertTriangle, CheckCircle2, CircleDashed, Minus } from 'lucide-react';
import { cx } from './primitives';

/* ---- The proofs of one movement -------------------------------------------------------------- */

export type Proof = { key: string; label: string; by: string; at?: string; state: 'proven' | 'expected' | 'broken' | 'none'; note?: string; onOpen?: () => void };

const SIGN = {
  proven: <CheckCircle2 size={14} className="text-emerald-400" />,
  expected: <CircleDashed size={14} className="text-mist-400" />,
  broken: <AlertTriangle size={14} className="text-rose-500" />,
  none: <Minus size={14} className="text-mist-500" />,
};
const WORD = { proven: 'Proven', expected: 'Expected', broken: 'Does not fit', none: 'Not needed' };

/** The signatures behind one movement, in the order in which they are made. Each one opens what was signed. */
export function ProofStrip({ proofs, label = 'Proofs of this movement' }: { proofs: Proof[]; label?: string }) {
  return (
    <section aria-label={label} className="bg-ink-850">
      <div className="horizon" aria-hidden>
        {proofs.map((p) => (
          <span key={p.key} data-state={p.state} />
        ))}
      </div>
      <ol className="grid grid-cols-1 md:auto-cols-fr md:grid-flow-col md:grid-cols-none">
        {proofs.map((p) => (
          <li key={p.key} className="border-t border-ink-750 first:border-t-0 md:border-t-0">
            <button type="button" onClick={p.onOpen} disabled={!p.onOpen} className="flex h-full w-full cursor-pointer items-start gap-2 px-4 py-3 text-start outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white disabled:cursor-default disabled:hover:bg-transparent">
              <span className="mt-0.5 shrink-0" aria-hidden>{SIGN[p.state]}</span>
              <span className="min-w-0">
                <span className={cx('block text-sm', p.state === 'none' ? 'text-mist-400' : 'text-mist-100')}>{p.label}</span>
                <span className="block text-xs leading-[18px] text-mist-400">{p.by}</span>
                <span className={cx('tnum block text-[11px] leading-4', p.state === 'broken' ? 'text-rose-300' : 'text-mist-500')}>
                  {WORD[p.state]}
                  {p.at && ` · ${p.at}`}
                  {p.note && ` · ${p.note}`}
                </span>
              </span>
            </button>
          </li>
        ))}
      </ol>
    </section>
  );
}

/* ---- The fingerprint of a content ------------------------------------------------------------- */

/** The first 16 characters of a digest in groups of four: two people or two screens can compare them. */
export function Digest({ value, label = 'Fingerprint' }: { value: string; label?: string }) {
  const parts = value.slice(0, 16).match(/.{1,4}/g) ?? [];
  return (
    <span className="inline-flex flex-wrap items-baseline gap-x-3 gap-y-1">
      <span className="text-xs text-mist-400">{label}</span>
      <span className="ltr inline-flex gap-2 font-mono text-sm text-mist-100" aria-label={parts.join(' ')}>
        {parts.map((p, i) => (
          <span key={i} aria-hidden>{p}</span>
        ))}
      </span>
    </span>
  );
}

/* ---- What a taken part did -------------------------------------------------------------------- */

export type LaneSpan = { from: number; to: number; kind: 'taken' | 'stopped' | 'clean'; label: string };
export type LaneMark = { at: number; kind: 'finding' | 'staff' | 'system'; label: string };
export type Lane = { key: string; label: string; note?: string; spans?: LaneSpan[]; marks?: LaneMark[] };

/**
 * Parts of the system over time. The line above is lit up to the last minute in which everything
 * fits. Hatched is the time in which a part was in foreign hands; a frame is the time it stood still.
 */
export function TraceLanes({ lanes, from, to, trusted, ticks, clock, label }: { lanes: Lane[]; from: number; to: number; trusted: number; ticks: number[]; clock: (t: number) => string; label: string }) {
  const x = (t: number) => `${((Math.min(to, Math.max(from, t)) - from) / (to - from)) * 100}%`;
  const word = { taken: 'in foreign hands', stopped: 'stopped', clean: 'new and clean' };
  const events = lanes
    .flatMap((l) => [...(l.spans ?? []).map((s) => ({ at: s.from, lane: l.label, text: `${s.label} until ${clock(s.to)}`, kind: word[s.kind] })), ...(l.marks ?? []).map((m) => ({ at: m.at, lane: l.label, text: m.label, kind: m.kind }))])
    .sort((a, b) => a.at - b.at);
  return (
    <figure className="bg-ink-850 px-4 pb-4 pt-5 sm:px-5">
      <div className="ltr hidden md:block" role="img" aria-label={`${label}. Everything fits until ${clock(trusted)}. ${events.map((e) => `${clock(e.at)} ${e.lane}: ${e.text}`).join('; ')}.`}>
        <div className="grid grid-cols-[168px_minmax(0,1fr)]">
          <span />
          <div className="relative h-10">
            {ticks.map((t) => (
              <span key={t} className="tnum absolute top-0 -translate-x-1/2 text-[11px] text-mist-400" style={{ left: x(t) }}>{clock(t)}</span>
            ))}
            <span className="absolute inset-x-0 bottom-2 h-px bg-ink-600" />
            <span className="absolute bottom-2 left-0 h-px bg-[rgba(166,200,255,0.7)] shadow-[0_0_12px_0_rgba(69,137,255,0.6)]" style={{ width: x(trusted) }} />
            <span className="flare" style={{ left: x(trusted), top: 31, ['--flare-size' as string]: 0.4 }} />
          </div>
          {lanes.map((l) => (
            <Fragment key={l.key}>
              <div className="border-t border-ink-750 py-3 pe-4">
                <div className="truncate text-sm text-mist-100">{l.label}</div>
                {l.note && <div className="truncate text-[11px] text-mist-500">{l.note}</div>}
              </div>
              <div className="relative min-h-[52px] border-t border-ink-750">
                <span className="absolute inset-y-0 w-px bg-accent/50" style={{ left: x(trusted) }} />
                {(l.spans ?? []).map((s, i) => (
                  <span key={i} title={`${s.label}, ${clock(s.from)} to ${clock(s.to)}`} className={cx('absolute top-1/2 h-3 -translate-y-1/2', s.kind === 'taken' && 'hatch bg-ink-750 [--hatch:#fa4d56]', s.kind === 'stopped' && 'shadow-[inset_0_0_0_1.5px_#8d8d8d]', s.kind === 'clean' && 'bg-mist-500')} style={{ left: x(s.from), width: `calc(${x(s.to)} - ${x(s.from)})` }} />
                ))}
                {(l.marks ?? []).map((m, i) => (
                  <span key={i} title={`${clock(m.at)}, ${m.label}`} className={cx('absolute top-1/2 size-[9px] -translate-x-1/2 -translate-y-1/2 outline outline-2 outline-ink-850', m.kind === 'finding' && 'rotate-45 bg-rose-500', m.kind === 'staff' && 'bg-mist-100', m.kind === 'system' && 'border border-mist-300 bg-ink-850')} style={{ left: x(m.at) }} />
                ))}
              </div>
            </Fragment>
          ))}
        </div>
      </div>
      <figcaption className="hidden flex-wrap gap-x-5 gap-y-1 pt-3 text-[11px] text-mist-400 md:flex">
        <span className="flex items-center gap-2"><span className="h-px w-5 bg-[rgba(166,200,255,0.8)]" />Everything fits until {clock(trusted)}</span>
        <span className="flex items-center gap-2"><span className="hatch h-2.5 w-5 bg-ink-750 [--hatch:#fa4d56]" />In foreign hands</span>
        <span className="flex items-center gap-2"><span className="h-2.5 w-5 shadow-[inset_0_0_0_1.5px_#8d8d8d]" />Stopped</span>
        <span className="flex items-center gap-2"><span className="h-2.5 w-5 bg-mist-500" />New and clean</span>
        <span className="flex items-center gap-2"><span className="size-2 rotate-45 bg-rose-500" />Finding</span>
        <span className="flex items-center gap-2"><span className="size-2 bg-mist-100" />Person</span>
        <span className="flex items-center gap-2"><span className="size-2 border border-mist-300" />Software</span>
      </figcaption>
      <ol className="divide-y divide-ink-750 md:sr-only">
        {events.map((e, i) => (
          <li key={i} className="flex gap-4 py-2.5 text-sm">
            <span className="tnum shrink-0 text-mist-400">{clock(e.at)}</span>
            <span className="min-w-0"><span className="block text-mist-100">{e.lane}</span><span className="block text-xs text-mist-400">{e.text}</span></span>
          </li>
        ))}
      </ol>
    </figure>
  );
}
