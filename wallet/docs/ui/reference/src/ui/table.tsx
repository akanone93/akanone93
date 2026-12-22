/**
 * One table for every list. From md up it is the standard's `ctable`; below md each row becomes a
 * card. Columns say what they are (title, amount, state, detail), and both layouts follow from it.
 * Above 200 rows only the visible part is in the page, so 10,000 rows scroll like 50.
 */
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { Link } from 'react-router';
import { Checkbox } from '@base-ui/react/checkbox';
import { ArrowDown, ArrowUp, Check, ChevronsUpDown, Minus } from 'lucide-react';
import { Button, Empty, Skeleton, cx } from './primitives';

export type Column<T> = {
  key: string;
  head: string;
  cell: (row: T) => ReactNode;
  /** title: main line of the card. amount, state: right side of the card. detail: second line. wide: only in the table, where there is room. */
  role: 'title' | 'amount' | 'state' | 'detail' | 'wide';
  /** For `wide`: the width of the table itself, in px, from which the column is shown. */
  from?: 480 | 760 | 960;
  align?: 'end';
  sortable?: boolean;
  width?: string;
};
export type Sort = { key: string; dir: 'asc' | 'desc' };

const LONG = 200;
/** Measured on the table, not on the window: the same table stands in a page and in a narrow card. */
const ROOM = { 480: 'hidden @min-[480px]:table-cell', 760: 'hidden @min-[760px]:table-cell', 960: 'hidden @min-[960px]:table-cell' };

/** True while the table layout is shown. A long list draws only one of the two layouts. */
function useWide() {
  const [wide, setWide] = useState(() => window.matchMedia('(min-width: 768px)').matches);
  useEffect(() => {
    const m = window.matchMedia('(min-width: 768px)');
    const f = () => setWide(m.matches);
    m.addEventListener('change', f);
    return () => m.removeEventListener('change', f);
  }, []);
  return wide;
}

/** Which rows of a long table are near the screen. Listens to every scroll container above the table. */
function useRowsInView(body: RefObject<HTMLTableSectionElement | null>, count: number, height: number, on: boolean) {
  const [range, setRange] = useState({ from: 0, to: 60 });
  useLayoutEffect(() => {
    if (!on) return;
    let frame = 0;
    const measure = () => {
      frame = 0;
      const top = body.current?.getBoundingClientRect().top;
      if (top === undefined) return;
      // Steps of ten rows: the page is drawn again only when a step is passed.
      const first = Math.max(0, Math.floor(-top / height / 10) * 10 - 20);
      const from = Math.min(first, Math.max(0, count - 40));
      const to = Math.min(count, from + Math.ceil(window.innerHeight / height / 10) * 10 + 50);
      setRange((r) => (r.from === from && r.to === to ? r : { from, to }));
    };
    const f = () => (frame ||= requestAnimationFrame(measure));
    measure();
    document.addEventListener('scroll', f, { capture: true, passive: true });
    window.addEventListener('resize', f);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener('scroll', f, { capture: true });
      window.removeEventListener('resize', f);
    };
  }, [body, count, height, on]);
  return on ? range : { from: 0, to: count };
}

