/**
 * Flow: the road of the money through accounts and networks, and the business day as a rail.
 */
import { Fragment, useEffect, useRef, useState, type ReactNode } from 'react';
import { Check as CheckIcon, CornerUpLeft, X, type LucideIcon } from 'lucide-react';
import { cx } from './primitives';

/* ---- The road of the money --------------------------------------------------------------- */

export type Stop = { key: string; icon: LucideIcon; title: ReactNode; sub?: ReactNode; amount?: ReactNode; held?: boolean };
export type Leg = { state: 'done' | 'running' | 'waiting' | 'failed' | 'returned'; label: string; time?: string };

function LegLine({ leg }: { leg: Leg }) {
  // A light travels the leg once, at the moment it is done. Nothing moves when the page opens.
  const [run, setRun] = useState(false);
  const was = useRef(leg.state);
  useEffect(() => {
    if (leg.state === 'done' && was.current !== 'done') {
      setRun(true);
      const t = setTimeout(() => setRun(false), 800);
      was.current = leg.state;
      return () => clearTimeout(t);
    }
    was.current = leg.state;
  }, [leg.state]);
  const sign = { done: <CheckIcon size={12} className="text-emerald-400" />, running: null, waiting: null, failed: <X size={12} className="text-rose-500" />, returned: <CornerUpLeft size={12} className="text-amber-400" /> }[leg.state];
  return (
    <li className="relative flex min-h-12 items-center gap-3 ps-[19px] md:min-h-0 md:min-w-[72px] md:flex-1 md:flex-col md:items-stretch md:gap-0 md:ps-0 md:pt-[19px]">
      <span
        aria-hidden
        className={cx(
          'absolute inset-y-0 start-[19px] w-[2px] md:relative md:inset-auto md:block md:h-[2px] md:w-full',
          leg.state === 'done' && 'bg-mist-500',
          leg.state === 'returned' && 'bg-amber-400/70',
          leg.state === 'waiting' && 'border-s border-dashed border-ink-500 md:border-s-0 md:border-t',
          leg.state === 'failed' && 'bg-[linear-gradient(90deg,#fa4d56_0_38%,transparent_38%_62%,#525252_62%)]',
          leg.state === 'running' && 'leg-flow max-md:bg-accent max-md:[background-image:none]',
        )}
      >
        {run && (
          <span className="comet max-md:hidden">
            <span className="flare" style={{ left: 0, top: 0, ['--flare-size' as string]: 0.4 }} />
          </span>
        )}
      </span>
      <span className="ps-5 md:px-2 md:pt-2 md:text-center">
        <span className="flex items-center gap-1 text-xs text-mist-300 md:justify-center">
          {sign}
          {leg.label}
        </span>
        {leg.time && <span className="tnum block text-[11px] text-mist-500">{leg.time}</span>}
      </span>
    </li>
  );
}

/** From where to where, through what, and how far the money has come. */
export function MoneyPath({ stops, legs, label }: { stops: Stop[]; legs: Leg[]; label: string }) {
  return (
    <ol aria-label={label} className="flex flex-col md:flex-row md:items-start">
      {stops.map((s, i) => (
        <Fragment key={s.key}>
          <li className="flex items-center gap-3 md:w-[148px] md:flex-col md:items-center md:gap-0 md:text-center">
            <span className={cx('relative flex size-10 shrink-0 items-center justify-center text-mist-100', s.held ? 'hatch bg-ink-750' : 'bg-ink-750')}>
              <s.icon size={18} strokeWidth={1.6} aria-hidden />
            </span>
            <span className="min-w-0 md:mt-3 md:w-full">
              <span className="block truncate text-sm text-mist-100">{s.title}</span>
              {s.sub && <span className="block truncate text-xs text-mist-400">{s.sub}</span>}
              {s.amount && <span className="mt-1 block text-sm">{s.amount}</span>}
            </span>
          </li>
          {legs[i] && <LegLine leg={legs[i]} />}
        </Fragment>
      ))}
    </ol>
  );
}

/* ---- The business day ----------------------------------------------------------------------- */

export type DayMark = { at: number; label: string; time: string; state: 'done' | 'next' | 'later' | 'missed' };

/** One business day from opening to closing: what has run, what is next, where the day stands now. */
export function DayRail({ marks, now, nowLabel, windows = [], label }: { marks: DayMark[]; now: number; nowLabel: string; windows?: { from: number; to: number; label: string }[]; label: string }) {
  const pct = (h: number) => `${(h / 24) * 100}%`;
  // Where the rail is wider than the screen, it opens at the present.
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const b = box.current;
    if (b && b.scrollWidth > b.clientWidth + 48) b.scrollLeft = (now / 24) * b.scrollWidth - b.clientWidth / 2;
  }, [now]);
  return (
    <div ref={box} tabIndex={0} role="group" aria-label={label} className="no-bar overflow-x-auto bg-ink-850 outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
      <div role="img" aria-label={`${label}: ${marks.map((m) => `${m.time} ${m.label}, ${m.state}`).join('; ')}. Now ${nowLabel}.`} className="relative h-[96px] min-w-[720px] px-4">
        <div className="absolute inset-x-12 top-[46px] h-[2px] bg-ink-600">
          <span className="absolute inset-y-0 start-0 bg-mist-500" style={{ width: pct(now) }} />
          {windows.map((w) => (
            <span key={w.label} title={w.label} className="hatch absolute -top-[5px] h-3 bg-ink-750" style={{ insetInlineStart: pct(w.from), width: pct(w.to - w.from) }} />
          ))}
          {Array.from({ length: 9 }, (_, i) => i).filter((i) => Math.abs(i * 3 - now) > 1).map((i) => (
            <span key={i} className="tnum absolute top-3 -translate-x-1/2 text-[10px] text-mist-500 rtl:translate-x-1/2" style={{ insetInlineStart: pct(i * 3) }}>
              {String(i * 3).padStart(2, '0')}
            </span>
          ))}
          {marks.map((m) => (
            <span key={m.time + m.label} className="absolute top-1/2" style={{ insetInlineStart: pct(m.at) }}>
              <span className={cx('absolute -start-[4.5px] -top-[4.5px] size-[9px]', m.state === 'done' && 'bg-mist-300', m.state === 'next' && 'bg-ink-850 shadow-[inset_0_0_0_2px_#4589ff]', m.state === 'later' && 'border border-ink-500 bg-ink-850', m.state === 'missed' && 'rotate-45 bg-rose-500')} />
              <span className="absolute bottom-3 w-28 -translate-x-1/2 text-center rtl:translate-x-1/2">
                <span className={cx('block truncate text-xs', m.state === 'missed' ? 'text-rose-200' : m.state === 'later' ? 'text-mist-500' : 'text-mist-200')}>{m.label}</span>
                <span className="tnum block text-[10px] text-mist-500">{m.time}</span>
              </span>
            </span>
          ))}
          <span className="absolute -top-2 h-[18px] w-px bg-accent" style={{ insetInlineStart: pct(now) }}>
            <span className="tnum absolute top-[26px] -translate-x-1/2 whitespace-nowrap bg-accent-strong px-1.5 text-[10px] leading-4 text-white rtl:translate-x-1/2">{nowLabel}</span>
          </span>
        </div>
      </div>
    </div>
  );
}
