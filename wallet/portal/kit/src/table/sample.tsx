// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useState } from 'react';
import { BrowserRouter } from 'react-router';
import { AccountTree } from './AccountTree';
import { type Column, DataTable, type Sort } from './DataTable';

type Item = { ref: string; minor: number };
/** Invented rows from a small fixed calculation: every visit shows the same list. */
const ITEMS: Item[] = Array.from({ length: 10_000 }, (_, i) => ({
  ref: `M${100_000 + i}`,
  minor: (i * 7919) % 100_000,
}));
const COLUMNS: Column<Item>[] = [
  { key: 'ref', head: 'Reference', role: 'title', cell: (r) => r.ref },
  { key: 'amount', head: 'Amount', role: 'amount', sortable: true, cell: (r) => `ETB ${r.minor}` },
];

export default function TableSample() {
  const [sort, setSort] = useState<Sort>();
  const [picked, setPicked] = useState<string[]>([]);
  const rows = sort ? [...ITEMS].sort((a, b) => (sort.dir === 'asc' ? a.minor - b.minor : b.minor - a.minor)) : ITEMS;
  return (
    <BrowserRouter>
      <div className="space-y-6">
        <AccountTree
          label="Chart of accounts"
          open={['1000']}
          nodes={[
            {
              code: '1000',
              name: 'Assets',
              normal: 'debit',
              amount: 'ETB 10.00',
              children: [{ code: '1100', name: 'Banks', normal: 'debit', amount: 'ETB 10.00' }],
            },
          ]}
        />
        <DataTable
          rows={rows}
          columns={COLUMNS}
          rowKey={(r) => r.ref}
          to={(r) => `/movements/${r.ref}`}
          caption="Movements"
          empty={{ title: 'No movement matches' }}
          sort={sort}
          onSort={setSort}
          selected={picked}
          onSelect={setPicked}
        />
      </div>
    </BrowserRouter>
  );
}
