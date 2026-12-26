// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import type { ReactNode } from 'react';
import { cx } from '../ui/primitives';

/** Label and value pairs, split by hairlines. For details that are read, not compared. */
export function Facts({ rows, className }: { rows: [string, ReactNode][]; className?: string }) {
  return (
    <dl className={cx('divide-y divide-ink-750', className)}>
      {rows.map(([k, v]) => (
        <div key={String(k)} className="grid grid-cols-[minmax(96px,38%)_minmax(0,1fr)] gap-3 py-2 text-sm">
          <dt className="text-mist-400">{k}</dt>
          <dd className="min-w-0 text-mist-100">{v}</dd>
        </div>
      ))}
    </dl>
  );
}
