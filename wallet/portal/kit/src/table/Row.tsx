// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Link } from 'react-router';
import { en } from '../messages/en';
import { cx, Skeleton } from '../ui/primitives';
import { Box } from './Box';
import { atEnd, type Column, ROW_LINK, room } from './columns';

export type RowProps<T> = {
  row: T;
  id: string;
  columns: Column<T>[];
  to?: (row: T) => string;
  picked: boolean;
  onPick?: () => void;
  index?: number;
  height?: number;
};

export function Row<T>({ row, id, columns, to, picked, onPick, index, height }: RowProps<T>) {
  const title = columns.find((c) => c.role === 'title');
  return (
    <tr
      aria-rowindex={index}
      style={height ? { height } : undefined}
      className={cx('relative', to && 'cursor-pointer', picked && '[&>td]:!bg-ink-750')}
    >
      {onPick && (
        <td className="relative z-10">
          <Box on={picked} label={en.table.choose(id)} change={onPick} />
        </td>
      )}
      {columns.map((c) => (
        <td
          key={c.key}
          className={cx(atEnd(c) ? 'tnum !text-end' : 'wrap-anywhere', c.role === 'title' && '!text-mist-100', room(c))}
        >
          {c === title && to ? (
            <Link to={to(row)} className={ROW_LINK}>
              {c.cell(row)}
            </Link>
          ) : (
            c.cell(row)
          )}
        </td>
      ))}
    </tr>
  );
}

export function Waiting<T>({ columns }: { columns: Column<T>[] }) {
  return ['a', 'b', 'c', 'd', 'e', 'f'].map((row) => (
    <tr key={row}>
      {columns.map((c) => (
        <td key={c.key} className={cx(room(c))}>
          <Skeleton className={cx('h-3.5', c.role === 'title' ? 'w-40' : 'w-20', atEnd(c) && 'ms-auto')} />
        </td>
      ))}
    </tr>
  ));
}
