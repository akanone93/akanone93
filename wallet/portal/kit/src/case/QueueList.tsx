// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/a11y/useKeyWithClickEvents: the list moves the choice by keyboard
// biome-ignore-all lint/a11y/useFocusableInteractive: the list holds the focus and names the active option
// biome-ignore-all lint/a11y/useSemanticElements: a list whose options hold more than a select can show
// biome-ignore-all lint/a11y/noNoninteractiveElementToInteractiveRole: a listbox built on a list
import { UserRound } from 'lucide-react';
import { type KeyboardEvent, type ReactNode, useId, useRef } from 'react';
import { useSingleKeys } from '../app/keys';
import { cx } from '../ui/primitives';
import { Deadline, type Urgency } from './Deadline';

export type QueueItem = {
  id: string;
  kind: string;
  title: ReactNode;
  meta?: ReactNode;
  amount?: ReactNode;
  deadline: string;
  urgency?: Urgency;
  takenBy?: string;
  done?: boolean;
};

function Item({ item: it, dom, on, choose }: { item: QueueItem; dom: string; on: boolean; choose: () => void }) {
  return (
    <li
      id={dom}
      data-id={it.id}
      role="option"
      aria-selected={on}
      onClick={choose}
      className={cx(
        'relative cursor-pointer px-4 py-3',
        on
          ? 'bg-ink-750 before:absolute before:inset-y-0 before:start-0 before:w-[3px] before:bg-accent'
          : 'hover:bg-ink-800',
        it.done && 'opacity-55',
      )}
    >
      <div className="flex items-center gap-2 text-xs text-mist-400">
        <span className="flex-1 truncate">{it.kind}</span>
        <Deadline text={it.deadline} urgency={it.urgency} />
      </div>
      <div className="mt-1 flex items-baseline gap-3">
        <span className="min-w-0 flex-1 truncate text-sm text-mist-100">{it.title}</span>
        {it.amount}
      </div>
      {(it.meta || it.takenBy) && (
        <div className="mt-0.5 flex items-center gap-2 text-xs text-mist-400">
          <span className="min-w-0 flex-1 truncate">{it.meta}</span>
          {it.takenBy && (
            <span className="inline-flex shrink-0 items-center gap-1 text-mist-300">
              <UserRound size={11} aria-hidden /> {it.takenBy}
            </span>
          )}
        </div>
      )}
    </li>
  );
}

/** The list beside the case. Up and down (or J and K) move, and the case follows at once. */
export function QueueList({
  items,
  value,
  onChange,
  label,
}: {
  items: QueueItem[];
  value: string;
  onChange: (id: string) => void;
  label: string;
}) {
  const box = useRef<HTMLUListElement>(null);
  const id = useId();
  const move = (d: number) => {
    const i = items.findIndex((x) => x.id === value);
    const n = items[Math.min(items.length - 1, Math.max(0, i + d))];
    if (n) {
      onChange(n.id);
      box.current?.querySelector(`[data-id="${n.id}"]`)?.scrollIntoView({ block: 'nearest' });
    }
  };
  useSingleKeys([
    { key: 'j', says: '', act: () => move(1) },
    { key: 'k', says: '', act: () => move(-1) },
  ]);
  const onKey = (e: KeyboardEvent) => {
    const d = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (d) {
      e.preventDefault();
      move(d);
    }
  };
  return (
    <ul
      ref={box}
      role="listbox"
      aria-label={label}
      aria-activedescendant={`${id}-${value}`}
      tabIndex={0}
      onKeyDown={onKey}
      className="divide-y divide-ink-750 outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
    >
      {items.map((it) => (
        <Item key={it.id} item={it} dom={`${id}-${it.id}`} on={it.id === value} choose={() => onChange(it.id)} />
      ))}
    </ul>
  );
}
