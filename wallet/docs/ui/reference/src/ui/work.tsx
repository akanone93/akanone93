/**
 * Work: queues, decisions, second persons, evidence. A person decides here about somebody
 * else's money, so every part answers three questions: what is it, what happens if I say
 * yes, and who else has to agree.
 */
import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { Popover } from '@base-ui/react/popover';
import { AlertTriangle, ArrowRight, Check as CheckIcon, Clock, Eye, EyeOff, KeyRound, Lock, Minus, UserCheck, UserRound, UserX, X } from 'lucide-react';
import { Button, Tag, cx, type TagColor } from './primitives';

/* ---- Keys --------------------------------------------------------------------------- */

/** A key as printed on the keyboard, beside the action it starts. */
export function Key({ children }: { children: ReactNode }) {
  return <kbd className="key">{children}</kbd>;
}

/** Runs an action on a single key, never while a field has the focus or a modifier is held. */
export function useKeys(map: Record<string, () => void>, on = true) {
  const ref = useRef(map);
  ref.current = map;
  useEffect(() => {
    if (!on) return;
    const f = (e: globalThis.KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (e.ctrlKey || e.metaKey || e.altKey || t?.closest('input, textarea, select, [contenteditable], [role="dialog"], [role="alertdialog"]')) return;
      const run = ref.current[e.key.toLowerCase()];
      if (!run) return;
      e.preventDefault();
      run();
    };
    window.addEventListener('keydown', f);
    return () => window.removeEventListener('keydown', f);
  }, [on]);
}

/* ---- Time left ------------------------------------------------------------------------ */

export type Urgency = 'calm' | 'soon' | 'late';

/** Time left in words, with a sign for its urgency: a clock, a triangle, a filled triangle. */
export function Deadline({ text, urgency = 'calm', className }: { text: string; urgency?: Urgency; className?: string }) {
  return (
    <span className={cx('tnum inline-flex items-center gap-1.5 whitespace-nowrap text-xs', urgency === 'late' ? 'text-rose-300' : urgency === 'soon' ? 'text-amber-200' : 'text-mist-400', className)}>
      {urgency === 'calm' ? <Clock size={12} aria-hidden /> : <AlertTriangle size={12} aria-hidden fill={urgency === 'late' ? 'currentColor' : 'none'} fillOpacity={0.35} />}
      {text}
    </span>
  );
}

/* ---- Queue ----------------------------------------------------------------------------- */

export type QueueItem = { id: string; kind: string; title: ReactNode; meta?: ReactNode; amount?: ReactNode; deadline: string; urgency?: Urgency; takenBy?: string; done?: boolean };

