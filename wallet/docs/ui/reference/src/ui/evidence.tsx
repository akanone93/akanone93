/**
 * Evidence: what is compared, what is linked, where a number comes from, and what was true on an
 * earlier day. Nothing here decides; it lets a person see quickly and check slowly.
 */
import { useState, type ReactNode } from 'react';
import { Popover } from '@base-ui/react/popover';
import { ArrowRight, Check, Equal, EqualNot, History as HistoryIcon, Minus, OctagonX, RotateCw, UserRound, ZoomIn, ZoomOut } from 'lucide-react';
import { Button, cx } from './primitives';
import { Select } from './kit';

/* ---- Side by side ------------------------------------------------------------------------ */

export type Match = 'equal' | 'close' | 'differs' | 'missing';
export type MatchRow = { label: string; values: (ReactNode | undefined)[]; match: Match; why?: ReactNode };
const MATCH: Record<Match, { word: string; tone: string; icon: ReactNode }> = {
  equal: { word: 'Equal', tone: 'text-mist-300', icon: <Equal size={14} className="text-emerald-400" /> },
  close: { word: 'Close', tone: 'text-amber-200', icon: <span className="text-base leading-none text-amber-400">≈</span> },
  differs: { word: 'Differs', tone: 'text-rose-200', icon: <EqualNot size={14} className="text-rose-500" /> },
  missing: { word: 'Not known', tone: 'text-mist-500', icon: <Minus size={14} className="text-mist-500" /> },
};

/** The same facts from two or three sources, line by line, with a sign for each comparison and its reason. */
export function MatchTable({ sources, rows, caption }: { sources: { name: string; note?: string }[]; rows: MatchRow[]; caption: string }) {
  const cols = `minmax(96px,0.7fr) repeat(${sources.length}, minmax(0,1fr)) minmax(120px,0.8fr)`;
  return (
    <div role="table" aria-label={caption} className="bg-ink-850 text-sm">
      <div role="row" className="hidden bg-ink-750 md:grid" style={{ gridTemplateColumns: cols }}>
        <span role="columnheader" className="px-4 py-2.5 text-xs text-mist-400">Fact</span>
        {sources.map((s) => (
          <span key={s.name} role="columnheader" className="px-4 py-2.5">
            <span className="block text-mist-100">{s.name}</span>
            {s.note && <span className="block text-[11px] text-mist-400">{s.note}</span>}
          </span>
        ))}
        <span role="columnheader" className="px-4 py-2.5 text-xs text-mist-400">Comparison</span>
      </div>
      {rows.map((r) => (
        <div key={r.label} role="row" className={cx('grid grid-cols-1 gap-y-1 border-t border-ink-750 px-4 py-3 first:border-t-0 md:items-start md:gap-y-0 md:px-0 md:py-0 md:[grid-template-columns:var(--cols)]', r.match === 'differs' && 'shadow-[inset_3px_0_0_0_#fa4d56]')} style={{ ['--cols' as string]: cols }}>
          <span role="rowheader" className="text-xs text-mist-400 md:px-4 md:py-3">{r.label}</span>
          {sources.map((s, i) => (
            <span key={s.name} role="cell" className="flex gap-3 text-mist-100 md:block md:px-4 md:py-2.5">
              <span className="w-28 shrink-0 text-xs leading-5 text-mist-500 md:hidden">{s.name}</span>
              {r.values[i] ?? <span className="text-mist-500">Not given</span>}
            </span>
          ))}
          <span role="cell" className={cx('flex items-start gap-2 text-xs md:px-4 md:py-3', MATCH[r.match].tone)}>
            <span aria-hidden className="flex h-4 w-4 shrink-0 items-center justify-center">{MATCH[r.match].icon}</span>
            <span>
              {MATCH[r.match].word}
              {r.why && <span className="block text-mist-400">{r.why}</span>}
            </span>
          </span>
        </div>
      ))}
    </div>
  );
}

/* ---- Documents ------------------------------------------------------------------------------- */

