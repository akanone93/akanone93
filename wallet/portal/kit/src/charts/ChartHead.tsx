// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import type { ReactNode } from 'react';

/** A small caption with a title over any chart, so that every chart says what it shows and how to read it. */
export function ChartHead({ title, sub, right }: { title: string; sub?: ReactNode; right?: ReactNode }) {
  return (
    <div className="mb-4 flex items-start gap-3">
      <div className="min-w-0">
        <h2 className="text-base font-normal leading-6 text-mist-100">{title}</h2>
        {sub && <p className="mt-0.5 text-xs leading-[18px] text-mist-400">{sub}</p>}
      </div>
      {right && <div className="ms-auto shrink-0">{right}</div>}
    </div>
  );
}
