// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * One table for every list. From md up it is the standard's `ctable`; below md each row becomes a
 * card. Columns say what they are (title, amount, state, detail), and both layouts follow from it.
 * Above 200 rows only the visible part is in the page, so 10,000 rows scroll like 50.
 */
import { ArrowDown } from 'lucide-react';
import { type ReactNode, useRef } from 'react';
import { en } from '../messages/en';
import { Button, cx, Empty } from '../ui/primitives';
import { Box } from './Box';
import { Cards } from './Cards';
import { type Column, LONG, type Sort } from './columns';
import { Head } from './Head';
import { Row, Waiting } from './Row';
import { useRowsInView, useWide } from './useRows';

export type { Column, Sort } from './columns';

export type TableProps<T> = {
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
};

function Chosen<T>({ selected = [], onSelect, bulk }: TableProps<T>) {
  if (!onSelect || selected.length === 0) return null;
  return (
    <div className="flex min-h-12 flex-wrap items-center gap-3 bg-accent-strong px-4 text-sm text-white">
      <span className="tnum">{en.table.chosen(selected.length)}</span>
      <div className="ms-auto flex items-center gap-2">
        {bulk?.(selected)}
        <button
          type="button"
          onClick={() => onSelect([])}
          className="h-8 cursor-pointer px-3 outline-none hover:bg-white/10 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
        >
          {en.table.clear}
        </button>
      </div>
    </div>
  );
}

function Wide<T>(props: TableProps<T> & { wide: boolean }) {
  const { rows, columns, rowKey, to, caption, sort, onSort, selected = [], onSelect, dense, wide } = props;
  const count = rows?.length ?? 0;
  const long = count > LONG;
  const height = dense ? 40 : 48;
  const body = useRef<HTMLTableSectionElement>(null);
  const range = useRowsInView(body, count, height, long && wide);
  const all = count > 0 && selected.length === count;
  const toggle = (k: string) => onSelect?.(selected.includes(k) ? selected.filter((x) => x !== k) : [...selected, k]);
  return (
    <table
      className={cx('ctable hidden md:table', dense && 'compact', long && '[&_td]:whitespace-nowrap')}
      aria-rowcount={long ? count + 1 : undefined}
    >
      <caption className="sr-only">{caption}</caption>
      <thead>
        <tr>
          {onSelect && rows && (
            <th className="w-12">
              <Box
                on={all}
                some={selected.length > 0}
                label={en.table.all}
                change={() => onSelect(all ? [] : rows.map(rowKey))}
              />
            </th>
          )}
          {columns.map((c) => (
            <Head key={c.key} column={c} sort={sort} onSort={onSort} />
          ))}
        </tr>
      </thead>
      <tbody ref={body}>
        {range.from > 0 && <tr aria-hidden style={{ height: range.from * height }} />}
        {!rows && <Waiting columns={columns} />}
        {rows?.slice(range.from, range.to).map((r, i) => {
          const k = rowKey(r);
          return (
            <Row
              key={k}
              row={r}
              id={k}
              columns={columns}
              to={to}
              picked={selected.includes(k)}
              onPick={onSelect && (() => toggle(k))}
              index={long ? range.from + i + 2 : undefined}
              height={long ? height : undefined}
            />
          );
        })}
        {range.to < count && <tr aria-hidden style={{ height: (count - range.to) * height }} />}
      </tbody>
    </table>
  );
}

export function DataTable<T>(props: TableProps<T>) {
  const { rows, columns, rowKey, to, empty, more, onMore } = props;
  const wide = useWide();
  const long = (rows?.length ?? 0) > LONG;
  if (rows && !rows.length) {
    return (
      <div className="bg-ink-850">
        <Empty title={empty.title} hint={empty.hint} />
      </div>
    );
  }
  return (
    <div className="@container bg-ink-850">
      <Chosen {...props} />
      {(wide || !long) && <Wide {...props} wide={wide} />}
      {(!wide || !long) && <Cards rows={rows} columns={columns} rowKey={rowKey} to={to} wide={wide} />}
      {more && (
        <div className="border-t border-ink-750 p-2">
          <Button variant="ghost" size="sm" onClick={onMore}>
            {en.table.more}
            <ArrowDown size={14} />
          </Button>
        </div>
      )}
    </div>
  );
}
