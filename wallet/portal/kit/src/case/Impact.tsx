// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { AlertTriangle } from 'lucide-react';
import type { ReactNode } from 'react';
import { en } from '../messages/en';

/** What a change would have done to the last 30 days: the trial run, in three or four figures. */
export function Impact({
  items,
}: {
  items: { label: string; value: ReactNode; note: ReactNode; tone?: 'plain' | 'watch' }[];
}) {
  return (
    <div className="grid grid-cols-1 gap-px bg-ink-750 sm:grid-cols-2 xl:grid-cols-4">
      {items.map((i) => (
        <div key={i.label} className="relative bg-ink-850 p-4">
          {i.tone === 'watch' && (
            <AlertTriangle size={14} className="absolute end-4 top-4 text-amber-400" aria-label={en.signs.look} />
          )}
          <div className="text-sm text-mist-300">{i.label}</div>
          <div className="tnum mt-2 text-2xl font-light leading-8 text-mist-100">{i.value}</div>
          <div className="mt-1 text-xs leading-[18px] text-mist-400">{i.note}</div>
        </div>
      ))}
    </div>
  );
}
