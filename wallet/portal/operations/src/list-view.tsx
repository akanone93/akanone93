// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Any described list: filters of the operation, rows in blocks of 50, the place kept. */
import { ChoiceField } from '@wallet/portal-kit/forms/Fields';
import { type Column, DataTable } from '@wallet/portal-kit/table';
import { Plain } from '@wallet/portal-kit/text';
import { useEffect, useState } from 'react';
import { Link, useLocation, useNavigate } from 'react-router';
import type { Client } from './client';
import { addressOf, type Rights } from './guard';
import { blockOf, blockRead, places } from './lists';
import { filtersOf, fromAddress, toAddress } from './parts';
import type { Record_ } from './wire';
import { wordsOf } from './words';

const idOf = (row: Record_, rights: Rights): string | null => {
  for (const value of Object.values(row)) {
    const to = typeof value === 'string' ? addressOf(value, rights) : null;
    if (to) return to;
  }
  return null;
};

function columnsOf(names: readonly string[], rows: readonly Record_[]): Column<Record_>[] {
  const shown = names.length > 0 ? names : Object.keys(rows[0] ?? {}).slice(0, 5);
  return shown.map((name, i) => ({
    key: name,
    head: wordsOf(name),
    // Only two columns and the state on a narrow table (PRT-010: nothing sticks out).
    role: i === 0 ? 'title' : name === 'state' ? 'state' : i === 1 ? 'detail' : 'wide',
    from: 960,
    cell: (row) => {
      const value = row[name];
      if (value === undefined) return 'Not known';
      return <Plain text={typeof value === 'object' ? JSON.stringify(value) : String(value)} />;
    },
  }));
}

type Props = {
  client: Client['call'];
  op: string;
  first: Record_;
  columns: readonly string[];
  rights: Rights;
  empty: string;
};

export function ListView({ client, op, first, columns, rights, empty }: Props) {
  const { pathname, search } = useLocation();
  const go = useNavigate();
  const key = `${pathname}${search}`;
  const chosen = fromAddress(op, search);
  const head = blockRead(first);
  const [more, setMore] = useState(() => places.get(key) ?? { rows: [] as Record_[], next: null, scroll: 0 });
  const next = more.rows.length > 0 ? more.next : head.next;
  const rows = [...head.rows, ...more.rows];
  const [reading, setReading] = useState(false);
  const read = async () => {
    if (!next || reading) return;
    setReading(true);
    const found = await client(op, blockOf(op, chosen, next));
    setReading(false);
    if (found.kind !== 'ok') return;
    const block = blockRead(found.value);
    setMore((before) => ({ rows: [...before.rows, ...block.rows], next: block.next, scroll: before.scroll }));
  };
  useEffect(() => {
    scrollTo(0, places.get(key)?.scroll ?? 0);
  }, [key]);
  useEffect(() => {
    const keep = () => places.set(key, { ...more, scroll: scrollY });
    addEventListener('scroll', keep);
    keep();
    return () => removeEventListener('scroll', keep);
  }, [key, more]);
  return (
    <>
      {filtersOf(op).map(
        (filter) =>
          filter.codes && (
            <ChoiceField
              key={filter.name}
              label={wordsOf(filter.name)}
              value={chosen[filter.name] ?? ''}
              choices={filter.codes.map((c) => ({ value: c, label: wordsOf(c) }))}
              onChange={(value) => go(`${pathname}?${toAddress(op, { ...chosen, [filter.name]: value })}`)}
            />
          ),
      )}
      {rights.has('wallet.ops.export') && <Link to="/exports">Export</Link>}
      <DataTable
        caption={wordsOf(op.split('.')[1] ?? '')}
        rows={rows}
        columns={columnsOf(columns, rows)}
        rowKey={(row) => JSON.stringify(row)}
        {...(rows.some((row) => idOf(row, rights)) ? { to: (row: Record_) => idOf(row, rights) ?? pathname } : {})}
        empty={{ title: Object.keys(chosen).length > 0 ? 'Nothing with this filter.' : empty }}
        more={!!next}
        onMore={read}
      />
    </>
  );
}