/** The list beside the case. Up and down (or J and K) move, and the case follows at once. */
export function QueueList({ items, value, onChange, label }: { items: QueueItem[]; value: string; onChange: (id: string) => void; label: string }) {
  const box = useRef<HTMLUListElement>(null);
  const id = useId();
  const move = (d: number) => {
    const i = items.findIndex((x) => x.id === value);
    const n = items[Math.min(items.length - 1, Math.max(0, i + d))];
    if (n) {
      onChange(n.id);
      box.current?.querySelector(`[data-id="${n.id}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };
  useKeys({ j: () => move(1), k: () => move(-1) });
  const onKey = (e: KeyboardEvent) => {
    const d = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (d) {
      e.preventDefault();
      move(d);
    }
  };
  return (
    <ul ref={box} role="listbox" aria-label={label} aria-activedescendant={`${id}-${value}`} tabIndex={0} onKeyDown={onKey} className="divide-y divide-ink-750 outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
      {items.map((it) => {
        const on = it.id === value;
        return (
          <li
            key={it.id}
            id={`${id}-${it.id}`}
            data-id={it.id}
            role="option"
            aria-selected={on}
            onClick={() => onChange(it.id)}
            className={cx('relative cursor-pointer px-4 py-3', on ? 'bg-ink-750 before:absolute before:inset-y-0 before:start-0 before:w-[3px] before:bg-accent' : 'hover:bg-ink-800', it.done && 'opacity-55')}
          >
            <div className="flex items-center gap-2 text-xs text-mist-400">
              <span className="flex-1 truncate">{it.kind}</span>
              <Deadline text={it.deadline} urgency={it.urgency} />
            </div>
            <div className="mt-1 flex items-baseline gap-3">
              <span className="min-w-0 flex-1 truncate text-sm text-mist-100">{it.title}</span>
              {it.amount}
            </div>
            {(it.meta || it.takenBy) && (
              <div className="mt-0.5 flex items-center gap-2 text-xs text-mist-400">
                <span className="min-w-0 flex-1 truncate">{it.meta}</span>
                {it.takenBy && (
                  <span className="inline-flex shrink-0 items-center gap-1 text-mist-300">
                    <UserRound size={11} aria-hidden /> {it.takenBy}
                  </span>
                )}
              </div>
            )}
          </li>
        );
      })}
    </ul>
  );
}

/**
 * The workbench: the queue, the case, and what is known around it, each with its own scroll.
 * On a tablet the surroundings move under the case; on a phone the queue is a page of its own.
 */
export function Workbench({ title, head, list, children, side, dock, showList = false }: { title: string; head: ReactNode; list: ReactNode; children: ReactNode; side?: ReactNode; dock?: ReactNode; showList?: boolean }) {
  return (
    <div className="grid min-h-[calc(100dvh-48px)] grid-cols-1 lg:h-[calc(100dvh-48px)] lg:grid-cols-[336px_minmax(0,1fr)] lg:overflow-hidden">
      <h1 className="sr-only">{title}</h1>
      <section aria-label={title} className={cx('min-h-0 border-e border-ink-750 bg-ink-850 lg:flex lg:flex-col', showList ? 'flex flex-col' : 'hidden')}>
        <div className="shrink-0 border-b border-ink-750 px-4 py-4">{head}</div>
        <div className="scroll-thin min-h-0 flex-1 overflow-y-auto">{list}</div>
      </section>
      <section aria-label="Open case" className={cx('min-h-0 min-w-0 flex-col lg:flex', showList ? 'hidden' : 'flex')}>
        <div className="scroll-thin min-h-0 flex-1 overflow-y-auto">
          <div className={cx('grid min-h-full grid-cols-1', !!side && 'xl:grid-cols-[minmax(0,1fr)_320px]')}>
            <div className="min-w-0 px-4 py-5 sm:px-6 lg:px-8 lg:py-6">{children}</div>
            {side && <aside className="border-t border-ink-750 bg-ink-850/50 px-4 py-5 sm:px-6 xl:border-s xl:border-t-0 xl:px-5 xl:py-6">{side}</aside>}
          </div>
        </div>
        {dock}
      </section>
    </div>
  );
}

/**
 * The bar at the foot of a case: the question, what will happen, and the answers with their keys.
 * While `signing` is set it shows the one sentence that is being signed and waits for the security
 * key. For decisions of one person whose whole content is on the page; all others use `SignSheet`.
 */
export function DecisionDock({ question, effect, signing, children }: { question: ReactNode; effect: ReactNode; signing?: { says: ReactNode; onStop: () => void } | null; children: ReactNode }) {
  useEffect(() => {
    if (!signing) return;
    const stop = (e: { key: string }) => e.key === 'Escape' && signing.onStop();
    window.addEventListener('keydown', stop);
    return () => window.removeEventListener('keydown', stop);
  }, [signing]);
  if (signing) {
    return (
      <div className="edge-flare sticky bottom-0 z-20 shrink-0 border-t border-ink-700 bg-ink-850 px-4 py-3 shadow-[0_-8px_24px_rgba(0,0,0,0.35)] sm:px-6 lg:px-8">
        <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
          <KeyRound size={20} strokeWidth={1.5} aria-hidden className="shrink-0 text-accent" />
          <div role="status" className="min-w-[200px] flex-1">
            <div className="text-sm font-semibold text-mist-100">Touch your key</div>
            <div className="mt-0.5 text-xs leading-[18px] text-mist-300">{signing.says}</div>
          </div>
          <Button variant="ghost" onClick={signing.onStop} className="gap-3">Stop<span aria-hidden className="key">Esc</span></Button>
        </div>
      </div>
    );
  }
  return (
    <div className="edge-flare sticky bottom-0 z-20 shrink-0 border-t border-ink-700 bg-ink-850 px-4 py-3 shadow-[0_-8px_24px_rgba(0,0,0,0.35)] sm:px-6 lg:px-8">
      <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
        <div className="min-w-[240px] flex-1">
          <div className="text-sm font-semibold text-mist-100">{question}</div>
          <div className="mt-0.5 text-xs leading-[18px] text-mist-400">{effect}</div>
        </div>
        <div className="flex flex-wrap items-center gap-2">{children}</div>
      </div>
    </div>
  );
}

export function DockAction({ label, k, variant = 'soft', onClick, disabled }: { label: string; k?: string; variant?: 'primary' | 'soft' | 'danger' | 'ghost'; onClick?: () => void; disabled?: boolean }) {
  return (
    <Button variant={variant} onClick={onClick} disabled={disabled} className="gap-3">
      {label}
      {k && <span aria-hidden className={cx('key', (variant === 'primary' || variant === 'danger') && 'bg-white/15 text-white')}>{k}</span>}
    </Button>
  );
}

/* ---- Second persons ----------------------------------------------------------------------- */

export type Voter = { name: string; role: string; state: 'asked' | 'yes' | 'no' | 'waiting' | 'barred'; at?: string; note?: string };

/**
 * How many people have agreed, as a ring with one part per person needed. The ring closes when
 * the last one agrees: a still light stays on it, because from then on the decision stands.
 */
export function Quorum({ need, voters, title = 'Agreement' }: { need: number; voters: Voter[]; title?: string }) {
  const yes = voters.filter((v) => v.state === 'yes').length;
  const no = voters.some((v) => v.state === 'no');
  const done = yes >= need && !no;
  const R = 34;
  const C = 2 * Math.PI * R;
  const gap = need > 1 ? 5 : 0;
  const part = C / need - gap;
  const icon = { asked: UserRound, yes: UserCheck, no: UserX, waiting: Clock, barred: Minus };
  const word = { asked: 'Asked for it', yes: 'Agreed', no: 'Declined', waiting: 'Can decide', barred: 'Cannot decide' };
  return (
    <section aria-label={title}>
      <div className="flex items-center gap-5">
        <div className="relative size-[88px] shrink-0">
          <svg viewBox="0 0 88 88" className="size-full -rotate-90" role="img" aria-label={`${yes} of ${need} people have agreed${no ? ', one has declined' : ''}`}>
            {Array.from({ length: need }, (_, i) => (
              <circle key={i} cx="44" cy="44" r={R} fill="none" strokeWidth="6" stroke={no ? '#525252' : i < yes ? '#4589ff' : '#393939'} strokeDasharray={`${part} ${C - part}`} strokeDashoffset={-(i * (part + gap))} className="transition-[stroke] duration-500" />
            ))}
          </svg>
          <span className="tnum absolute inset-0 flex items-center justify-center text-lg font-light text-mist-100">
            {yes}
            <span className="mx-1 text-xs text-mist-500">of</span>
            {need}
          </span>
          {done && <span aria-hidden key={yes} className="flare" style={{ left: '50%', top: 10, ['--flare-size' as string]: 0.42 }} />}
        </div>
        <div className="min-w-0">
          <div className="text-base leading-6 text-mist-100">{no ? 'Declined' : done ? 'Everyone needed has agreed' : `${need - yes} more ${need - yes === 1 ? 'person' : 'people'} needed`}</div>
          <p className="mt-0.5 text-xs leading-[18px] text-mist-400">The person who asked never counts. Nobody can agree twice.</p>
        </div>
      </div>
      <ul className="mt-4 divide-y divide-ink-750 border-y border-ink-750">
        {voters.map((v) => {
          const I = icon[v.state];
          return (
            <li key={v.name} className="flex items-start gap-3 py-2.5 text-sm">
              <I size={15} aria-hidden className={cx('mt-0.5 shrink-0', v.state === 'yes' ? 'text-accent' : v.state === 'no' ? 'text-rose-400' : 'text-mist-500')} />
              <span className="min-w-0 flex-1">
                <span className={v.state === 'barred' ? 'text-mist-500' : 'text-mist-100'}>{v.name}</span>
                <span className="block text-xs text-mist-400">{v.note ?? v.role}</span>
              </span>
              <span className="tnum shrink-0 text-end text-xs text-mist-400">
                {word[v.state]}
                {v.at && <span className="block text-mist-500">{v.at}</span>}
              </span>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/* ---- What changes ---------------------------------------------------------------------------- */

export type DiffRow = { label: string; before?: ReactNode; after?: ReactNode; note?: ReactNode };

/** Before and after, line by line. Only what changes is shown; the rest is counted. */
export function Diff({ rows, same, caption }: { rows: DiffRow[]; same?: number; caption: string }) {
  return (
    <div className="bg-ink-850">
      <ul className="divide-y divide-ink-750 md:hidden">
        {rows.map((r) => (
          <li key={r.label} className="px-4 py-3 text-sm">
            <div className="text-mist-300">{r.label}</div>
            {r.note && <div className="text-xs text-mist-500">{r.note}</div>}
            <div className="tnum mt-1 flex flex-wrap items-center gap-x-2 text-mist-100">
              <span className={cx(r.before === undefined ? 'text-mist-500' : 'text-mist-400', r.before !== undefined && r.after !== undefined && 'line-through decoration-ink-500')}>{r.before ?? 'Not set'}</span>
              <ArrowRight size={14} aria-hidden className="text-accent" />
              {r.after ?? <span className="text-mist-400">Removed</span>}
            </div>
          </li>
        ))}
      </ul>
      <table className="hidden w-full border-collapse text-start text-sm md:table">
        <caption className="sr-only">{caption}</caption>
        <thead className="bg-ink-750 text-xs text-mist-300">
          <tr>
            <th scope="col" className="h-10 w-[34%] px-4 text-start font-normal">What</th>
            <th scope="col" className="h-10 w-[30%] px-4 text-start font-normal">Now</th>
            <th scope="col" className="h-10 px-4 text-start font-normal">After</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.label} className="border-t border-ink-750 align-top first:border-t-0">
              <th scope="row" className="px-4 py-3 text-start font-normal text-mist-300">
                {r.label}
                {r.note && <span className="mt-0.5 block text-xs text-mist-500">{r.note}</span>}
              </th>
              <td className="tnum px-4 py-3 text-mist-400">{r.before === undefined ? <span className="text-mist-500">Not set</span> : <span className={cx(r.after !== undefined && 'decoration-ink-500 line-through')}>{r.before}</span>}</td>
              <td className="tnum px-4 py-3 text-mist-100">
                <span className="flex items-start gap-2">
                  <ArrowRight size={14} aria-hidden className="mt-[3px] shrink-0 text-accent" />
                  {r.after === undefined ? <span className="text-mist-400">Removed</span> : <span>{r.after}</span>}
                </span>
              </td>
            </tr>
          ))}
        </tbody>
      </table>
      {same !== undefined && <div className="border-t border-ink-750 px-4 py-2.5 text-xs text-mist-500">{same} other values stay as they are.</div>}
    </div>
  );
}

/** What a change would have done to the last 30 days: the trial run, in three or four figures. */
export function Impact({ items }: { items: { label: string; value: ReactNode; note: ReactNode; tone?: 'plain' | 'watch' }[] }) {
  return (
    <div className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-2 xl:grid-cols-4">
      {items.map((i) => (
        <div key={i.label} className="relative bg-ink-850 p-4">
          {i.tone === 'watch' && <AlertTriangle size={14} className="absolute end-4 top-4 text-amber-400" aria-label="Needs a look" />}
          <div className="text-sm text-mist-300">{i.label}</div>
          <div className="tnum mt-2 text-2xl font-light leading-8 text-mist-100">{i.value}</div>
          <div className="mt-1 text-xs leading-[18px] text-mist-400">{i.note}</div>
        </div>
      ))}
    </div>
  );
}

/* ---- States and history ---------------------------------------------------------------------------- */

export type TrackStep = { key: string; label: string; at?: string; state: 'done' | 'now' | 'next' | 'bad' };

/** The road of one thing through its states: passed, present and expected, with times. */
export function StateTrack({ steps, label }: { steps: TrackStep[]; label: string }) {
  return (
    <ol aria-label={label} className="flex flex-col sm:flex-row">
      {steps.map((s, i) => {
        const last = i === steps.length - 1;
        const passed = s.state === 'done';
        return (
          <li key={s.key} aria-current={s.state === 'now' ? 'step' : undefined} className={cx('relative flex min-w-0 gap-3 pb-4 sm:block sm:pb-0', !last && 'sm:flex-1')}>
            {!last && <span aria-hidden className={cx('absolute start-[5px] top-3 h-full w-px sm:start-3 sm:top-[5.5px] sm:h-px sm:w-full', passed ? 'bg-mist-500' : 'border-s border-dashed border-ink-500 sm:border-s-0 sm:border-t')} />}
            <span
              aria-hidden
              className={cx(
                'relative z-10 mt-0.5 block size-[11px] shrink-0 sm:mt-0',
                s.state === 'done' && 'bg-mist-400',
                s.state === 'now' && 'bg-accent shadow-[0_0_0_4px_rgba(69,137,255,0.25)]',
                s.state === 'next' && 'border border-ink-500 bg-ink-900',
                s.state === 'bad' && 'rotate-45 bg-rose-500',
              )}
            />
            <span className="block min-w-0 pe-4 sm:mt-2.5">
              <span className={cx('block text-sm', s.state === 'next' ? 'text-mist-500' : s.state === 'bad' ? 'text-rose-200' : 'text-mist-100')}>{s.label}</span>
              {s.at && <span className="tnum block text-xs text-mist-400">{s.at}</span>}
            </span>
          </li>
        );
      })}
    </ol>
  );
}

export type HistoryEntry = { at: string; who: 'customer' | 'team' | 'staff' | 'system' | 'outside'; name?: string; title: ReactNode; detail?: ReactNode };
const WHO: Record<HistoryEntry['who'], { label: string; mark: string }> = {
  customer: { label: 'Customer', mark: 'rounded-full bg-mist-200' },
  team: { label: 'Company', mark: 'rounded-full bg-mist-200' },
  staff: { label: 'Staff', mark: 'bg-accent' },
  system: { label: 'System', mark: 'border border-mist-500 bg-ink-900' },
  outside: { label: 'Outside', mark: 'rotate-45 bg-mist-500' },
};

/** Who did what, newest first. The mark says who: circle customer or user of a company, square staff, hollow system, diamond outside. */
export function History({ entries }: { entries: HistoryEntry[] }) {
  return (
    <ol className="relative">
      {entries.map((e, i) => (
        <li key={i} className="relative flex gap-3 pb-5 last:pb-0">
          {i < entries.length - 1 && <span aria-hidden className="absolute bottom-0 start-[4.5px] top-4 w-px bg-ink-700" />}
          <span aria-hidden className={cx('relative z-10 mt-[5px] size-[10px] shrink-0', WHO[e.who].mark)} />
          <div className="min-w-0 flex-1">
            <div className="flex flex-wrap items-baseline gap-x-3 text-sm">
              <span className="text-mist-100">{e.title}</span>
              <span className="tnum ms-auto text-xs text-mist-500">{e.at}</span>
            </div>
            <div className="mt-0.5 text-xs leading-[18px] text-mist-400">
              {WHO[e.who].label}
              {e.name && ` · ${e.name}`}
              {e.detail && <> · {e.detail}</>}
            </div>
          </div>
        </li>
      ))}
    </ol>
  );
}

/* ---- Why ----------------------------------------------------------------------------------------------- */

export type Rung = { label: string; state: 'passed' | 'look' | 'stopped' | 'not_run'; detail?: ReactNode };

/** The checks in the order they ran. One that stopped the payment stands out, and later ones never ran. `look` stops nothing: a person has to judge it. */
export function CheckLadder({ rungs }: { rungs: Rung[] }) {
  return (
    <ol className="bg-ink-850">
      {rungs.map((r) => (
        <li key={r.label} className={cx('flex items-start gap-3 border-t border-ink-750 px-4 py-2.5 first:border-t-0', r.state === 'stopped' && 'bg-ink-800 shadow-[inset_3px_0_0_0_#fa4d56]', r.state === 'look' && 'bg-ink-800 shadow-[inset_3px_0_0_0_#f1c21b]')}>
          <span aria-hidden className="mt-0.5 shrink-0">
            {r.state === 'passed' ? <CheckIcon size={15} className="text-emerald-400" /> : r.state === 'stopped' ? <X size={15} className="text-rose-500" /> : r.state === 'look' ? <AlertTriangle size={15} className="text-amber-400" /> : <Minus size={15} className="text-ink-500" />}
          </span>
          <span className="min-w-0 flex-1">
            <span className={cx('block text-sm', r.state === 'not_run' ? 'text-mist-500' : 'text-mist-100')}>{r.label}</span>
            {r.detail && <span className="mt-0.5 block text-xs leading-[18px] text-mist-400">{r.detail}</span>}
          </span>
          <span className={cx('shrink-0 text-xs', r.state === 'look' || r.state === 'stopped' ? 'text-mist-300' : 'text-mist-500')}>{{ passed: 'Passed', look: 'Look at this', stopped: 'Stopped here', not_run: 'Not run' }[r.state]}</span>
        </li>
      ))}
    </ol>
  );
}

/* ---- Personal data -------------------------------------------------------------------------------------- */

/**
 * A personal value, masked until somebody gives a reason. It stays open for a short time, a line
 * shows how long, and the view is recorded.
 */
export function Reveal({ label, masked, value, reasons, seconds = 60, onReveal }: { label: string; masked: string; value: string; reasons: string[]; seconds?: number; onReveal?: (reason: string) => void }) {
  const [open, setOpen] = useState(false);
  const [ask, setAsk] = useState(false);
  useEffect(() => {
    if (!open) return;
    const t = setTimeout(() => setOpen(false), seconds * 1000);
    return () => clearTimeout(t);
  }, [open, seconds]);
  return (
    <div className="relative">
      <div className="text-xs leading-4 text-mist-400">{label}</div>
      <div className="mt-1 flex min-h-8 items-center gap-2">
        {!open && <Lock size={11} aria-hidden className="shrink-0 text-mist-500" />}
        <span data-private={label} className={cx('ltr min-w-0 truncate text-sm', open ? 'text-mist-100' : 'tracking-[0.08em] text-mist-400')}>{open ? value : masked}</span>
        {open ? (
          <button type="button" onClick={() => setOpen(false)} aria-label={`Hide ${label}`} className="flex size-8 shrink-0 cursor-pointer items-center justify-center text-mist-400 hover:bg-ink-750 hover:text-white">
            <EyeOff size={14} />
          </button>
        ) : (
          <Popover.Root open={ask} onOpenChange={setAsk}>
            <Popover.Trigger aria-label={`Show ${label}`} className="flex size-8 shrink-0 cursor-pointer items-center justify-center text-mist-400 outline-none hover:bg-ink-750 hover:text-white focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
              <Eye size={14} />
            </Popover.Trigger>
            <Popover.Portal>
              <Popover.Positioner sideOffset={4} align="start" className="z-[95]">
                <Popover.Popup className="edge-flare w-64 bg-ink-750 py-2 text-sm shadow-[0_4px_16px_rgba(0,0,0,0.5)]">
                  <Popover.Title className="px-4 pb-2 pt-1 text-xs font-normal text-mist-300">Why is it needed? The answer is recorded.</Popover.Title>
                  {reasons.map((r) => (
                    <button
                      key={r}
                      type="button"
                      onClick={() => {
                        setAsk(false);
                        setOpen(true);
                        onReveal?.(r);
                      }}
                      className="flex h-10 w-full cursor-pointer items-center px-4 text-start text-mist-100 outline-none hover:bg-ink-700 focus-visible:bg-ink-700"
                    >
                      {r}
                    </button>
                  ))}
                </Popover.Popup>
              </Popover.Positioner>
            </Popover.Portal>
          </Popover.Root>
        )}
      </div>
      {open && <span aria-hidden className="drain absolute inset-x-0 bottom-0 h-px bg-accent" style={{ ['--drain' as string]: `${seconds}s` }} />}
    </div>
  );
}

/* ---- Facts -------------------------------------------------------------------------------------------------- */

/** Label and value pairs, split by hairlines. For details that are read, not compared. */
export function Facts({ rows, className }: { rows: [ReactNode, ReactNode][]; className?: string }) {
  return (
    <dl className={cx('divide-y divide-ink-750', className)}>
      {rows.map(([k, v], i) => (
        <div key={i} className="grid grid-cols-[minmax(96px,38%)_minmax(0,1fr)] gap-3 py-2 text-sm">
          <dt className="text-mist-400">{k}</dt>
          <dd className="min-w-0 text-mist-100">{v}</dd>
        </div>
      ))}
    </dl>
  );
}

/** An ID as it is shown in lists and heads: its kind and its last four characters. */
export const shortId = (id: string) => id.replace(/^([a-z]{3}_)[0-9a-z]{22}([0-9a-z]{4})$/, '$1…$2');

/** An identifier: monospaced, always left to right, copied complete with one press, also where it is shown short. */
export function Ref({ children, short, onCopy }: { children: string; short?: boolean; onCopy?: (v: string) => void }) {
  const [done, setDone] = useState(false);
  return (
    <button
      type="button"
      title={`Copy ${children}`}
      onClick={() => {
        void navigator.clipboard?.writeText(children).catch(() => {});
        onCopy?.(children);
        setDone(true);
        setTimeout(() => setDone(false), 1200);
      }}
      className="ltr inline-flex max-w-full cursor-pointer items-center gap-1.5 font-mono text-xs text-mist-300 outline-none hover:text-white focus-visible:outline-2 focus-visible:outline-white"
    >
      <span className="truncate">{short ? shortId(children) : children}</span>
      {done && <CheckIcon size={12} className="shrink-0 text-emerald-400" aria-label="Copied" />}
    </button>
  );
}

/** Marks what kind of matter a case is, in the standard's tag colours. */
export const KIND_COLOR: Record<string, TagColor> = { fraud: 'orange', screening: 'purple', approval: 'blue', difference: 'yellow', dispute: 'cyan', application: 'gray' };
export function KindTag({ kind, children }: { kind: string; children: ReactNode }) {
  return <Tag color={KIND_COLOR[kind] ?? 'gray'}>{children}</Tag>;
}