/** A picture of a document. The viewer's own staff number and the time lie over it, in every copy and photo. */
export function DocumentView({ views, watermark }: { views: { key: string; label: string; picture: ReactNode }[]; watermark: string }) {
  const [at, setAt] = useState(views[0]?.key);
  const [zoom, setZoom] = useState(1);
  const [turn, setTurn] = useState(0);
  const now = views.find((v) => v.key === at) ?? views[0];
  const tool = 'flex size-10 cursor-pointer items-center justify-center text-mist-300 outline-none hover:bg-ink-750 hover:text-white focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white disabled:text-ink-500';
  return (
    <div className="bg-ink-850">
      <div className="flex items-center border-b border-ink-750">
        <div role="tablist" aria-label="Pictures" className="flex">
          {views.map((v) => (
            <button key={v.key} type="button" role="tab" aria-selected={v.key === now?.key} onClick={() => (setAt(v.key), setTurn(0), setZoom(1))} className={cx('relative h-10 cursor-pointer px-4 text-sm outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white', v.key === now?.key ? 'text-mist-100 after:absolute after:inset-x-0 after:bottom-0 after:h-[2px] after:bg-accent' : 'text-mist-400')}>
              {v.label}
            </button>
          ))}
        </div>
        <div className="ms-auto flex">
          <button type="button" aria-label="Smaller" className={tool} disabled={zoom <= 1} onClick={() => setZoom((z) => Math.max(1, z - 0.5))}><ZoomOut size={16} /></button>
          <button type="button" aria-label="Larger" className={tool} disabled={zoom >= 3} onClick={() => setZoom((z) => Math.min(3, z + 0.5))}><ZoomIn size={16} /></button>
          <button type="button" aria-label="Turn" className={tool} onClick={() => setTurn((t) => t + 90)}><RotateCw size={16} /></button>
        </div>
      </div>
      <div className="scroll-thin relative h-[280px] overflow-auto bg-ink-900" data-private="document">
        <div className="flex min-h-full min-w-full items-center justify-center p-6 transition-transform duration-200" style={{ transform: `scale(${zoom}) rotate(${turn}deg)`, transformOrigin: zoom > 1 ? '0 0' : 'center' }}>
          {now?.picture}
        </div>
        <div aria-hidden className="pointer-events-none absolute inset-0 overflow-hidden">
          {Array.from({ length: 5 }, (_, i) => (
            <span key={i} className="absolute whitespace-nowrap font-mono text-[11px] text-white/25" style={{ top: 26 + i * 58, left: -40 + (i % 2) * 70, transform: 'rotate(-14deg)' }}>
              {Array.from({ length: 5 }, () => watermark).join('     ')}
            </span>
          ))}
        </div>
      </div>
    </div>
  );
}

/* ---- Links ---------------------------------------------------------------------------------------- */

export type LinkThing = { key: string; label: string; kind: string; parties: { key: string; label: string; flagged?: boolean }[] };

/**
 * What a customer shares with others: devices, payees, addresses. The customer is in the middle,
 * shared things are squares on the inner ring, other customers are circles outside, diamonds have
 * an open case. The list under it says the same in words.
 */
