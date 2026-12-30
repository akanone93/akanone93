// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Any described list: filters of the operation, rows in blocks of 50, the place kept. */

import { useEffect, useState } from 'react';
import { Link, useLocation, useNavigate } from 'react-router';
import type { Client } from '../engine/client';
import type { Rights } from '../engine/guard';
import { blockRead, type Filter, places } from '../engine/lists';
import { cellOf } from '../engine/show';
import type { Record_ } from '../engine/wire';
import { wordsOf } from '../engine/words';
import { ChoiceField, Form, TextField } from '../forms/Fields';
import { type Column, DataTable } from '../table/DataTable';
import { Plain } from '../text/Plain';
import { Button } from '../ui/primitives';

/** What differs between the portals. */
export type Lists = {
  addressOf: (text: string, rights: Rights) => string | null;
  addressOfRecord?: (record: Record_, rights: Rights) => string | null;
  blockOf: (op: string, chosen: Readonly<Record<string, string>>, token?: string) => Record_;
  filtersOf: (op: string) => Filter[];
  fromAddress: (op: string, query: string) => Record<string, string>;
  toAddress: (op: string, chosen: Readonly<Record<string, string>>) => string;
  /** A link beside the filters for a person with this right. */
  exports?: { right: string; to: string };
};

const idOf = (row: Record_, rights: Rights, lists: Lists): string | null => {
  const own = lists.addressOfRecord?.(row, rights);
  if (own) return own;
  for (const value of Object.values(row)) {
    const to = typeof value === 'string' ? lists.addressOf(value, rights) : null;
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
    cell: (row) => <Plain text={cellOf(row[name])} />,
  }));
}

export type Save = (name: string, chosen: Readonly<Record<string, string>>) => Promise<string | null>;

/** A set of filters gets a name; the find box opens it again. */
function SaveFilters({ chosen, save }: { chosen: Readonly<Record<string, string>>; save: Save }) {
  const [name, setName] = useState('');
  const [said, setSaid] = useState<string | null>(null);
  const [kept, setKept] = useState(false);
  const [busy, setBusy] = useState(false);
  const send = async () => {
    if (busy) return;
    setBusy(true);
    const wrong = await save(name, chosen);
    setBusy(false);
    setSaid(wrong);
    setKept(!wrong);
  };
  const change = (text: string) => {
    setName(text);
    setKept(false);
  };
  return (
    <Form name="Save these filters" onSend={send}>
      <TextField label="Name of these filters" value={name} onChange={change} error={said} />
      <Button type="submit" variant="soft" busy={busy} disabled={busy || !name.trim()}>
        Save these filters
      </Button>
      {kept && <p role="status">Saved. "Find" opens it.</p>}
    </Form>
  );
}

type Props = {
  lists: Lists;
  client: Client['call'];
  op: string;
  first: Record_;
  /** What the page has fixed, such as the record it is about; every block asks for it again. */
  fixed?: Record_;
  columns: readonly string[];
  rights: Rights;
  empty: string;
  /** Absent where the person may not save filters. */
  save?: Save;
};

export function ListView({ client, op, first, fixed = {}, columns, rights, empty, lists, save }: Props) {
  const { pathname, search } = useLocation();
  const go = useNavigate();
  const key = `${pathname}${search}`;
  const chosen = lists.fromAddress(op, search);
  const head = blockRead(first);
  const [more, setMore] = useState(() => places.get(key) ?? { rows: [] as Record_[], next: null, scroll: 0 });
  const next = more.rows.length > 0 ? more.next : head.next;
  const rows = [...head.rows, ...more.rows];
  const [reading, setReading] = useState(false);
  const read = async () => {
    if (!next || reading) return;
    setReading(true);
    const found = await client(op, { ...fixed, ...lists.blockOf(op, chosen, next) });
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
      {lists
        .filtersOf(op)
        .map(
          (filter) =>
            filter.codes && (
              <ChoiceField
                key={filter.name}
                label={wordsOf(filter.name)}
                value={chosen[filter.name] ?? ''}
                choices={filter.codes.map((c) => ({ value: c, label: wordsOf(c) }))}
                onChange={(value) => go(`${pathname}?${lists.toAddress(op, { ...chosen, [filter.name]: value })}`)}
              />
            ),
        )}
      {save && Object.keys(chosen).length > 0 && <SaveFilters key={search} chosen={chosen} save={save} />}
      {lists.exports && rights.has(lists.exports.right) && <Link to={lists.exports.to}>Export</Link>}
      <DataTable
        caption={wordsOf(op.split('.')[1] ?? '')}
        rows={rows}
        columns={columnsOf(columns, rows)}
        rowKey={(row) => JSON.stringify(row)}
        {...(rows.some((row) => idOf(row, rights, lists))
          ? { to: (row: Record_) => idOf(row, rights, lists) ?? pathname }
          : {})}
        empty={{ title: Object.keys(chosen).length > 0 ? 'Nothing with this filter.' : empty }}
        more={!!next}
        onMore={read}
      />
    </>
  );
}
