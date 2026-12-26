// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { useEffect, useRef, useState } from 'react';
import { Link } from 'react-router';
import { Skeleton } from '../ui/primitives';
import { type Column, LONG, ROW_LINK } from './columns';

type Props<T> = {
  rows: T[] | null;
  columns: Column<T>[];
  rowKey: (row: T) => string;
  to?: (row: T) => string;
  wide: boolean;
};

/** On phones a long list grows while it is read. */
function useGrowing(total: number, wide: boolean) {
  const [shown, setShown] = useState(LONG);
  const end = useRef<HTMLLIElement>(null);
  const cut = !wide && total > shown;
  useEffect(() => {
    if (!cut || !end.current) return;
    const o = new IntersectionObserver((e) => e.some((x) => x.isIntersecting) && setShown(shown + LONG), {
      rootMargin: '1200px',
    });
    o.observe(end.current);
    return () => o.disconnect();
  }, [cut, shown]);
  return { shown: wide ? total : shown, cut, end };
}

export function Cards<T>({ rows, columns, rowKey, to, wide }: Props<T>) {
  const by = (role: Column<T>['role']) => columns.filter((c) => c.role === role);
  const title = by('title')[0];
  const { shown, cut, end } = useGrowing(rows?.length ?? 0, wide);
  return (
    <ul className="divide-y divide-ink-750 md:hidden">
      {(rows ?? []).slice(0, shown).map((r) => (
        <li key={rowKey(r)} className="relative flex items-start gap-4 px-4 py-3">
          <div className="min-w-0 flex-1">
            <div className="truncate text-sm text-mist-100">
              {to && title ? (
                <Link to={to(r)} className={ROW_LINK}>
                  {title.cell(r)}
                </Link>
              ) : (
                title?.cell(r)
              )}
            </div>
            <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-mist-400">
              {by('detail').map((c) => (
                <span key={c.key}>{c.cell(r)}</span>
              ))}
            </div>
          </div>
          <div className="tnum shrink-0 text-end text-sm">
            {by('amount')
              .slice(0, 1)
              .map((c) => (
                <div key={c.key}>{c.cell(r)}</div>
              ))}
            {by('state').map((c) => (
              <div key={c.key} className="mt-1 flex justify-end text-xs text-mist-300">
                {c.cell(r)}
              </div>
            ))}
          </div>
        </li>
      ))}
      {!rows &&
        ['a', 'b', 'c', 'd', 'e'].map((key) => (
          <li key={key} className="px-4 py-3">
            <Skeleton className="h-9 w-full" />
          </li>
        ))}
      {cut && (
        <li ref={end} className="px-4 py-3">
          <Skeleton className="h-9 w-full" />
        </li>
      )}
    </ul>
  );
}
