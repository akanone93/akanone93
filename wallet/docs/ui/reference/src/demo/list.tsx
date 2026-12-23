/** A long list: 10,000 movements with search, state and sorting, all in the page at once. */
import { useMemo, useState } from 'react';
import { Search } from 'lucide-react';
import { StatusChip } from '../ui/primitives';
import { Segmented, Select, TextField } from '../ui/kit';
import { FilterBar, Footnote, PageTitle } from '../ui/patterns';
import { Amount } from '../ui/money';
import { states } from '../ui/states';
import { DataTable, type Column, type Sort } from '../ui/table';
import { CUR } from './data';

type Row = { ref: string; at: string; kind: string; route: string; state: string; minor: number };
const KINDS = ['To a phone number', 'Shop payment', 'Bill', 'Cash in', 'Cash out', 'To a bank account'];
const ROUTES = ['Wallet', 'Instant network', 'Batch network', 'Agent', 'Card'];
/** Which ways a kind can take, as places in ROUTES. */
const WAYS = [[0], [0, 4], [0, 1], [3], [3], [1, 1, 2]];
const STATES = ['completed', 'completed', 'completed', 'completed', 'completed', 'completed', 'completed', 'pending', 'completed', 'refused'];
const LETTERS = 'ABCDEFGHJKMNPQRSTVWXYZ23456789';

/** Invented rows from a small fixed calculation: every visit shows the same list. */
const ROWS: Row[] = Array.from({ length: 10_000 }, (_, i) => {
  let x = (i * 2_654_435_761 + 97) >>> 0;
  const next = (n: number) => ((x = (Math.imul(x ^ (x >>> 13), 1_540_483_477) + i) >>> 0), x % n);
  const code = Array.from({ length: 11 }, () => LETTERS[next(LETTERS.length)]).join('');
  const s = 14 * 3600 + 620 - i * 4;
  const d = ((s % 86_400) + 86_400) % 86_400;
  const kind = next(KINDS.length);
  return {
    ref: `${code.slice(0, 4)}-${code.slice(4, 8)}-${code.slice(8)}`,
    at: [d / 3600, (d / 60) % 60, d % 60].map((n) => String(Math.floor(n)).padStart(2, '0')).join(':'),
    kind: KINDS[kind],
    route: ROUTES[WAYS[kind][next(WAYS[kind].length)]],
    state: STATES[next(STATES.length)],
    minor: (next(9000) + 20) * 50,
  };
});

const COLS: Column<Row>[] = [
  { key: 'ref', head: 'Reference', role: 'title', cell: (r) => <span className="ltr font-mono text-[13px]">{r.ref}</span> },
  { key: 'at', head: 'Time', role: 'detail', cell: (r) => <span className="tnum text-mist-400">{r.at}</span> },
  { key: 'kind', head: 'Kind', role: 'detail', cell: (r) => r.kind },
  { key: 'route', head: 'Way', role: 'wide', cell: (r) => r.route },
  { key: 'state', head: 'State', role: 'state', cell: (r) => <StatusChip state={r.state} map={states('movement')} /> },
  { key: 'minor', head: 'Amount', role: 'amount', sortable: true, cell: (r) => <Amount minor={r.minor} currency={CUR} /> },
];

export function Movements() {
  const [text, setText] = useState('');
  const [state, setState] = useState('all');
  const [kind, setKind] = useState('all');
  const [route, setRoute] = useState('all');
  const [sort, setSort] = useState<Sort>({ key: 'at', dir: 'desc' });
  const rows = useMemo(() => {
    const t = text.trim().toUpperCase();
    const f = ROWS.filter((r) => (state === 'all' || r.state === state) && (kind === 'all' || r.kind === kind) && (route === 'all' || r.route === route) && (!t || r.ref.includes(t)));
    return sort.key === 'minor' ? [...f].sort((a, b) => (a.minor - b.minor) * (sort.dir === 'asc' ? 1 : -1)) : f;
  }, [text, state, kind, route, sort]);
  return (
    <>
      <PageTitle section="Money" title="Movements" sub="Every payment, transfer and booking of today. A movement opens its road, its journal and its checks." />
      <FilterBar
        search={<TextField ariaLabel="Find a movement by its reference" icon={<Search size={14} />} placeholder="Reference" value={text} onChange={setText} className="w-full sm:w-64" />}
        timeWindow={<Segmented label="State" hideLabel size="sm" value={state} onChange={setState} options={[{ value: 'all', label: 'All' }, { value: 'completed', label: 'Done' }, { value: 'pending', label: 'Outcome open' }, { value: 'refused', label: 'Refused' }]} />}
        fields={(stacked) => (
          <>
            <Select compact={!stacked} label={stacked ? 'Kind' : undefined} ariaLabel="Kind" value={kind} onChange={setKind} items={[{ value: 'all', label: stacked ? 'All' : 'Kind: all' }, ...KINDS.map((k) => ({ value: k, label: k }))]} className={stacked ? 'w-full' : 'w-48'} />
            <Select compact={!stacked} label={stacked ? 'Way' : undefined} ariaLabel="Way" value={route} onChange={setRoute} items={[{ value: 'all', label: stacked ? 'All' : 'Way: all' }, ...ROUTES.map((k) => ({ value: k, label: k }))]} className={stacked ? 'w-full' : 'w-44'} />
          </>
        )}
        active={(kind !== 'all' ? 1 : 0) + (route !== 'all' ? 1 : 0) + (state !== 'all' ? 1 : 0) + (text ? 1 : 0)}
        onClear={() => { setText(''); setState('all'); setKind('all'); setRoute('all'); }}
        right={<span className="tnum px-2 text-xs text-mist-400">{rows.length.toLocaleString('en-GB')} movements</span>}
      />
      <DataTable rows={rows} columns={COLS} rowKey={(r) => r.ref} to={() => '/operations/movements/1'} caption="Movements of today" empty={{ title: 'No movement matches', hint: 'Clear the filters or look for another reference.' }} sort={sort} onSort={setSort} />
      <Footnote>Only the rows near the screen are drawn. The browser’s own search does not find the others; the field above does.</Footnote>
    </>
  );
}
