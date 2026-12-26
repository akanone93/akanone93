// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** A live list: rows never move or appear by themselves; new ones wait behind a button. */
import { useState } from 'react';
import { en } from '../messages/en';
import { Plain } from '../text/Plain';
import { Button } from '../ui/primitives';

export type LiveRow = { id: string; text: string; value: string };

/** The shown rows in their order with their newest values, and how many wait. */
export function held(shown: readonly LiveRow[], latest: readonly LiveRow[]) {
  const by = new Map(latest.map((row) => [row.id, row]));
  const known = new Set(shown.map((row) => row.id));
  return { rows: shown.map((row) => by.get(row.id) ?? row), fresh: latest.filter((row) => !known.has(row.id)).length };
}

export function LiveList({ latest }: { latest: readonly LiveRow[] }) {
  const [shown, setShown] = useState(latest);
  const { rows, fresh } = held(shown, latest);
  return (
    <div className="bg-ink-850">
      <div className="min-h-10 px-4 py-1">
        {fresh > 0 && (
          <Button variant="soft" onClick={() => setShown(latest)}>
            {en.live.fresh(fresh)}
          </Button>
        )}
      </div>
      <table className="w-full text-sm">
        <caption className="sr-only">{en.live.table}</caption>
        <tbody className="divide-y divide-ink-750">
          {rows.map((row) => (
            <tr key={row.id} data-row={row.id}>
              <th scope="row" className="px-4 py-2 text-start font-normal text-mist-100">
                <Plain text={row.text} />
              </th>
              <td className="tnum px-4 py-2 text-end text-mist-300">{row.value}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
