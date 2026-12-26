// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import type { ReactNode } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

/**
 * The workbench: the queue, the case, and what is known around it, each with its own scroll.
 * On a tablet the surroundings move under the case; on a phone the queue is a page of its own.
 */
export function Workbench({
  title,
  head,
  list,
  children,
  side,
  dock,
  showList = false,
}: {
  title: string;
  head: ReactNode;
  list: ReactNode;
  children: ReactNode;
  side?: ReactNode;
  dock?: ReactNode;
  showList?: boolean;
}) {
  return (
    <div className="grid min-h-[calc(100dvh-48px)] grid-cols-1 lg:h-[calc(100dvh-48px)] lg:grid-cols-[336px_minmax(0,1fr)] lg:overflow-hidden">
      <h1 className="sr-only">{title}</h1>
      <section
        aria-label={title}
        className={cx(
          'min-h-0 border-e border-ink-750 bg-ink-850 lg:flex lg:flex-col',
          showList ? 'flex flex-col' : 'hidden',
        )}
      >
        <div className="shrink-0 border-b border-ink-750 px-4 py-4">{head}</div>
        <div className="scroll-thin min-h-0 flex-1 overflow-y-auto">{list}</div>
      </section>
      <section
        aria-label={en.case.open}
        className={cx('min-h-0 min-w-0 flex-col lg:flex', showList ? 'hidden' : 'flex')}
      >
        <div className="scroll-thin min-h-0 flex-1 overflow-y-auto">
          <div className={cx('grid min-h-full grid-cols-1', !!side && 'xl:grid-cols-[minmax(0,1fr)_320px]')}>
            <div className="min-w-0 px-4 py-5 sm:px-6 lg:px-8 lg:py-6">{children}</div>
            {side && (
              <aside className="border-t border-ink-750 bg-ink-850/50 px-4 py-5 sm:px-6 xl:border-s xl:border-t-0 xl:px-5 xl:py-6">
                {side}
              </aside>
            )}
          </div>
        </div>
        {dock}
      </section>
    </div>
  );
}
