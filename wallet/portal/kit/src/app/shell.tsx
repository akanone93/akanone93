// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The app shell: a 48px sticky header in three columns (brand and navigation | the two main
 * actions | status, utilities, account), the tab that replays the page tour, and the phone menu.
 */
import { useState, type ReactNode } from 'react';
import { NavLink, Outlet, useLocation, useNavigate } from 'react-router';
import { Popover } from '@base-ui/react/popover';
import { Compass, LogOut, Menu, type LucideIcon } from 'lucide-react';
import { cx } from '../ui/primitives';
import { SidePanel, Toaster, TooltipProvider } from '../ui/kit';

export type NavItem = { to: string; label: string; hint?: string };
export type Cta = { to: string; label: string; icon: LucideIcon };
export type AccountItem = { label: string; icon: LucideIcon; onSelect: () => void };

const isActive = (path: string, to: string) => path === to || path.startsWith(to + '/');

function TopLink({ to, label }: NavItem) {
  const loc = useLocation();
  const active = isActive(loc.pathname, to);
  return (
    <NavLink
      to={to}
      aria-current={active ? 'page' : undefined}
      className={cx(
        'relative flex items-center px-3 text-sm outline-none transition-colors hover:bg-ink-800 hover:text-mist-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white xl:px-4',
        active ? 'bg-ink-850 text-mist-100 after:absolute after:inset-x-0 after:bottom-[-1px] after:h-[3px] after:bg-accent' : 'text-mist-300',
      )}
    >
      {label}
    </NavLink>
  );
}

/** The two things a visitor came for, in the middle of the bar: an outline action and the glowing one. */
function CenterActions({ secondary, primary, compact = false }: { secondary?: Cta; primary: Cta; compact?: boolean }) {
  const loc = useLocation();
  const onSecondary = secondary && isActive(loc.pathname, secondary.to.split('?')[0]);
  const onPrimary = isActive(loc.pathname, primary.to.split('?')[0]);
  return (
    <div className="flex items-center gap-2">
      {secondary && !compact && (
        <NavLink
          to={secondary.to}
          aria-current={onSecondary ? 'page' : undefined}
          className={cx(
            'flex h-8 items-center gap-2 px-3 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white',
            onSecondary ? 'bg-mist-100 text-ink-900' : 'text-mist-100 shadow-[inset_0_0_0_1px_#8d8d8d] hover:bg-ink-750 hover:shadow-[inset_0_0_0_1px_#f4f4f4]',
          )}
        >
          <secondary.icon size={15} /> {secondary.label}
        </NavLink>
      )}
      <NavLink
        to={primary.to}
        data-nav="primary"
        aria-current={onPrimary ? 'page' : undefined}
        className="cta-glow relative flex h-8 items-center gap-2 bg-accent-strong px-4 text-sm font-medium text-white outline-none transition-colors hover:bg-[#0050e6] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white"
      >
        <primary.icon size={15} /> {primary.label}
        <span aria-hidden className="flare flare-live" style={{ left: '100%', top: 0, ['--flare-size' as string]: 0.35 }} />
      </NavLink>
    </div>
  );
}

/** Sign-out is a real form post, so the server can clear its cookie. */
export function SignOutForm({ action = '/logout', children, className }: { action?: string; children: ReactNode; className: string }) {
  return (
    <form method="post" action={action} className="contents">
      <button type="submit" className={className}>
        {children}
      </button>
    </form>
  );
}