export function DataTable<T>({
  rows,
  columns,
  rowKey,
  to,
  caption,
  empty,
  sort,
  onSort,
  selected,
  onSelect,
  bulk,
  more,
  onMore,
  dense,
}: {
  /** null while loading: the table shows rows of the same height as the data that will come. */
  rows: T[] | null;
  columns: Column<T>[];
  rowKey: (row: T) => string;
  to?: (row: T) => string;
  caption: string;
  empty: { title: string; hint?: string };
  sort?: Sort;
  onSort?: (s: Sort) => void;
  selected?: string[];
  onSelect?: (keys: string[]) => void;
  /** Actions for the selected rows; shown in a bar in place of the header row's count. */
  bulk?: (keys: string[]) => ReactNode;
  more?: boolean;
  onMore?: () => void;
  dense?: boolean;
}) {
  const by = (r: Column<T>['role']) => columns.filter((c) => c.role === r);
  const title = by('title')[0];
  const picks = selected ?? [];
  const all = !!rows?.length && picks.length === rows.length;
  const long = (rows?.length ?? 0) > LONG;
  const wide = useWide();
  const height = dense ? 40 : 48;
  const body = useRef<HTMLTableSectionElement>(null);
  const { from, to: until } = useRowsInView(body, rows?.length ?? 0, height, long && wide);
  // On phones a long list grows while it is read.
  const [shown, setShown] = useState(LONG);
  const end = useRef<HTMLLIElement>(null);
  const cut = !!rows && !wide && rows.length > shown;
  useEffect(() => {
    if (!cut || !end.current) return;
    const o = new IntersectionObserver((e) => e.some((x) => x.isIntersecting) && setShown((n) => n + LONG), { rootMargin: '1200px' });
    o.observe(end.current);
    return () => o.disconnect();
  }, [cut, shown]);
  const box = (on: boolean, some: boolean, label: string, change: () => void) => (
    <Checkbox.Root checked={on} indeterminate={some && !on} onCheckedChange={change} aria-label={label} className="flex size-4 cursor-pointer items-center justify-center border border-mist-300 bg-transparent outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white data-checked:border-mist-100 data-checked:bg-mist-100 data-indeterminate:bg-mist-100">
      <Checkbox.Indicator className="text-ink-900">{some && !on ? <Minus size={12} strokeWidth={3} /> : <Check size={12} strokeWidth={3} />}</Checkbox.Indicator>
    </Checkbox.Root>
  );
  const toggle = (k: string) => onSelect?.(picks.includes(k) ? picks.filter((x) => x !== k) : [...picks, k]);
  if (rows && !rows.length)
    return (
      <div className="bg-ink-850">
        <Empty title={empty.title} hint={empty.hint} />
      </div>
    );
  return (
    <div className="@container bg-ink-850">
      {onSelect && picks.length > 0 && (
        <div className="flex min-h-12 flex-wrap items-center gap-3 bg-accent-strong px-4 text-sm text-white">
          <span className="tnum">{picks.length} chosen</span>
          <div className="ms-auto flex items-center gap-2">
            {bulk?.(picks)}
            <button type="button" onClick={() => onSelect([])} className="h-8 cursor-pointer px-3 outline-none hover:bg-white/10 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
              Clear
            </button>
          </div>
        </div>
      )}
      {(wide || !long) && (
      <table className={cx('ctable hidden md:table', dense && 'compact', long && '[&_td]:whitespace-nowrap')} aria-rowcount={long ? rows!.length + 1 : undefined}>
        <caption className="sr-only">{caption}</caption>
        <thead>
          <tr>
            {onSelect && rows && <th className="w-12">{box(all, picks.length > 0, 'Choose all rows', () => onSelect(all ? [] : rows.map(rowKey)))}</th>}
            {columns.map((c) => {
              const on = sort?.key === c.key;
              return (
                <th key={c.key} scope="col" style={{ width: c.width }} aria-sort={on ? (sort!.dir === 'asc' ? 'ascending' : 'descending') : undefined} className={cx((c.align === 'end' || c.role === 'amount') && '!text-end', c.role === 'wide' && ROOM[c.from ?? 760])}>
                  {c.sortable && onSort ? (
                    <button type="button" onClick={() => onSort({ key: c.key, dir: on && sort!.dir === 'desc' ? 'asc' : 'desc' })} className="inline-flex cursor-pointer items-center gap-1.5 outline-none hover:text-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white">
                      {c.head}
                      {on ? sort!.dir === 'asc' ? <ArrowUp size={13} aria-hidden /> : <ArrowDown size={13} aria-hidden /> : <ChevronsUpDown size={13} aria-hidden className="text-mist-500" />}
                    </button>
                  ) : (
                    c.head
                  )}
                </th>
              );
            })}
          </tr>
        </thead>
        <tbody ref={body}>
          {from > 0 && <tr aria-hidden style={{ height: from * height }} />}
          {!rows
            ? Array.from({ length: 6 }, (_, i) => (
                <tr key={i}>
                  {columns.map((c) => (
                    <td key={c.key} className={cx(c.role === 'wide' && ROOM[c.from ?? 760])}>
                      <Skeleton className={cx('h-3.5', c.role === 'title' ? 'w-40' : 'w-20', (c.align === 'end' || c.role === 'amount') && 'ms-auto')} />
                    </td>
                  ))}
                </tr>
              ))
            : rows.slice(from, until).map((r, i) => {
                const k = rowKey(r);
                return (
                  <tr key={k} aria-rowindex={long ? from + i + 2 : undefined} style={long ? { height } : undefined} className={cx('relative', to && 'cursor-pointer', picks.includes(k) && '[&>td]:!bg-ink-750')}>
                    {onSelect && <td className="relative z-10">{box(picks.includes(k), false, `Choose ${k}`, () => toggle(k))}</td>}
                    {columns.map((c) => (
                      <td key={c.key} className={cx((c.align === 'end' || c.role === 'amount') && 'tnum !text-end', c.role === 'title' && '!text-mist-100', c.role === 'wide' && ROOM[c.from ?? 760])}>
                        {c === title && to ? (
                          <Link to={to(r)} className="outline-none after:absolute after:inset-0 focus-visible:after:outline-2 focus-visible:after:-outline-offset-2 focus-visible:after:outline-white">
                            {c.cell(r)}
                          </Link>
                        ) : (
                          c.cell(r)
                        )}
                      </td>
                    ))}
                  </tr>
                );
              })}
          {!!rows && until < rows.length && <tr aria-hidden style={{ height: (rows.length - until) * height }} />}
        </tbody>
      </table>
      )}
      {(!wide || !long) && (
      <ul className="divide-y divide-ink-750 md:hidden">
        {(rows ?? []).slice(0, wide ? undefined : shown).map((r) => (
          <li key={rowKey(r)} className="relative flex items-start gap-4 px-4 py-3">
            <div className="min-w-0 flex-1">
              <div className="truncate text-sm text-mist-100">
                {to && title ? (
                  <Link to={to(r)} className="outline-none after:absolute after:inset-0 focus-visible:after:outline-2 focus-visible:after:-outline-offset-2 focus-visible:after:outline-white">
                    {title.cell(r)}
                  </Link>
                ) : (
                  title?.cell(r)
                )}
              </div>
              <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-mist-400">
                {by('detail').map((c) => (
                  <span key={c.key}>{c.cell(r)}</span>
                ))}
              </div>
            </div>
            <div className="tnum shrink-0 text-end text-sm">
              {by('amount').slice(0, 1).map((c) => (
                <div key={c.key}>{c.cell(r)}</div>
              ))}
              {by('state').map((c) => (
                <div key={c.key} className="mt-1 flex justify-end text-xs text-mist-300">
                  {c.cell(r)}
                </div>
              ))}
            </div>
          </li>
        ))}
        {!rows && Array.from({ length: 5 }, (_, i) => <li key={i} className="px-4 py-3"><Skeleton className="h-9 w-full" /></li>)}
        {cut && <li ref={end} className="px-4 py-3"><Skeleton className="h-9 w-full" /></li>}
      </ul>
      )}
      {more && (
        <div className="border-t border-ink-750 p-2">
          <Button variant="ghost" size="sm" onClick={onMore}>
            Show more
            <ArrowDown size={14} />
          </Button>
        </div>
      )}
    </div>
  );
}

