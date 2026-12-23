// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import type { LucideIcon } from 'lucide-react';
import { NavLink, Outlet } from 'react-router';
import { BackOfficeLayout, PageTitle } from '../ui/patterns';
import { Card, Empty } from '../ui/primitives';

/** The mark on the construction of the standard: an accent tile with white strokes. */
function Mark() {
  return (
    <svg width="24" height="24" viewBox="0 0 32 32" aria-hidden="true">
      <rect width="32" height="32" fill="#0f62fe" />
      <path d="M5 21.5h22" stroke="#ffffff" strokeWidth="2.6" strokeLinecap="round" />
      <circle cx="10.5" cy="14" r="3.6" fill="none" stroke="#ffffff" strokeWidth="2.6" />
      <circle cx="21.5" cy="14" r="4.6" fill="#ffffff" />
    </svg>
  );
}

export type Section = { to: string; label: string; icon: LucideIcon };

/**
 * The frame of a portal shell: the 48px header, the side navigation and the open page.
 * It holds no text, calls nothing and decides nothing; it shows what it receives.
 */
export function Frame({ name, home, sectionsLabel, sections }: FrameProps) {
  return (
    <div className="min-h-dvh">
      <header className="sticky top-0 z-40 flex h-12 items-stretch border-b border-ink-750 bg-ink-900/95 backdrop-blur-md">
        <NavLink
          to="/"
          aria-label={home}
          className="flex items-center gap-2.5 px-4 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
        >
          <Mark />
          <span className="text-[15px] font-semibold tracking-[0.2px] text-mist-100">{name}</span>
        </NavLink>
      </header>
      {/* Below lg a short page would otherwise spread its height between the section strip and the title. */}
      <main className="max-lg:*:content-start">
        <BackOfficeLayout label={sectionsLabel} items={sections.map((s) => ({ ...s, end: true }))}>
          <Outlet />
        </BackOfficeLayout>
      </main>
    </div>
  );
}

export type FrameProps = { name: string; home: string; sectionsLabel: string; sections: Section[] };

/** A page that has nothing to show yet: its title block and the empty state. */
export function EmptyPage({ title, sub, emptyTitle, emptyHint }: EmptyPageProps) {
  return (
    <>
      <PageTitle title={title} sub={sub} />
      <Card className="p-4">
        <Empty title={emptyTitle} hint={emptyHint} />
      </Card>
    </>
  );
}

export type EmptyPageProps = { title: string; sub: string; emptyTitle: string; emptyHint: string };