/** Who is signed in, with their pages and sign-out. Opens under the header's right edge. */
export function AccountMenu({ name, icon: Icon, items = [] }: { name: string; icon: LucideIcon; items?: AccountItem[] }) {
  const [open, setOpen] = useState(false);
  const row = 'flex h-10 w-full cursor-pointer items-center gap-2.5 px-4 text-left text-sm text-mist-200 outline-none hover:bg-ink-750 focus-visible:bg-ink-750';
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        aria-label={`Signed in as ${name}`}
        className="flex h-12 max-w-[190px] cursor-pointer items-center gap-2 px-3 text-sm text-mist-300 outline-none hover:bg-ink-800 hover:text-mist-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white data-[popup-open]:bg-ink-800"
      >
        <Icon size={16} className="shrink-0" />
        <span className="hidden truncate 2xl:inline">{name}</span>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner side="bottom" align="end" sideOffset={0} className="z-50">
          <Popover.Popup className="w-64 origin-[var(--transform-origin)] bg-ink-850 py-1 shadow-[0_8px_24px_rgba(0,0,0,0.5)] outline outline-1 outline-ink-700 transition-[opacity,transform] duration-100 data-ending-style:opacity-0 data-starting-style:-translate-y-1 data-starting-style:opacity-0">
            <div className="border-b border-ink-700 px-4 pb-2.5 pt-2">
              <div className="text-xs text-mist-400">Signed in as</div>
              <div className="truncate text-sm text-mist-100">{name}</div>
            </div>
            {items.length > 0 && (
              <div className="border-b border-ink-700 py-1">
                {items.map((it) => (
                  <button
                    key={it.label}
                    className={row}
                    onClick={() => {
                      setOpen(false);
                      it.onSelect();
                    }}
                  >
                    <it.icon size={15} /> {it.label}
                  </button>
                ))}
              </div>
            )}
            <div className="py-1">
              <SignOutForm className={row}>
                <LogOut size={15} /> Sign out
              </SignOutForm>
            </div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** The tab that hangs under the header, top right, and replays the page tour. */
export function PageTourTab({ onStart, label = 'Page tour' }: { onStart: () => void; label?: string }) {
  return (
    <button
      onClick={onStart}
      className="absolute right-3 top-full z-30 hidden h-7 cursor-pointer items-center gap-1.5 border border-t-0 border-ink-700 bg-ink-850 px-3 text-xs text-mist-300 shadow-[0_4px_12px_rgba(0,0,0,0.35)] outline-none transition-colors hover:bg-ink-750 hover:text-white focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white sm:right-4 sm:flex"
    >
      <Compass size={13} /> {label}
    </button>
  );
}

/** Below lg: a side sheet with every destination, each with one line saying what is there. */
function MobileMenu({
  open,
  onOpenChange,
  title,
  description,
  primary,
  front,
  back,
  footer,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: string;
  description?: string;
  primary: NavItem[];
  front: NavItem[];
  back?: { label: string; items: NavItem[] };
  footer?: ReactNode;
}) {
  const nav = useNavigate();
  const item = (n: NavItem) => (
    <button
      key={n.to}
      onClick={() => {
        onOpenChange(false);
        nav(n.to);
      }}
      className="flex w-full cursor-pointer flex-col items-start px-6 py-3 text-left hover:bg-ink-800"
    >
      <span className="text-base text-mist-100">{n.label}</span>
      {n.hint && <span className="text-xs text-mist-400">{n.hint}</span>}
    </button>
  );
  return (
    <SidePanel open={open} onOpenChange={onOpenChange} title={title} description={description} width={320}>
      <div className="py-2">
        {primary.map(item)}
        {front.map(item)}
        {back && (
          <>
            <div className="mx-6 my-2 border-t border-ink-700 pt-3 text-[11px] font-semibold uppercase tracking-[0.6px] text-mist-500">{back.label}</div>
            {back.items.map(item)}
          </>
        )}
        {footer && <div className="mt-2 border-t border-ink-700 px-6 pt-3">{footer}</div>}
      </div>
    </SidePanel>
  );
}

export type ShellProps = {
  /** Mark and name; links home. */
  brand: ReactNode;
  name: string;
  line?: string;
  front: NavItem[];
  back?: { label: string; items: NavItem[] };
  secondary?: Cta;
  primary: Cta;
  /** Right side, from the left: status badge, utilities (icon buttons with tooltips), account menu. */
  badge?: ReactNode;
  badgeCompact?: ReactNode;
  utilities?: ReactNode;
  account?: ReactNode;
  onPageTour?: () => void;
  menuFooter?: ReactNode;
  /** Dialogs and overlays that belong to the whole site (welcome card, page tour). */
  overlays?: ReactNode;
};

export function Shell({ brand, name, line, front, back, secondary, primary, badge, badgeCompact, utilities, account, onPageTour, menuFooter, overlays }: ShellProps) {
  const [menu, setMenu] = useState(false);
  return (
    <TooltipProvider delay={400}>
      <Toaster>
        <div className="min-h-dvh">
          <header className="sticky top-0 z-40 h-12 border-b border-ink-750 bg-ink-900/95 backdrop-blur-md">
            <div className="relative grid h-full grid-cols-[minmax(max-content,1fr)_auto_minmax(max-content,1fr)] items-stretch">
              {/* Left: brand, the public pages, then the back office behind a rule */}
              <div className="flex min-w-0 items-stretch">
                <NavLink to="/" aria-label={`${name} home`} className="flex shrink-0 items-center pl-3 pr-4 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white sm:pl-4 xl:pr-6">
                  {brand}
                </NavLink>
                <nav aria-label="Main" className="hidden items-stretch border-l border-ink-750 lg:flex">
                  {front.map((n) => (
                    <TopLink key={n.to} {...n} />
                  ))}
                  {back && (
                    <>
                      <span className="mx-2 my-3 w-px bg-ink-600" aria-hidden />
                      <div className="flex items-stretch" role="group" aria-label={back.label}>
                        <span className="hidden items-center pr-1 text-[10px] font-semibold uppercase tracking-[0.6px] text-mist-500 2xl:flex">{back.label}</span>
                        {back.items.map((n) => (
                          <TopLink key={n.to} {...n} />
                        ))}
                      </div>
                    </>
                  )}
                </nav>
              </div>
              {/* Centre: the two main actions */}
              <div className="flex items-center justify-center px-2">
                <span className="hidden sm:block">
                  <CenterActions secondary={secondary} primary={primary} />
                </span>
                <span className="sm:hidden">
                  <CenterActions primary={primary} compact />
                </span>
              </div>
              {/* Right: what this is, utilities, who is signed in */}
              <div className="flex items-center justify-end gap-1 pr-1">
                {badge && <span className="hidden md:inline-flex">{badge}</span>}
                {badgeCompact && <span className="md:hidden">{badgeCompact}</span>}
                {utilities && <span className="hidden lg:flex">{utilities}</span>}
                {account && <span className="hidden lg:flex">{account}</span>}
                <button onClick={() => setMenu(true)} aria-label="Menu" className="flex size-12 cursor-pointer items-center justify-center text-mist-100 hover:bg-ink-800 lg:hidden">
                  <Menu size={20} />
                </button>
              </div>
            </div>
            {onPageTour && <PageTourTab onStart={onPageTour} />}
          </header>
          <main>
            <Outlet />
          </main>
          <MobileMenu
            open={menu}
            onOpenChange={setMenu}
            title={name}
            description={line}
            primary={[primary, ...(secondary ? [secondary] : [])].map((c) => ({ to: c.to, label: c.label }))}
            front={front}
            back={back}
            footer={menuFooter}
          />
          {overlays}
        </div>
      </Toaster>
    </TooltipProvider>
  );
}