/* ---- The chart of accounts -------------------------------------------------------------------- */

export type AccountNode = { code: string; name: string; note?: string; normal: 'debit' | 'credit'; amount: ReactNode; children?: AccountNode[]; to?: string };

/** Accounts as a tree with their balances. Debit balances stand left, credit balances right, as on paper. */
export function AccountTree({ nodes, open: start = [], label }: { nodes: AccountNode[]; open?: string[]; label: string }) {
  const [open, setOpen] = useState<string[]>(start);
  const line = (n: AccountNode, depth: number): ReactNode => {
    const is = open.includes(n.code);
    return (
      <div key={n.code} role="treeitem" aria-expanded={n.children ? is : undefined} aria-level={depth + 1}>
        <div className={cx('relative grid grid-cols-1 items-center border-t border-ink-750 text-sm hover:bg-ink-800 md:grid-cols-[minmax(0,1fr)_190px_190px] md:gap-x-4', depth === 0 ? 'min-h-12' : 'min-h-10')}>
          <div className="flex min-w-0 items-center gap-3 pb-1 pe-2 pt-2 md:py-2" style={{ paddingInlineStart: 16 + depth * 20 }}>
            {n.children ? (
              <button type="button" aria-label={`${is ? 'Close' : 'Open'} ${n.name}`} onClick={() => setOpen((o) => (is ? o.filter((x) => x !== n.code) : [...o, n.code]))} className="flex size-5 shrink-0 cursor-pointer items-center justify-center text-mist-300 outline-none after:absolute after:inset-0 focus-visible:after:outline-2 focus-visible:after:-outline-offset-2 focus-visible:after:outline-white">
                <span className={cx('text-xs leading-none transition-transform', is && 'rotate-90')} aria-hidden>
                  ›
                </span>
              </button>
            ) : (
              <span className="w-5 shrink-0" />
            )}
            <span className="font-mono text-xs text-mist-500">{n.code}</span>
            <span className="min-w-0">
              <span className={cx('block truncate', depth === 0 ? 'text-mist-100' : 'text-mist-300')}>{n.name}</span>
              {n.note && <span className="block truncate text-[11px] text-mist-500">{n.note}</span>}
            </span>
          </div>
          <div className="hidden pe-4 text-end md:block">{n.normal === 'debit' && n.amount}</div>
          <div className="hidden pe-4 text-end md:block">{n.normal === 'credit' && n.amount}</div>
          <div className="flex items-baseline justify-between pb-2 pe-4 md:hidden" style={{ paddingInlineStart: 48 + depth * 20 }}>
            <span className="text-[11px] text-mist-500">{n.normal === 'debit' ? 'Debit' : 'Credit'}</span>
            {n.amount}
          </div>
        </div>
        {is && n.children && <div role="group">{n.children.map((c) => line(c, depth + 1))}</div>}
      </div>
    );
  };
  return (
    <div className="bg-ink-850">
      <div className="hidden h-12 grid-cols-[minmax(0,1fr)_190px_190px] items-center bg-ink-750 text-sm font-semibold text-mist-100 md:grid">
        <span className="px-4">Account</span>
        <span className="px-4 text-end">Debit</span>
        <span className="px-4 text-end">Credit</span>
      </div>
      <div role="tree" aria-label={label}>
        {nodes.map((n) => line(n, 0))}
      </div>
    </div>
  );
}
