// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

export type LaneSpan = { from: number; to: number; kind: 'taken' | 'stopped' | 'clean'; label: string };
export type LaneMark = { at: number; kind: 'finding' | 'staff' | 'system'; label: string };
export type Lane = { key: string; label: string; note?: string; spans?: LaneSpan[]; marks?: LaneMark[] };

type At = (t: number) => string;

function eventsOf(lanes: Lane[], clock: At) {
  return lanes
    .flatMap((l) => [
      ...(l.spans ?? []).map((s) => ({
        at: s.from,
        lane: l.label,
        text: en.proof.until(s.label, clock(s.to)),
        kind: en.proof.kind[s.kind],
      })),
      ...(l.marks ?? []).map((m) => ({ at: m.at, lane: l.label, text: m.label, kind: m.kind })),
    ])
    .sort((a, b) => a.at - b.at);
}

function LaneRow({ lane: l, x, trusted, clock }: { lane: Lane; x: At; trusted: number; clock: At }) {
  return (
    <>
      <div className="border-t border-ink-750 py-3 pe-4">
        <div className="truncate text-sm text-mist-100">{l.label}</div>
        {l.note && <div className="truncate text-[11px] text-mist-500">{l.note}</div>}
      </div>
      <div className="relative min-h-[52px] border-t border-ink-750">
        <span className="absolute inset-y-0 w-px bg-accent/50" style={{ left: x(trusted) }} />
        {(l.spans ?? []).map((s) => (
          <span
            key={`${s.from}-${s.label}`}
            title={en.proof.span(s.label, clock(s.from), clock(s.to))}
            className={cx(
              'absolute top-1/2 h-3 -translate-y-1/2',
              s.kind === 'taken' && 'hatch bg-ink-750 [--hatch:#fa4d56]',
              s.kind === 'stopped' && 'border border-mist-400',
              s.kind === 'clean' && 'bg-mist-500',
            )}
            style={{ left: x(s.from), width: `calc(${x(s.to)} - ${x(s.from)})` }}
          />
        ))}
        {(l.marks ?? []).map((m) => (
          <span
            key={`${m.at}-${m.label}`}
            title={`${clock(m.at)}, ${m.label}`}
            className={cx(
              'absolute top-1/2 size-[9px] -translate-x-1/2 -translate-y-1/2 outline outline-2 outline-ink-850',
              m.kind === 'finding' && 'rotate-45 bg-rose-500',
              m.kind === 'staff' && 'bg-mist-100',
              m.kind === 'system' && 'border border-mist-300 bg-ink-850',
            )}
            style={{ left: x(m.at) }}
          />
        ))}
      </div>
    </>
  );
}

function Axis({ ticks, trusted, x, clock }: { ticks: number[]; trusted: number; x: At; clock: At }) {
  return (
    <div className="relative h-10">
      {ticks.map((t) => (
        <span key={t} className="tnum absolute top-0 -translate-x-1/2 text-[11px] text-mist-400" style={{ left: x(t) }}>
          {clock(t)}
        </span>
      ))}
      <span className="absolute inset-x-0 bottom-2 h-px bg-ink-600" />
      <span className="horizon absolute bottom-2 left-0" style={{ width: x(trusted) }}>
        <span data-state="proven" />
      </span>
      <span className="flare" style={{ left: x(trusted), top: 31, ['--flare-size' as string]: 0.4 }} />
    </div>
  );
}

function Legend({ trusted, clock }: { trusted: number; clock: At }) {
  return (
    <figcaption className="hidden flex-wrap gap-x-5 gap-y-1 pt-3 text-[11px] text-mist-400 md:flex">
      <span className="flex items-center gap-2">
        <span className="horizon w-5">
          <span data-state="proven" />
        </span>
        {en.proof.fits(clock(trusted))}
      </span>
      <span className="flex items-center gap-2">
        <span className="hatch h-2.5 w-5 bg-ink-750 [--hatch:#fa4d56]" />
        {en.proof.legend.taken}
      </span>
      <span className="flex items-center gap-2">
        <span className="h-2.5 w-5 border border-mist-400" />
        {en.proof.legend.stopped}
      </span>
      <span className="flex items-center gap-2">
        <span className="h-2.5 w-5 bg-mist-500" />
        {en.proof.legend.clean}
      </span>
      <span className="flex items-center gap-2">
        <span className="size-2 rotate-45 bg-rose-500" />
        {en.proof.legend.finding}
      </span>
      <span className="flex items-center gap-2">
        <span className="size-2 bg-mist-100" />
        {en.proof.legend.staff}
      </span>
      <span className="flex items-center gap-2">
        <span className="size-2 border border-mist-300" />
        {en.proof.legend.system}
      </span>
    </figcaption>
  );
}

/**
 * Parts of the system over time. The line above is lit up to the last minute in which everything
 * fits. Hatched is the time in which a part was in foreign hands; a frame is the time it stood still.
 */
export function TraceLanes({
  lanes,
  from,
  to,
  trusted,
  ticks,
  clock,
  label,
}: {
  lanes: Lane[];
  from: number;
  to: number;
  trusted: number;
  ticks: number[];
  clock: (t: number) => string;
  label: string;
}) {
  const x = (t: number) => `${((Math.min(to, Math.max(from, t)) - from) / (to - from)) * 100}%`;
  const events = eventsOf(lanes, clock);
  return (
    <figure className="bg-ink-850 px-4 pb-4 pt-5 sm:px-5">
      <div
        className="ltr hidden md:block"
        role="img"
        aria-label={en.proof.summary(
          label,
          clock(trusted),
          events.map((e) => `${clock(e.at)} ${e.lane}: ${e.text}`).join('; '),
        )}
      >
        <div className="grid grid-cols-[168px_minmax(0,1fr)]">
          <span />
          <Axis ticks={ticks} trusted={trusted} x={x} clock={clock} />
          {lanes.map((l) => (
            <LaneRow key={l.key} lane={l} x={x} trusted={trusted} clock={clock} />
          ))}
        </div>
      </div>
      <Legend trusted={trusted} clock={clock} />
      <ol className="divide-y divide-ink-750 md:sr-only">
        {events.map((e) => (
          <li key={`${e.at}-${e.lane}-${e.text}`} className="flex gap-4 py-2.5 text-sm">
            <span className="tnum shrink-0 text-mist-400">{clock(e.at)}</span>
            <span className="min-w-0">
              <span className="block text-mist-100">{e.lane}</span>
              <span className="block text-xs text-mist-400">{e.text}</span>
            </span>
          </li>
        ))}
      </ol>
    </figure>
  );
}
