// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Check } from 'lucide-react';
import { en } from '../messages/en';
import { Button, cx } from '../ui/primitives';

export type Step = { key: string; label: string; note?: string; by?: string; at?: string; blocked?: string };

function Item({ item: i, onConfirm }: { item: Step; onConfirm?: (key: string) => void }) {
  return (
    <li className="flex items-start gap-3 border-t border-ink-750 px-4 py-3 text-sm">
      <span
        aria-hidden
        className={cx(
          'mt-0.5 flex size-4 shrink-0 items-center justify-center',
          i.by ? 'bg-accent-strong text-white' : 'border border-mist-500',
        )}
      >
        {i.by && <Check size={12} strokeWidth={3} />}
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-mist-100">{i.label}</span>
        {(i.note || i.blocked) && (
          <span className={cx('block text-xs', i.blocked ? 'text-amber-200' : 'text-mist-400')}>
            {i.blocked ?? i.note}
          </span>
        )}
      </span>
      {i.by ? (
        <span className="tnum shrink-0 text-end text-xs text-mist-400">
          {i.by}
          <span className="block text-mist-500">{i.at}</span>
        </span>
      ) : (
        <Button size="sm" variant="soft" disabled={!!i.blocked} onClick={() => onConfirm?.(i.key)}>
          {en.evidence.confirm}
        </Button>
      )}
    </li>
  );
}

/** The parts of a checklist with who confirmed them: day opening, launch, customer switch. */
export function Checklist({ items, onConfirm }: { items: Step[]; onConfirm?: (key: string) => void }) {
  const done = items.filter((i) => i.by).length;
  return (
    <div className="bg-ink-850">
      <div className="flex items-center justify-between px-4 py-3 text-sm">
        <span className="tnum text-mist-100">{en.evidence.confirmed(done, items.length)}</span>
        <span className="flex gap-[2px]" aria-hidden>
          {items.map((i) => (
            <span
              key={i.key}
              className={cx('h-1 w-5', i.by ? 'bg-accent' : i.blocked ? 'hatch bg-ink-800' : 'bg-ink-600')}
            />
          ))}
        </span>
      </div>
      <ul>
        {items.map((i) => (
          <Item key={i.key} item={i} onConfirm={onConfirm} />
        ))}
      </ul>
    </div>
  );
}