export function LinkWheel({ centre, things, onOpen }: { centre: string; things: LinkThing[]; onOpen?: (key: string) => void }) {
  const [hot, setHot] = useState<string | null>(null);
  const S = 340;
  const c = S / 2;
  const n = things.reduce((a, t) => a + Math.max(1, t.parties.length), 0);
  let slot = 0;
  const at = (r: number, a: number) => [c + r * Math.cos(a), c + r * Math.sin(a)] as const;
  const placed = things.map((t) => {
    const size = Math.max(1, t.parties.length);
    const from = slot;
    slot += size;
    const mid = ((from + size / 2) / n) * Math.PI * 2 - Math.PI / 2;
    return { t, a: mid, parties: t.parties.map((p, i) => ({ p, a: ((from + i + 0.5) / n) * Math.PI * 2 - Math.PI / 2 })) };
  });
  return (
    <figure className="@container">
      <div className="grid grid-cols-1 items-center gap-6 @min-[640px]:grid-cols-[340px_minmax(0,1fr)]">
        <svg viewBox={`0 0 ${S} ${S}`} className="mx-auto w-full max-w-[340px]" role="img" aria-label={`${centre} shares ${things.map((t) => `${t.label} with ${t.parties.length}`).join(', ')}`}>
          <circle cx={c} cy={c} r={74} fill="none" stroke="#393939" />
          <circle cx={c} cy={c} r={140} fill="none" stroke="#2e2e2e" />
          {placed.map(({ t, a, parties }) => {
            const [x, y] = at(74, a);
            const on = !hot || hot === t.key;
            return (
              <g key={t.key} opacity={on ? 1 : 0.25} onMouseEnter={() => setHot(t.key)} onMouseLeave={() => setHot(null)}>
                <line x1={c} y1={c} x2={x} y2={y} stroke="#8d8d8d" strokeWidth={1.5} />
                {parties.map(({ p, a: b }) => {
                  const [px, py] = at(140, b);
                  return (
                    <g key={p.key}>
                      <line x1={x} y1={y} x2={px} y2={py} stroke="#6f6f6f" />
                      {p.flagged ? <path d={`M${px} ${py - 8}l8 8l-8 8l-8-8Z`} fill="#fa4d56" stroke="#262626" strokeWidth={2} /> : <circle cx={px} cy={py} r={6} fill="#c6c6c6" stroke="#262626" strokeWidth={2} />}
                    </g>
                  );
                })}
                <rect x={x - 8} y={y - 8} width={16} height={16} fill="#4589ff" stroke="#262626" strokeWidth={2} />
              </g>
            );
          })}
          <circle cx={c} cy={c} r={20} fill="#393939" />
          <foreignObject x={c - 10} y={c - 10} width={20} height={20}>
            <UserRound size={20} strokeWidth={1.6} className="text-mist-100" />
          </foreignObject>
        </svg>
        <figcaption>
          <ul className="divide-y divide-ink-750 border-y border-ink-750">
            {things.map((t) => (
              <li key={t.key}>
                <button type="button" onMouseEnter={() => setHot(t.key)} onMouseLeave={() => setHot(null)} onFocus={() => setHot(t.key)} onBlur={() => setHot(null)} onClick={() => onOpen?.(t.key)} className="flex w-full cursor-pointer items-center gap-3 px-2 py-2.5 text-start text-sm outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
                  <span className="min-w-0 flex-1">
                    <span className="block text-mist-100">{t.label}</span>
                    <span className="block text-xs text-mist-400">{t.kind}</span>
                  </span>
                  <span className="tnum shrink-0 text-end text-xs text-mist-300">
                    {t.parties.length} other{t.parties.length === 1 ? '' : 's'}
                    {t.parties.some((p) => p.flagged) && <span className="flex items-center justify-end gap-1.5 text-rose-300"><span aria-hidden className="size-[7px] rotate-45 bg-rose-500" />{t.parties.filter((p) => p.flagged).length} with a case</span>}
                  </span>
                  <ArrowRight size={14} aria-hidden className="text-mist-500 rtl:rotate-180" />
                </button>
              </li>
            ))}
          </ul>
        </figcaption>
      </div>
    </figure>
  );
}

/* ---- Where a number comes from ---------------------------------------------------------------------- */

