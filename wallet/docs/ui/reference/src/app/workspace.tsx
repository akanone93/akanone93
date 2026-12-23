/**
 * The frame for work: a link to the neighbouring workspace, a grouped side bar with counts, one box
 * that finds and does everything, and the bar that says whose data is on the screen.
 */
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { NavLink, useLocation, useNavigate } from 'react-router';
import { Dialog } from '@base-ui/react/dialog';
import { Popover } from '@base-ui/react/popover';
import { ArrowRight, Check, ChevronDown, CornerDownLeft, ExternalLink, PanelLeftClose, PanelLeftOpen, Search, type LucideIcon } from 'lucide-react';
import { cx } from '../ui/primitives';
import { Tip } from '../ui/kit';

/* ---- Workspaces ------------------------------------------------------------------------- */

export type Workspace = { key: string; name: string; line: string; icon: LucideIcon; to: string; outside?: boolean };

/**
 * Which workspace is open, and the way to the other one. Another system (`outside`) is a plain link
 * to its own address: it has its own session and its own rights, and nothing is handed over.
 */
export function WorkspaceSwitch({ items, current }: { items: Workspace[]; current: string }) {
  const [open, setOpen] = useState(false);
  const nav = useNavigate();
  const now = items.find((i) => i.key === current) ?? items[0];
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger className="flex h-12 cursor-pointer items-center gap-2.5 border-e border-ink-750 px-4 text-sm text-mist-100 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white data-[popup-open]:bg-ink-850">
        <now.icon size={16} strokeWidth={1.75} aria-hidden />
        <span className="font-semibold max-[399px]:sr-only">{now.name}</span>
        <ChevronDown size={14} aria-hidden className={cx('text-mist-400 transition-transform', open && 'rotate-180')} />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner align="start" sideOffset={0} className="z-50">
          <Popover.Popup className="edge-flare w-[340px] bg-ink-850 shadow-[0_8px_24px_rgba(0,0,0,0.5)] outline outline-1 outline-ink-700">
            <Popover.Title className="sr-only">Workspaces</Popover.Title>
            {items.map((w) => {
              const inner = (
                <>
                  <w.icon size={20} strokeWidth={1.5} aria-hidden className={w.key === current ? 'text-accent' : 'text-mist-400'} />
                  <span className="min-w-0 flex-1">
                    <span className="block text-sm text-mist-100">{w.name}</span>
                    <span className="mt-0.5 block text-xs leading-[18px] text-mist-400">{w.line}</span>
                  </span>
                  {w.key === current && <Check size={16} aria-label="Open now" className="mt-0.5 text-mist-100" />}
                  {w.outside && <ExternalLink size={16} aria-label="Opens another system" className="mt-0.5 text-mist-400" />}
                </>
              );
              const look = 'relative flex w-full cursor-pointer items-start gap-3 border-t border-ink-750 px-4 py-4 text-start outline-none first:border-t-0 hover:bg-ink-800 focus-visible:bg-ink-800';
              const go = () => {
                setOpen(false);
                nav(w.to);
              };
              return w.outside ? (
                <a key={w.key} href={w.to} rel="noreferrer" onClick={() => setOpen(false)} className={look}>{inner}</a>
              ) : (
                <button key={w.key} type="button" onClick={go} className={look}>{inner}</button>
              );
            })}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

/* ---- Side bar with groups ----------------------------------------------------------------- */

export type NavEntry = { to: string; label: string; icon: LucideIcon; count?: number; urgent?: boolean; end?: boolean };
export type NavGroup = { label?: string; items: NavEntry[] };

/**
 * The standard's side bar with groups and counts. It folds to 48px on pages that need the width;
 * then the names appear as tooltips. Below lg it becomes the standard's strip of sections.
 */
export function WorkspaceLayout({ groups, scope, foot, folded, onFold, flush = false, children, label }: { groups: NavGroup[]; scope?: ReactNode; foot?: ReactNode; folded: boolean; onFold: (v: boolean) => void; flush?: boolean; children: ReactNode; label: string }) {
  const entry = (n: NavEntry) => {
    const link = (
      <NavLink
        key={n.to}
        to={n.to}
        end={n.end}
        aria-label={folded ? `${n.label}${n.count ? `, ${n.count} waiting` : ''}` : undefined}
        className={({ isActive }) =>
          cx(
            'relative flex h-10 items-center gap-3 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
            folded ? 'justify-center' : 'px-4',
            isActive ? 'bg-ink-750 font-semibold text-mist-100 before:absolute before:inset-y-0 before:start-0 before:w-[3px] before:bg-accent' : 'text-mist-300 hover:bg-ink-800 hover:text-mist-100',
          )
        }
      >
        <n.icon size={16} strokeWidth={1.75} aria-hidden />
        {!folded && <span className="min-w-0 flex-1 truncate">{n.label}</span>}
        {!folded && !!n.count && (
          <span className={cx('tnum inline-flex items-center gap-1 text-xs font-normal', n.urgent ? 'text-amber-200' : 'text-mist-400')}>
            {n.urgent && <span aria-hidden className="size-[6px] rotate-45 bg-amber-400" />}
            {n.count}
          </span>
        )}
        {folded && n.urgent && <span aria-hidden className="absolute end-2 top-2 size-[6px] rotate-45 bg-amber-400" />}
      </NavLink>
    );
    return folded ? (
      <Tip key={n.to} side="right" content={`${n.label}${n.count ? ` · ${n.count} waiting` : ''}`}>
        {link}
      </Tip>
    ) : (
      link
    );
  };
  // On phones the open section is brought into view in the strip.
  const strip = useRef<HTMLElement>(null);
  const { pathname } = useLocation();
  useEffect(() => {
    const on = strip.current?.querySelector<HTMLElement>('[aria-current="page"]');
    if (on && strip.current) strip.current.scrollLeft = on.offsetLeft - (strip.current.clientWidth - on.offsetWidth) / 2;
  }, [pathname]);
  return (
    <div className={cx('grid min-h-[calc(100dvh-48px)] grid-cols-1', folded ? 'lg:grid-cols-[48px_minmax(0,1fr)]' : 'lg:grid-cols-[264px_minmax(0,1fr)]')}>
      <aside className="hidden border-e border-ink-750 bg-ink-900 lg:sticky lg:top-12 lg:flex lg:h-[calc(100dvh-48px)] lg:flex-col">
        {scope && !folded && (
          <div className="border-b border-ink-750 px-4 pb-4 pt-5">
            <div className="mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300">Showing</div>
            {scope}
          </div>
        )}
        <nav aria-label={label} className="scroll-thin min-h-0 flex-1 overflow-y-auto pb-4">
          {groups.map((g, i) => (
            <div key={g.label ?? i} className={cx(i > 0 && (folded ? 'mt-2 border-t border-ink-750 pt-2' : 'mt-3'), i === 0 && 'pt-2')}>
              {g.label && !folded && <div className="flex h-8 items-center px-4 text-xs text-mist-500">{g.label}</div>}
              {g.items.map(entry)}
            </div>
          ))}
        </nav>
        {foot && !folded && <div className="border-t border-ink-750 px-4 py-4 text-xs leading-[18px] text-mist-400">{foot}</div>}
        <button type="button" onClick={() => onFold(!folded)} aria-label={folded ? 'Open the side bar' : 'Fold the side bar'} className="flex h-10 shrink-0 cursor-pointer items-center gap-3 border-t border-ink-750 px-4 text-xs text-mist-500 outline-none hover:bg-ink-800 hover:text-mist-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
          {folded ? <PanelLeftOpen size={16} strokeWidth={1.75} /> : <PanelLeftClose size={16} strokeWidth={1.75} />}
          {!folded && 'Fold'}
        </button>
      </aside>
      <div className="sticky top-12 z-30 min-w-0 border-b border-ink-750 bg-ink-900/95 backdrop-blur lg:hidden">
        <nav ref={strip} aria-label={label} className="no-bar relative flex overflow-x-auto px-2">
          {groups
            .flatMap((g) => g.items)
            .map((n) => (
              <NavLink key={n.to} to={n.to} end={n.end} className={({ isActive }) => cx('relative flex h-11 shrink-0 items-center gap-2 px-3 text-sm outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white', isActive ? 'font-semibold text-mist-100 after:absolute after:inset-x-2 after:bottom-0 after:h-[3px] after:bg-accent' : 'text-mist-400')}>
                <n.icon size={15} strokeWidth={1.75} aria-hidden />
                {n.label}
                {!!n.count && <span className="tnum text-xs text-mist-500">{n.count}</span>}
              </NavLink>
            ))}
        </nav>
      </div>
      <main className={cx('min-w-0', !flush && 'px-4 pb-12 pt-5 sm:px-6 lg:px-8 lg:pt-6')}>{children}</main>
    </div>
  );
}

/* ---- One box for everything ------------------------------------------------------------------- */

export type Command = { key: string; group: 'Open' | 'Go to' | 'Do'; label: string; note?: string; icon: LucideIcon; words?: string; keys?: string; run: () => void };

/** What a pasted text is, by its complete form alone. The server decides what may be opened. */
const KINDS: Record<string, string> = {
  mov: 'Movement', pty: 'Customer or organisation', wal: 'Wallet', lac: 'Ledger account', jnl: 'Journal', crd: 'Card', lon: 'Loan',
  cas: 'Case', dsp: 'Dispute', cmp: 'Complaint', app: 'Application', chg: 'Change', agt: 'Agent outlet', mer: 'Merchant', sto: 'Shop', til: 'Till',
  biz: 'Company', ptn: 'Partner', stb: 'Settlement batch', exc: 'Difference', rpt: 'Report', aud: 'Audit entry',
};
const SIGNS = '[0-9A-HJKMNP-TV-Z]';
const REFERENCE = new RegExp(`^${SIGNS}{4}-?${SIGNS}{4}-?${SIGNS}{3}$`, 'i');
export function recognise(text: string) {
  const t = text.trim();
  const id = /^([a-z]{3})_[0-9a-hjkmnp-tv-z]{26}$/.exec(t);
  if (id) return KINDS[id[1]];
  if (REFERENCE.test(t)) return 'Movement reference';
  if (/^\+?[0-9][0-9 ]{7,14}$/.test(t)) return 'Phone number';
  if (/^WLT-[0-9]{4}$/i.test(t)) return 'Error code';
  return undefined;
}

/** Opened with Ctrl K, Cmd K or a slash. It goes to pages, opens records from a pasted text and starts actions. */
export function CommandPalette({ open, onOpenChange, commands, onFind }: { open: boolean; onOpenChange: (o: boolean) => void; commands: Command[]; onFind: (text: string, kind: string) => void }) {
  const [q, setQ] = useState('');
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const kind = recognise(q);
  const found = useMemo(() => {
    const w = q.toLowerCase().split(/\s+/).filter(Boolean);
    return commands.filter((c) => w.every((x) => `${c.label} ${c.words ?? ''} ${c.group}`.toLowerCase().includes(x)));
  }, [q, commands]);
  // A record is opened by its complete number only. There is no search with a part of a value (OPS-010).
  const rows: Command[] = kind ? [{ key: '__find', group: 'Open', label: `${kind}: ${q.trim()}`, note: 'Recognised by its form', icon: Search, run: () => onFind(q.trim(), kind) }, ...found] : found;
  useEffect(() => setAt(0), [q]);
  useEffect(() => {
    const f = (e: globalThis.KeyboardEvent) => {
      const typing = (e.target as HTMLElement | null)?.closest('input, textarea, [contenteditable]');
      if (((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') || (e.key === '/' && !typing)) {
        e.preventDefault();
        onOpenChange(true);
      }
    };
    window.addEventListener('keydown', f);
    return () => window.removeEventListener('keydown', f);
  }, [onOpenChange]);
  const go = (c?: Command) => {
    if (!c) return;
    onOpenChange(false);
    setQ('');
    c.run();
  };
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-[80] bg-ink-950/60 transition-opacity duration-150 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <Dialog.Viewport className="fixed inset-0 z-[81] flex items-start justify-center p-3 pt-[12dvh]">
          <Dialog.Popup className="edge-flare flex max-h-[70dvh] w-full max-w-[640px] flex-col bg-ink-850 shadow-[0_8px_32px_rgba(0,0,0,0.5)] outline-none transition-[opacity,transform] duration-150 ease-[var(--ease-expressive)] data-ending-style:opacity-0 data-starting-style:-translate-y-1 data-starting-style:opacity-0">
            <Dialog.Title className="sr-only">Find or do</Dialog.Title>
            <div className="relative flex h-14 shrink-0 items-center gap-3 border-b border-ink-750 px-4 focus-within:outline-2 focus-within:-outline-offset-2 focus-within:outline-white">
              <Search size={18} aria-hidden className="text-mist-400" />
              <input
                value={q}
                autoFocus
                onChange={(e) => setQ(e.target.value)}
                role="combobox"
                aria-expanded="true"
                aria-controls="palette-list"
                aria-activedescendant={rows[at] ? `palette-${rows[at].key}` : undefined}
                aria-label="Find or do"
                placeholder="Paste a reference, a phone number or an ID, or type what to do"
                onKeyDown={(e) => {
                  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                    e.preventDefault();
                    const n = Math.min(rows.length - 1, Math.max(0, at + (e.key === 'ArrowDown' ? 1 : -1)));
                    setAt(n);
                    list.current?.querySelector(`#palette-${CSS.escape(rows[n]?.key ?? '')}`)?.scrollIntoView({ block: 'nearest' });
                  }
                  if (e.key === 'Enter') go(rows[at]);
                }}
                className="h-full min-w-0 flex-1 bg-transparent text-base text-mist-100 outline-none placeholder:text-mist-500 focus-visible:outline-none"
              />
              {kind && <span className="shrink-0 text-xs text-blue-300">{kind}</span>}
            </div>
            <div ref={list} id="palette-list" role="listbox" aria-label="Results" className="scroll-thin min-h-0 flex-1 overflow-y-auto py-1">
              {rows.length === 0 && <p className="px-4 py-8 text-center text-sm text-mist-400">Nothing has this name. A record opens with its complete reference, phone number or ID. A part of it finds nothing.</p>}
              {rows.map((c, i) => (
                <div key={c.key}>
                  {(i === 0 || rows[i - 1].group !== c.group) && <div className="px-4 pb-1 pt-3 text-xs text-mist-500">{c.group}</div>}
                  <div id={`palette-${c.key}`} role="option" aria-selected={i === at} onMouseMove={() => setAt(i)} onClick={() => go(c)} className={cx('flex h-11 cursor-pointer items-center gap-3 px-4 text-sm', i === at ? 'bg-ink-750 text-mist-100' : 'text-mist-300')}>
                    <c.icon size={16} strokeWidth={1.75} aria-hidden className="shrink-0 text-mist-400" />
                    <span className="min-w-0 flex-1 truncate">{c.label}</span>
                    {c.note && <span className="hidden truncate text-xs text-mist-500 sm:block">{c.note}</span>}
                    {c.keys && <kbd className="key">{c.keys}</kbd>}
                    {i === at && <CornerDownLeft size={14} aria-hidden className="text-mist-400" />}
                  </div>
                </div>
              ))}
            </div>
          </Dialog.Popup>
        </Dialog.Viewport>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** The entry to the box, in the middle of the header. */
export function FindButton({ onOpen }: { onOpen: () => void }) {
  return (
    <button type="button" onClick={onOpen} className="flex h-8 cursor-pointer items-center gap-2.5 bg-ink-850 px-3 text-sm text-mist-400 outline-none transition-colors hover:bg-ink-800 hover:text-mist-200 focus-visible:outline-2 focus-visible:outline-white md:w-[300px] xl:w-[420px]">
      <Search size={15} aria-hidden />
      <span className="hidden flex-1 truncate text-start md:block">Find or do</span>
      <span className="hidden gap-1 md:flex" aria-hidden>
        <kbd className="key">Ctrl</kbd>
        <kbd className="key">K</kbd>
      </span>
      <span className="sr-only">Opens with Control K</span>
    </button>
  );
}

/* ---- Whose data is on the screen --------------------------------------------------------------------- */

/** Stays under the header on every page about one customer, agent, merchant or company. */
export function SubjectBar({ mark, name, line, chips, right }: { mark: ReactNode; name: ReactNode; line: ReactNode; chips?: ReactNode; right?: ReactNode }) {
  return (
    <div className="sticky top-12 z-20 flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-ink-750 bg-ink-850/95 px-4 py-3 backdrop-blur sm:px-6 lg:px-8">
      <span className="flex size-10 shrink-0 items-center justify-center bg-ink-750 text-mist-200">{mark}</span>
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-2">
          <h1 className="text-base text-mist-100">{name}</h1>
          {chips}
        </div>
        <div className="mt-0.5 truncate text-xs text-mist-400">{line}</div>
      </div>
      {right && <div className="ms-auto flex flex-wrap items-center gap-2">{right}</div>}
    </div>
  );
}

/** The actions beside a page title. On a narrow phone they take a second line instead of widening the page. */
export function Actions({ children }: { children: ReactNode }) {
  return <div className="flex min-w-0 flex-wrap items-center gap-2 sm:justify-end">{children}</div>;
}

/** A link that leads from one record to the next, with what will be found there. */
export function Onward({ to, title, note }: { to: string; title: string; note?: ReactNode }) {
  return (
    <NavLink to={to} className="group flex items-center gap-3 bg-ink-850 px-4 py-3 text-sm outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
      <span className="min-w-0 flex-1">
        <span className="block text-mist-100">{title}</span>
        {note && <span className="mt-0.5 block text-xs text-mist-400">{note}</span>}
      </span>
      <ArrowRight size={14} aria-hidden className="text-mist-500 group-hover:text-mist-100 rtl:rotate-180" />
    </NavLink>
  );
}

/** Goes to the top when the page changes; the side bar and its scroll position stay. */
export function ScrollTop() {
  const { pathname } = useLocation();
  useEffect(() => window.scrollTo(0, 0), [pathname]);
  return null;
}
