// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/correctness/useExhaustiveDependencies: the path is what moves the view
import { type LucideIcon, PanelLeftClose, PanelLeftOpen } from 'lucide-react';
import { type ReactNode, useEffect, useRef } from 'react';
import { NavLink, useLocation } from 'react-router';
import { en } from '../messages/en';
import { Tip } from '../ui/kit';
import { cx } from '../ui/primitives';

export type NavEntry = { to: string; label: string; icon: LucideIcon; count?: number; urgent?: boolean; end?: boolean };
export type NavGroup = { label?: string; items: NavEntry[] };

function Entry({ entry: n, folded }: { entry: NavEntry; folded: boolean }) {
  const link = (
    <NavLink
      to={n.to}
      end={n.end}
      aria-label={folded ? en.frame.item(n.label, n.count) : undefined}
      className={({ isActive }) =>
        cx(
          'relative flex h-10 items-center gap-3 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
          folded ? 'justify-center' : 'px-4',
          isActive
            ? 'bg-ink-750 font-semibold text-mist-100 before:absolute before:inset-y-0 before:start-0 before:w-[3px] before:bg-accent'
            : 'text-mist-300 hover:bg-ink-800 hover:text-mist-100',
        )
      }
    >
      <n.icon size={16} strokeWidth={1.75} aria-hidden />
      {!folded && <span className="min-w-0 flex-1 truncate">{n.label}</span>}
      {!folded && !!n.count && (
        <span
          className={cx(
            'tnum inline-flex items-center gap-1 text-xs font-normal',
            n.urgent ? 'text-amber-200' : 'text-mist-400',
          )}
        >
          {n.urgent && <span aria-hidden className="size-[6px] rotate-45 bg-amber-400" />}
          {n.count}
        </span>
      )}
      {folded && n.urgent && <span aria-hidden className="absolute end-2 top-2 size-[6px] rotate-45 bg-amber-400" />}
    </NavLink>
  );
  return folded ? (
    <Tip side="right" content={en.frame.item(n.label, n.count)}>
      {link}
    </Tip>
  ) : (
    link
  );
}

type SideProps = {
  groups: NavGroup[];
  scope?: ReactNode;
  foot?: ReactNode;
  folded: boolean;
  onFold: (v: boolean) => void;
  label: string;
};

function Side({ groups, scope, foot, folded, onFold, label }: SideProps) {
  return (
    <aside className="hidden border-e border-ink-750 bg-ink-900 lg:sticky lg:top-12 lg:flex lg:h-[calc(100dvh-48px)] lg:flex-col">
      {scope && !folded && (
        <div className="border-b border-ink-750 px-4 pb-4 pt-5">
          <div className="mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300">{en.frame.showing}</div>
          {scope}
        </div>
      )}
      <nav aria-label={label} className="scroll-thin min-h-0 flex-1 overflow-y-auto pb-4">
        {groups.map((g, i) => (
          <div
            key={g.label ?? g.items[0]?.to}
            className={cx(i > 0 && (folded ? 'mt-2 border-t border-ink-750 pt-2' : 'mt-3'), i === 0 && 'pt-2')}
          >
            {g.label && !folded && <div className="flex h-8 items-center px-4 text-xs text-mist-500">{g.label}</div>}
            {g.items.map((n) => (
              <Entry key={n.to} entry={n} folded={folded} />
            ))}
          </div>
        ))}
      </nav>
      {foot && !folded && (
        <div className="border-t border-ink-750 px-4 py-4 text-xs leading-[18px] text-mist-400">{foot}</div>
      )}
      <button
        type="button"
        onClick={() => onFold(!folded)}
        aria-label={folded ? en.frame.unfold : en.frame.fold}
        className="flex h-10 shrink-0 cursor-pointer items-center gap-3 border-t border-ink-750 px-4 text-xs text-mist-500 outline-none hover:bg-ink-800 hover:text-mist-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
      >
        {folded ? <PanelLeftOpen size={16} strokeWidth={1.75} /> : <PanelLeftClose size={16} strokeWidth={1.75} />}
        {!folded && en.frame.foldWord}
      </button>
    </aside>
  );
}

function Strip({ groups, label }: { groups: NavGroup[]; label: string }) {
  // On phones the open section is brought into view in the strip.
  const strip = useRef<HTMLElement>(null);
  const { pathname } = useLocation();
  useEffect(() => {
    const on = strip.current?.querySelector<HTMLElement>('[aria-current="page"]');
    if (on && strip.current)
      strip.current.scrollLeft = on.offsetLeft - (strip.current.clientWidth - on.offsetWidth) / 2;
  }, [pathname]);
  return (
    <div className="sticky top-12 z-30 min-w-0 border-b border-ink-750 bg-ink-900/95 backdrop-blur lg:hidden">
      <nav ref={strip} aria-label={label} className="no-bar relative flex overflow-x-auto px-2">
        {groups
          .flatMap((g) => g.items)
          .map((n) => (
            <NavLink
              key={n.to}
              to={n.to}
              end={n.end}
              className={({ isActive }) =>
                cx(
                  'relative flex h-11 shrink-0 items-center gap-2 px-3 text-sm outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
                  isActive
                    ? 'font-semibold text-mist-100 after:absolute after:inset-x-2 after:bottom-0 after:h-[3px] after:bg-accent'
                    : 'text-mist-400',
                )
              }
            >
              <n.icon size={15} strokeWidth={1.75} aria-hidden />
              {n.label}
              {!!n.count && <span className="tnum text-xs text-mist-500">{n.count}</span>}
            </NavLink>
          ))}
      </nav>
    </div>
  );
}

/**
 * The standard's side bar with groups and counts. It folds to 48px on pages that need the width;
 * then the names appear as tooltips. Below lg it becomes the standard's strip of sections.
 */
export function WorkspaceLayout({
  groups,
  scope,
  foot,
  folded,
  onFold,
  flush = false,
  children,
  label,
}: {
  groups: NavGroup[];
  scope?: ReactNode;
  foot?: ReactNode;
  folded: boolean;
  onFold: (v: boolean) => void;
  flush?: boolean;
  children: ReactNode;
  label: string;
}) {
  return (
    <div
      className={cx(
        'grid min-h-[calc(100dvh-48px)] grid-cols-1',
        folded ? 'lg:grid-cols-[48px_minmax(0,1fr)]' : 'lg:grid-cols-[264px_minmax(0,1fr)]',
      )}
    >
      <Side groups={groups} scope={scope} foot={foot} folded={folded} onFold={onFold} label={label} />
      <Strip groups={groups} label={label} />
      <main className={cx('min-w-0', !flush && 'px-4 pb-12 pt-5 sm:px-6 lg:px-8 lg:pt-6')}>{children}</main>
    </div>
  );
}
