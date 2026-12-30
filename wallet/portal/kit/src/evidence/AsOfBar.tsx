// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { ArrowRight, History as HistoryIcon } from 'lucide-react';
import type { ReactNode } from 'react';
import { en } from '../messages/en';
import { Button } from '../ui/primitives';

/** Says that the page shows the past. The hatched edge stays in view until the present is back. */
export function AsOfBar({ when, onNow, children }: { when: string; onNow: () => void; children?: ReactNode }) {
  return (
    <div role="status" className="sticky top-12 z-20 mb-6 bg-ink-750">
      <div aria-hidden className="hatch h-1.5" />
      <div className="flex min-h-12 flex-wrap items-center gap-3 px-4 py-2 text-sm">
        <HistoryIcon size={16} aria-hidden className="text-mist-300" />
        <span className="text-mist-100">{en.evidence.asOn(when)}</span>
        <span className="text-mist-400">{children ?? en.evidence.frozen}</span>
        <Button size="sm" variant="tertiary" className="ms-auto" onClick={onNow}>
          {en.evidence.now}
          <ArrowRight size={14} />
        </Button>
      </div>
    </div>
  );
}
