// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { type ReactNode, useState } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

/* ---- The chart of accounts -------------------------------------------------------------------- */

export type AccountNode = {
  code: string;
  name: string;
  note?: string;
  normal: 'debit' | 'credit';
  amount: ReactNode;
  children?: AccountNode[];
  to?: string;
};

/** Accounts as a tree with their balances. Debit balances stand left, credit balances right, as on paper. */
export function AccountTree({
  nodes,
  open: start = [],
  label,
}: {
  nodes: AccountNode[];
  open?: string[];
  label: string;
}) {
  const [open, setOpen] = useState<string[]>(start);
  const line = (n: AccountNode, depth: number): ReactNode => {
    const is = open.includes(n.code);
    return (
      <div
        key={n.code}
        role="treeitem"
        tabIndex={-1}
        aria-expanded={n.children ? is : undefined}
        aria-level={depth + 1}
      >
        <div
          className={cx(
            'relative grid grid-cols-1 items-center border-t border-ink-750 text-sm hover:bg-ink-800 md:grid-cols-[minmax(0,1fr)_190px_190px] md:gap-x-4',
            depth === 0 ? 'min-h-12' : 'min-h-10',
          )}
        >
          <div
            className="flex min-w-0 items-center gap-3 pb-1 pe-2 pt-2 md:py-2"
            style={{ paddingInlineStart: 16 + depth * 20 }}
          >
            {n.children ? (
              <button
                type="button"
                aria-label={is ? en.table.close(n.name) : en.table.open(n.name)}
                onClick={() => setOpen((o) => (is ? o.filter((x) => x !== n.code) : [...o, n.code]))}
                className="flex size-5 shrink-0 cursor-pointer items-center justify-center text-mist-300 outline-none after:absolute after:inset-0 focus-visible:after:outline-2 focus-visible:after:-outline-offset-2 focus-visible:after:outline-white"
              >
                <span className={cx('text-xs leading-none transition-transform', is && 'rotate-90')} aria-hidden>
                  ›
                </span>
              </button>
            ) : (
              <span className="w-5 shrink-0" />
            )}
            <span className="font-mono text-xs text-mist-500">{n.code}</span>
            <span className="min-w-0">
              <span className={cx('block truncate', depth === 0 ? 'text-mist-100' : 'text-mist-300')}>{n.name}</span>
              {n.note && <span className="block truncate text-[11px] text-mist-500">{n.note}</span>}
            </span>
          </div>
          <div className="hidden pe-4 text-end md:block">{n.normal === 'debit' && n.amount}</div>
          <div className="hidden pe-4 text-end md:block">{n.normal === 'credit' && n.amount}</div>
          <div
            className="flex items-baseline justify-between pb-2 pe-4 md:hidden"
            style={{ paddingInlineStart: 48 + depth * 20 }}
          >
            <span className="text-[11px] text-mist-500">{n.normal === 'debit' ? en.signs.debit : en.signs.credit}</span>
            {n.amount}
          </div>
        </div>
        {is && n.children && (
          // biome-ignore lint/a11y/useSemanticElements: a group of tree items, not of form fields
          <div role="group">{n.children.map((c) => line(c, depth + 1))}</div>
        )}
      </div>
    );
  };
  return (
    <div className="bg-ink-850">
      <div className="hidden h-12 grid-cols-[minmax(0,1fr)_190px_190px] items-center bg-ink-750 text-sm font-semibold text-mist-100 md:grid">
        <span className="px-4">{en.table.account}</span>
        <span className="px-4 text-end">{en.signs.debit}</span>
        <span className="px-4 text-end">{en.signs.credit}</span>
      </div>
      <div role="tree" aria-label={label}>
        {nodes.map((n) => line(n, 0))}
      </div>
    </div>
  );
}
