/**
 * The frame of the safety console and the service level. The console is another program on another
 * address. A hatched band at the top edge and the missing find box tell the two apart at a glance.
 */
import { type ReactNode } from 'react';
import { NavLink } from 'react-router';
import { OctagonX, type LucideIcon } from 'lucide-react';
import { cx } from '../ui/primitives';

/* ---- Service level ----------------------------------------------------------------------------- */

export type Level = 'normal' | 'tightened' | 'safe' | 'read_only' | 'closed';
export const LEVELS: { key: Level; label: string; line: string }[] = [
  { key: 'normal', label: 'Normal', line: 'Everything works' },
  { key: 'tightened', label: 'Tightened', line: 'Lower limits, more checks' },
  { key: 'safe', label: 'Safe', line: 'Only payments inside' },
  { key: 'read_only', label: 'Reading only', line: 'No payment, no change' },
  { key: 'closed', label: 'Closed', line: 'A notice, nothing else' },
];

/** The five levels side by side; the present one is inverse. The further right, the less is open. */
export function LevelScale({ value, onPick }: { value: Level; onPick?: (l: Level) => void }) {
  const at = LEVELS.findIndex((l) => l.key === value);
  return (
    <ol className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-5" aria-label={`Service level: ${LEVELS[at].label}`}>
      {LEVELS.map((l, i) => {
        const inner = (
          <>
            <span className="flex h-2 gap-[2px]" aria-hidden>
              {Array.from({ length: 4 }, (_, k) => <span key={k} className={cx('flex-1', k < 4 - i ? (i === at ? 'bg-accent-strong' : 'bg-mist-500') : 'hatch')} style={{ ['--hatch' as string]: i === at ? '#6f6f6f' : '#525252' }} />)}
            </span>
            <span className={cx('mt-3 block text-sm', i === at ? 'font-medium text-ink-900' : 'text-mist-200')}>{l.label}</span>
            <span className={cx('block text-xs', i === at ? 'text-ink-700' : 'text-mist-400')}>{l.line}</span>
          </>
        );
        const look = cx('block h-full w-full p-4 text-start', i === at ? 'bg-mist-100' : 'bg-ink-850');
        return (
          <li key={l.key} aria-current={i === at ? 'step' : undefined}>
            {onPick && i !== at ? <button type="button" onClick={() => onPick(l.key)} className={cx(look, 'cursor-pointer outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white')}>{inner}</button> : <span className={look}>{inner}</span>}
          </li>
        );
      })}
    </ol>
  );
}

/** Under the header of every page while the level is not normal. It cannot be closed. */
export function LevelBar({ level, since, waits, reason, action }: { level: Level; since: string; waits: string; reason: string; action?: ReactNode }) {
  if (level === 'normal') return null;
  const l = LEVELS.find((x) => x.key === level)!;
  return (
    <div role="status" className="sticky top-12 z-30 flex border-b border-ink-750 bg-ink-850">
      <span aria-hidden className="hatch w-4 shrink-0 bg-ink-750 [--hatch:#f1c21b]" />
      <div className="flex min-w-0 flex-1 flex-wrap items-center gap-x-4 gap-y-1 px-4 py-2 text-sm">
        <span className="font-semibold text-mist-100">{l.label}</span>
        <span className="text-mist-300">{waits}</span>
        <span className="tnum text-xs text-mist-400">Since {since}, {reason}</span>
        {action && <span className="ms-auto">{action}</span>}
      </div>
    </div>
  );
}

/* ---- Frame of the console ------------------------------------------------------------------------- */

export type SafetyItem = { to: string; label: string; icon: LucideIcon; count?: number; end?: boolean };

/** One screen, one list of pages, one action in the middle that is always there: stop. */
export function SafetyFrame({ institution, items, person, onStop, children }: { institution: string; items: SafetyItem[]; person: string; onStop: () => void; children: ReactNode }) {
  const row = 'relative flex shrink-0 items-center gap-3 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white';
  return (
    <>
      <header className="sticky top-0 z-40 border-b border-ink-750 bg-ink-900">
        <div aria-hidden className="hatch h-[5px] [--hatch:#c6c6c6]" />
        <div className="grid h-[43px] grid-cols-[minmax(max-content,1fr)_auto_minmax(max-content,1fr)] items-center">
          <div className="flex items-baseline gap-3 ps-4 text-sm">
            <span className="font-semibold text-mist-100">Safety</span>
            <span className="hidden text-mist-400 sm:inline">{institution}</span>
          </div>
          <button type="button" onClick={onStop} className="flex h-8 cursor-pointer items-center gap-3 px-4 text-sm text-white shadow-[inset_0_0_0_1px_#ffffff] outline-none hover:bg-mist-100 hover:text-ink-900 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white">
            Stop something<OctagonX size={15} aria-hidden />
          </button>
          <div className="truncate pe-4 text-end text-xs text-mist-400"><span className="hidden md:inline">{person}</span></div>
        </div>
      </header>
      <div className="grid min-h-[calc(100dvh-48px)] grid-cols-1 lg:grid-cols-[216px_minmax(0,1fr)]">
        <nav aria-label="Safety" className="no-bar sticky top-12 z-20 flex overflow-x-auto border-b border-ink-750 bg-ink-900 lg:h-[calc(100dvh-48px)] lg:flex-col lg:border-b-0 lg:border-e lg:py-2">
          {items.map((i) => (
            <NavLink key={i.to} to={i.to} end={i.end} className={({ isActive }) => cx(row, 'h-11 px-4 lg:h-10', isActive ? 'font-semibold text-mist-100 after:absolute after:inset-x-4 after:bottom-0 after:h-[3px] after:bg-accent lg:bg-ink-750 lg:after:hidden lg:before:absolute lg:before:inset-y-0 lg:before:start-0 lg:before:w-[3px] lg:before:bg-accent' : 'text-mist-300 hover:bg-ink-800 hover:text-mist-100')}>
              <i.icon size={16} strokeWidth={1.75} aria-hidden />
              <span className="lg:flex-1">{i.label}</span>
              {!!i.count && <span className="tnum text-xs text-mist-400">{i.count}</span>}
            </NavLink>
          ))}
        </nav>
        <main className="min-w-0 px-4 pb-12 pt-5 sm:px-6 lg:px-8 lg:pt-6">{children}</main>
      </div>
    </>
  );
}