/** A figure that explains itself: what it counts, from where, as of when, and a way to the records. */
export function Explain({ children, title, text, rows, onOpen }: { children: ReactNode; title: string; text: ReactNode; rows: [string, ReactNode][]; onOpen?: () => void }) {
  return (
    <Popover.Root>
      <Popover.Trigger className="cursor-help border-b border-dotted border-mist-500 text-start outline-none hover:border-mist-100 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white">{children}</Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner sideOffset={8} align="start" className="z-[95]">
          <Popover.Popup className="edge-flare w-80 bg-ink-850 p-4 text-sm shadow-[0_8px_32px_rgba(0,0,0,0.5)] outline outline-1 outline-ink-700">
            <Popover.Title className="text-base text-mist-100">{title}</Popover.Title>
            <Popover.Description className="mt-1 leading-5 text-mist-300">{text}</Popover.Description>
            <dl className="mt-3 divide-y divide-ink-750 border-t border-ink-750 text-xs">
              {rows.map(([k, v]) => (
                <div key={k} className="grid grid-cols-[88px_minmax(0,1fr)] gap-3 py-2">
                  <dt className="text-mist-400">{k}</dt>
                  <dd className="tnum text-mist-200">{v}</dd>
                </div>
              ))}
            </dl>
            {onOpen && (
              <button type="button" onClick={onOpen} className="mt-3 cursor-pointer text-sm text-link outline-none hover:underline focus-visible:outline-2 focus-visible:outline-white">
                Open the records →
              </button>
            )}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

/* ---- An earlier day ------------------------------------------------------------------------------------- */

/** Says that the page shows the past. The hatched edge stays in view until the present is back. */
export function AsOfBar({ when, onNow, children }: { when: string; onNow: () => void; children?: ReactNode }) {
  return (
    <div role="status" className="sticky top-12 z-20 mb-6 bg-ink-750">
      <div aria-hidden className="hatch h-1.5" />
      <div className="flex min-h-12 flex-wrap items-center gap-3 px-4 py-2 text-sm">
        <HistoryIcon size={16} aria-hidden className="text-mist-300" />
        <span className="text-mist-100">As it was on {when}.</span>
        <span className="text-mist-400">{children ?? 'Nothing can be changed here.'}</span>
        <Button size="sm" variant="tertiary" className="ms-auto" onClick={onNow}>
          Back to now
          <ArrowRight size={14} />
        </Button>
      </div>
    </div>
  );
}

/* ---- Stop ------------------------------------------------------------------------------------------------------ */

/**
 * The emergency stop of one service. The first press opens what will happen and asks why; the second
 * is possible for 15 seconds. Stopping needs one person, starting again needs two.
 */
export function EmergencyStop({ name, running, since, stops, keeps, reasons, onStop, onAskStart }: { name: string; running: boolean; since: string; stops: string; keeps: string; reasons: string[]; onStop: (reason: string) => void; onAskStart: () => void }) {
  const [armed, setArmed] = useState(false);
  const [why, setWhy] = useState<string | null>(null);
  return (
    <div className={cx('relative bg-ink-850 px-4 py-4 sm:px-5', !running && 'shadow-[inset_3px_0_0_0_#fa4d56]')}>
      <div className="flex flex-wrap items-center gap-x-4 gap-y-3">
        <span aria-hidden className={cx('size-2.5', running ? 'rounded-full bg-emerald-400' : 'rotate-45 bg-rose-500')} />
        <div className="min-w-0 flex-1">
          <div className="text-sm text-mist-100">{name}</div>
          <div className="text-xs text-mist-400">{running ? `Running since ${since}` : `Stopped ${since}`}</div>
        </div>
        {running ? (
          !armed && (
            <Button size="sm" variant="soft" onClick={() => setArmed(true)}>
              Stop
              <OctagonX size={14} />
            </Button>
          )
        ) : (
          <Button size="sm" variant="soft" onClick={onAskStart}>
            Ask to start again
            <ArrowRight size={14} />
          </Button>
        )}
      </div>
      {running && armed && (
        <div className="mt-4 border-t border-ink-750 pt-4">
          <div className="grid gap-4 text-sm sm:grid-cols-2">
            <div>
              <div className="text-xs text-mist-400">Stops at once</div>
              <div className="mt-0.5 text-mist-100">{stops}</div>
            </div>
            <div>
              <div className="text-xs text-mist-400">Goes on</div>
              <div className="mt-0.5 text-mist-100">{keeps}</div>
            </div>
          </div>
          <div className="mt-4 flex flex-wrap items-end gap-2">
            <Select label="Reason" value={why} onChange={setWhy} placeholder="Choose a reason" items={reasons.map((r) => ({ value: r, label: r }))} className="min-w-[220px] flex-1" />
            <Button variant="soft" onClick={() => (setArmed(false), setWhy(null))}>Cancel</Button>
            <Button
              variant="danger"
              disabled={!why}
              onClick={() => {
                setArmed(false);
                if (why) onStop(why);
                setWhy(null);
              }}
            >
              Stop now
              <OctagonX size={16} />
            </Button>
          </div>
          {why && <span aria-hidden key={why} onAnimationEnd={() => (setArmed(false), setWhy(null))} className="drain absolute inset-x-0 bottom-0 h-[2px] bg-rose-500" style={{ ['--drain' as string]: '15s' }} />}
        </div>
      )}
    </div>
  );
}

/* ---- What the customer sees ----------------------------------------------------------------------------------------- */

/** One screen of the USSD menu as a simple phone shows it, with the length that the network allows. */
export function UssdScreen({ text, limit, page, onKey }: { text: string; limit: number; page?: string; onKey?: (k: string) => void }) {
  const used = [...text].length;
  const over = used > limit;
  return (
    <div className="w-full max-w-[280px]">
      <div className="bg-ink-950 p-4 font-mono text-[13px] leading-6 text-mist-100 outline outline-1 outline-ink-600">
        {text.split('\n').map((l, i) => {
          const m = /^(\d{1,2}|[0#*])[.)]?\s/.exec(l);
          return m && onKey ? (
            <button key={i} type="button" onClick={() => onKey(m[1])} className="block w-full cursor-pointer text-start outline-none hover:bg-ink-750 focus-visible:outline-2 focus-visible:outline-white">
              {l}
            </button>
          ) : (
            <span key={i} className="block min-h-6 whitespace-pre-wrap break-words">
              {l}
            </span>
          );
        })}
        <span aria-hidden className="mt-2 block border-b border-mist-400 pb-0.5 text-mist-400">_</span>
      </div>
      <div className="mt-2 flex items-center justify-between text-xs">
        <span className="text-mist-500">{page}</span>
        <span className={cx('tnum', over ? 'text-rose-300' : 'text-mist-400')}>{over ? `${used - limit} characters too long` : `${used} of ${limit} characters`}</span>
      </div>
      <div className="mt-1 h-[3px] bg-ink-750">
        <span className={cx('block h-full', over ? 'bg-rose-500' : 'bg-accent')} style={{ width: `${Math.min(100, (used / limit) * 100)}%` }} />
      </div>
    </div>
  );
}

/** The parts of a checklist with who confirmed them: day opening, launch, customer switch. */
export function Checklist({ items, onConfirm }: { items: { key: string; label: string; note?: string; by?: string; at?: string; blocked?: string }[]; onConfirm?: (key: string) => void }) {
  const done = items.filter((i) => i.by).length;
  return (
    <div className="bg-ink-850">
      <div className="flex items-center justify-between px-4 py-3 text-sm">
        <span className="tnum text-mist-100">{done} of {items.length} confirmed</span>
        <span className="flex gap-[2px]" aria-hidden>
          {items.map((i) => (
            <span key={i.key} className={cx('h-1 w-5', i.by ? 'bg-accent' : i.blocked ? 'hatch bg-ink-800' : 'bg-ink-600')} />
          ))}
        </span>
      </div>
      <ul>
        {items.map((i) => (
          <li key={i.key} className="flex items-start gap-3 border-t border-ink-750 px-4 py-3 text-sm">
            <span aria-hidden className={cx('mt-0.5 flex size-4 shrink-0 items-center justify-center', i.by ? 'bg-accent-strong text-white' : 'border border-mist-500')}>{i.by && <Check size={12} strokeWidth={3} />}</span>
            <span className="min-w-0 flex-1">
              <span className="block text-mist-100">{i.label}</span>
              {(i.note || i.blocked) && <span className={cx('block text-xs', i.blocked ? 'text-amber-200' : 'text-mist-400')}>{i.blocked ?? i.note}</span>}
            </span>
            {i.by ? (
              <span className="tnum shrink-0 text-end text-xs text-mist-400">
                {i.by}
                <span className="block text-mist-500">{i.at}</span>
              </span>
            ) : (
              <Button size="sm" variant="soft" disabled={!!i.blocked} onClick={() => onConfirm?.(i.key)}>
                Confirm
              </Button>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}
