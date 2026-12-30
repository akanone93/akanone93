// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/correctness/useExhaustiveDependencies: the path is what moves the view
import { ArrowRight } from 'lucide-react';
import { type ReactNode, useEffect } from 'react';
import { NavLink, useLocation } from 'react-router';

/** Stays under the header on every page about one customer, agent, merchant or company. */
export function SubjectBar({
  mark,
  name,
  line,
  chips,
  right,
}: {
  mark: ReactNode;
  name: ReactNode;
  line: ReactNode;
  chips?: ReactNode;
  right?: ReactNode;
}) {
  return (
    <div className="sticky top-12 z-20 flex flex-wrap items-center gap-x-4 gap-y-2 border-b border-ink-750 bg-ink-850/95 px-4 py-3 backdrop-blur sm:px-6 lg:px-8">
      <span className="flex size-10 shrink-0 items-center justify-center bg-ink-750 text-mist-200">{mark}</span>
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-2">
          <h1 className="text-base text-mist-100">{name}</h1>
          {chips}
        </div>
        <div className="mt-0.5 truncate text-xs text-mist-400">{line}</div>
      </div>
      {right && <div className="ms-auto flex flex-wrap items-center gap-2">{right}</div>}
    </div>
  );
}

/** The actions beside a page title. On a narrow phone they take a second line instead of widening the page. */
export function Actions({ children }: { children: ReactNode }) {
  return <div className="flex min-w-0 flex-wrap items-center gap-2 sm:justify-end">{children}</div>;
}

/** A link that leads from one record to the next, with what will be found there. */
export function Onward({ to, title, note }: { to: string; title: string; note?: ReactNode }) {
  return (
    <NavLink
      to={to}
      className="group flex items-center gap-3 bg-ink-850 px-4 py-3 text-sm outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
    >
      <span className="min-w-0 flex-1">
        <span className="block text-mist-100">{title}</span>
        {note && <span className="mt-0.5 block text-xs text-mist-400">{note}</span>}
      </span>
      <ArrowRight size={14} aria-hidden className="text-mist-500 group-hover:text-mist-100 rtl:rotate-180" />
    </NavLink>
  );
}

/** Goes to the top when the page changes; the side bar and its scroll position stay. */
export function ScrollTop() {
  const { pathname } = useLocation();
  useEffect(() => window.scrollTo(0, 0), [pathname]);
  return null;
}
