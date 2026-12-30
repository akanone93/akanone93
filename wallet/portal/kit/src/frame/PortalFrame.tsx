// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The frame of a signed-in portal: header, navigation in groups, tabs of the entry, the open page. */
import type { ReactNode } from 'react';
import { NavLink } from 'react-router';

export type NavEntry = { group: string; label: string; to: string; count?: number | null };
export type Tab = { to: string; label: string };

const FOCUS = 'outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white';
const link = ({ isActive }: { isActive: boolean }) =>
  `flex min-h-10 items-center gap-2 px-4 text-sm whitespace-nowrap ${FOCUS} ${
    isActive ? 'bg-ink-750 font-semibold text-mist-100' : 'text-mist-300 hover:bg-ink-800'
  }`;

function Entries({ entries }: { entries: readonly NavEntry[] }) {
  return entries.map((entry, i) => (
    <div key={entry.to} className="contents">
      {entry.group && entry.group !== entries[i - 1]?.group && (
        <div className="px-4 pt-4 pb-1 text-xs text-mist-400 max-lg:hidden">{entry.group}</div>
      )}
      <NavLink to={entry.to} end={entry.to === '/'} className={link}>
        <span className="flex-1">{entry.label}</span>
        {entry.count ? <span className="tnum text-xs">{entry.count}</span> : null}
      </NavLink>
    </div>
  ));
}

export function PortalFrame(props: {
  name: string;
  label: string;
  entries: readonly NavEntry[];
  tabs: readonly Tab[];
  right?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="min-h-dvh">
      <header className="sticky top-0 z-40 flex min-h-12 flex-wrap items-center gap-2 border-b border-ink-750 bg-ink-900 px-4">
        <span className="min-w-0 break-words text-[15px] font-semibold text-mist-100">{props.name}</span>
        <div className="ms-auto flex min-w-0 flex-wrap items-center justify-end gap-2">{props.right}</div>
      </header>
      <div className="grid grid-cols-1 lg:grid-cols-[264px_minmax(0,1fr)]">
        <aside className="min-w-0 border-ink-750 bg-ink-900 lg:border-e">
          <nav aria-label={props.label} className="flex overflow-x-auto lg:block">
            <Entries entries={props.entries} />
          </nav>
        </aside>
        <main className="min-w-0 space-y-4 p-4 lg:p-8">
          {props.tabs.length > 0 && (
            <nav aria-label={`${props.label}: pages`} className="flex overflow-x-auto">
              {props.tabs.map((tab) => (
                <NavLink key={tab.to} to={tab.to} end className={link}>
                  {tab.label}
                </NavLink>
              ))}
            </nav>
          )}
          {props.children}
        </main>
      </div>
    </div>
  );
}
