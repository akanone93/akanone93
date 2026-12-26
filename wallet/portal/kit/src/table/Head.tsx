// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { ArrowDown, ArrowUp, ChevronsUpDown } from 'lucide-react';
import { cx } from '../ui/primitives';
import { atEnd, type Column, room, type Sort } from './columns';

export function Head<T>({ column: c, sort, onSort }: { column: Column<T>; sort?: Sort; onSort?: (s: Sort) => void }) {
  const dir = sort?.key === c.key ? sort.dir : null;
  const Icon = dir === null ? ChevronsUpDown : dir === 'asc' ? ArrowUp : ArrowDown;
  return (
    <th
      scope="col"
      style={{ width: c.width }}
      aria-sort={dir === null ? undefined : dir === 'asc' ? 'ascending' : 'descending'}
      className={cx(atEnd(c) && '!text-end', room(c))}
    >
      {c.sortable && onSort ? (
        <button
          type="button"
          onClick={() => onSort({ key: c.key, dir: dir === 'desc' ? 'asc' : 'desc' })}
          className="inline-flex cursor-pointer items-center gap-1.5 outline-none hover:text-white focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white"
        >
          {c.head}
          <Icon size={13} aria-hidden className={dir === null ? 'text-mist-500' : undefined} />
        </button>
      ) : (
        c.head
      )}
    </th>
  );
}
