// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Small building blocks: class joiner, environment badge, chips, tags, status, card,
 * button, skeleton, empty and error states, check row.
 */
import type { ReactNode, ButtonHTMLAttributes, HTMLAttributes } from 'react';
import { AlertTriangle, FlaskConical, Inbox, Loader2 } from 'lucide-react';
import { Button as BaseButton } from '@base-ui/react/button';
import { PreviewCard } from '@base-ui/react/preview-card';

export function cx(...c: (string | false | null | undefined)[]) {
  return c.filter(Boolean).join(' ');
}

/** The environment badge (amber outline pill), on every page while the data is not real. */
export function EnvBadge({
  text = 'Simulated network, no real money',
  short = 'Simulated',
  compact = false,
  title = 'Every account, balance and record here is simulated.',
}: {
  text?: string;
  short?: string;
  compact?: boolean;
  title?: string;
}) {
  return (
    <span
      className="inline-flex h-6 items-center gap-1.5 rounded-full border border-amber-400/70 px-2.5 text-xs font-medium tracking-[0.32px] text-amber-200"
      title={title}
    >
      <FlaskConical size={12} aria-hidden />
      {compact ? short : text}
    </span>
  );
}

/** A source ID beside a figure: previews its source on hover, links to the source list. */
export function SourceChip({
  id,
  title,
  publisher,
  published,
  kindLabel = 'Source',
  listHref,
  url,
  simulated = false,
  className = '',
}: {
  id: string;
  title: string;
  publisher?: string;
  published?: string;
  kindLabel?: string;
  listHref: string;
  url?: string;
  simulated?: boolean;
  className?: string;
}) {
  const chip = simulated ? (
    <a
      href={listHref}
      className={cx('inline-flex h-5 items-center whitespace-nowrap rounded-full border border-amber-400/60 px-2 text-[10.5px] font-semibold tracking-[0.32px] text-amber-200 hover:bg-amber-400/15', className)}
    />
  ) : (
    <a href={listHref} className={cx('inline-flex h-5 items-center rounded-full bg-ink-750 px-2 font-mono text-[10.5px] font-medium text-mist-200 hover:bg-ink-700 hover:text-white', className)} />
  );
  return (
    <PreviewCard.Root>
      <PreviewCard.Trigger render={chip} delay={250}>
        {simulated ? 'SIMULATED' : id}
      </PreviewCard.Trigger>
      <PreviewCard.Portal>
        <PreviewCard.Positioner sideOffset={8} className="z-[95]">
          <PreviewCard.Popup className="edge-flare w-80 bg-ink-750 p-4 text-left shadow-[0_4px_16px_rgba(0,0,0,0.5)] transition-opacity duration-100 data-ending-style:opacity-0 data-starting-style:opacity-0">
            <div className="mb-1 flex items-center gap-2 text-xs text-mist-400">
              <span className="font-mono text-mist-200">{id}</span>
              <span>·</span>
              <span>{simulated ? 'Simulated' : kindLabel}</span>
            </div>
            <div className="text-sm font-semibold leading-5 text-mist-100">{title}</div>
            {publisher && (
              <div className="mt-1 text-xs leading-4 text-mist-300">
                {publisher}
                {published ? `, ${published}` : ''}
              </div>
            )}
            <div className="mt-3 flex flex-wrap gap-x-4 gap-y-1 text-xs">
              <a href={listHref} className="text-link hover:underline">
                Open in the source list →
              </a>
              {url && (
                <a href={url} target="_blank" rel="noreferrer" className="text-link hover:underline">
                  Open the source ↗
                </a>
              )}
            </div>
          </PreviewCard.Popup>
        </PreviewCard.Positioner>
      </PreviewCard.Portal>
    </PreviewCard.Root>
  );
}

/** Series colours, in their fixed order. A series keeps its colour wherever it appears. */
export const SERIES = ['#be95ff', '#33b1ff', '#f1c21b', '#ff7eb6'] as const;

/** A pill naming one series (a route, a channel, a product): its colour, tinted. */
export function SeriesChip({ color, label, size = 'md' }: { color: string; label: ReactNode; size?: 'sm' | 'md' }) {
  return (
    <span
      className={cx('inline-flex items-center gap-1.5 whitespace-nowrap rounded-full font-medium tracking-[0.16px]', size === 'sm' ? 'h-5 px-2 text-[11px]' : 'h-6 px-2.5 text-xs')}
      style={{ color, background: color + '1f', boxShadow: `inset 0 0 0 1px ${color}40` }}
    >
      <span className="h-1.5 w-1.5 rotate-45" style={{ background: color }} />
      {label}
    </span>
  );
}

/* Tag colours: [background, text]. Every pair is above 8.5:1. */
const TAG = {
  gray: 'bg-ink-750 text-mist-200',
  blue: 'bg-[#002d9c] text-blue-200',
  green: 'bg-[#044317] text-emerald-200',
  red: 'bg-[#750e13] text-rose-200',
  purple: 'bg-[#491d8b] text-violet-200',
  cyan: 'bg-[#003a6d] text-sky-200',
  yellow: 'bg-[#483700] text-amber-200',
  orange: 'bg-[#5e2900] text-orange-200',
} as const;
export type TagColor = keyof typeof TAG;

export function Tag({ color = 'gray', children, className = '', title }: { color?: TagColor; children: ReactNode; className?: string; title?: string }) {
  return (
    <span title={title} className={cx('inline-flex h-6 items-center gap-1 whitespace-nowrap rounded-full px-2.5 text-xs font-normal tracking-[0.32px]', TAG[color], className)}>
      {children}
    </span>
  );
}

/**
 * One word per state, one colour per meaning. Waiting = cyan, someone is looking = purple,
 * in progress = yellow, checking = orange, done = green, reversed = red, ended = gray.
 */
export type StatusMap = Record<string, { label: string; color: TagColor }>;
export const STATUS: StatusMap = {
  CREATED: { label: 'Waiting', color: 'cyan' },
  REVIEWING: { label: 'Reviewing', color: 'purple' },
  IN_PROGRESS: { label: 'In progress', color: 'yellow' },
  UNKNOWN: { label: 'Checking', color: 'orange' },
  DONE: { label: 'Done', color: 'green' },
  REVERSED: { label: 'Reversed', color: 'red' },
  EXPIRED: { label: 'Expired', color: 'gray' },
  CANCELLED: { label: 'Cancelled', color: 'gray' },
};

export function StatusChip({ state, map = STATUS, raw = false }: { state?: string | null; map?: StatusMap; raw?: boolean }) {
  if (!state) return null;
  const s = map[state] ?? { label: state, color: 'gray' as TagColor };
  return (
    <Tag color={s.color} className={raw ? 'font-mono text-[11px]' : ''}>
      {raw ? state : s.label}
    </Tag>
  );
}

/** A tile: one layer up from the page, square, no border, no shadow. */
export function Card({ children, className = '', ...rest }: { children: ReactNode; className?: string } & HTMLAttributes<HTMLDivElement>) {
  return (
    <div className={cx('bg-ink-850', className)} {...rest}>
      {children}
    </div>
  );
}

export type ButtonVariant = 'primary' | 'secondary' | 'tertiary' | 'ghost' | 'outline' | 'danger' | 'soft';

/** Buttons. Label on the left, icon on the right edge (justify-between). */
export function Button({
  children,
  variant = 'primary',
  size = 'md',
  className = '',
  busy = false,
  ...rest
}: { children: ReactNode; variant?: ButtonVariant; size?: 'sm' | 'md' | 'lg'; busy?: boolean } & ButtonHTMLAttributes<HTMLButtonElement>) {
  const v = {
    primary: 'bg-accent-strong text-white hover:bg-[#0050e6] active:bg-[#002d9c]',
    secondary: 'bg-ink-500 text-white hover:bg-[#5e5e5e] active:bg-ink-600',
    tertiary: 'text-white shadow-[inset_0_0_0_1px_#ffffff] hover:bg-mist-100 hover:text-ink-900',
    outline: 'text-white shadow-[inset_0_0_0_1px_#ffffff] hover:bg-mist-100 hover:text-ink-900',
    ghost: 'text-mist-100 hover:bg-ink-800',
    soft: 'bg-ink-750 text-mist-100 hover:bg-ink-700',
    danger: 'bg-rose-600 text-white hover:bg-[#b81921]',
  }[variant];
  const h = { sm: 'h-8 px-4', md: 'h-10 px-4', lg: 'h-12 px-4' }[size];
  return (
    <BaseButton
      className={cx(
        'inline-flex cursor-pointer items-center justify-between gap-4 whitespace-nowrap text-sm font-normal tracking-[0.16px] outline-none transition-colors duration-100',
        'focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white focus-visible:shadow-[inset_0_0_0_3px_#161616]',
        'disabled:cursor-not-allowed disabled:bg-ink-750 disabled:text-ink-500 disabled:shadow-none',
        h,
        v,
        className,
      )}
      disabled={busy || rest.disabled}
      focusableWhenDisabled={busy}
      {...(rest as Record<string, unknown>)}
    >
      {busy && <Loader2 size={16} className="animate-spin" />}
      {children}
    </BaseButton>
  );
}

export function Skeleton({ className = '' }: { className?: string }) {
  return <div className={cx('skeleton', className)} />;
}

export function Empty({ title, hint, icon }: { title: string; hint?: string; icon?: ReactNode }) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 py-10 text-center">
      <div className="text-mist-500">{icon ?? <Inbox size={24} strokeWidth={1.5} />}</div>
      <div className="text-sm font-medium text-mist-300">{title}</div>
      {hint && <div className="max-w-sm text-xs text-mist-500">{hint}</div>}
    </div>
  );
}

export function ErrorState({ message, onRetry }: { message?: string; onRetry?: () => void }) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 py-8 text-center">
      <AlertTriangle size={20} className="text-rose-500" />
      <div className="text-sm text-rose-200">{message ?? 'This could not be loaded.'}</div>
      {onRetry && (
        <button onClick={onRetry} className="text-xs font-medium text-mist-300 underline underline-offset-4 hover:text-white">
          Try again
        </button>
      )}
    </div>
  );
}

/** One check in a list of checks: passed, failed or not run yet. */
export function Check({ ok, label, detail }: { ok: boolean | null | undefined; label: string; detail?: ReactNode }) {
  return (
    <div className="flex items-start gap-2.5">
      <span
        className={cx(
          'mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[10px] font-bold',
          ok == null ? 'bg-ink-750 text-mist-500' : ok ? 'bg-emerald-400 text-ink-900' : 'bg-rose-500 text-white',
        )}
      >
        {ok == null ? '·' : ok ? '✓' : '!'}
      </span>
      <div>
        <div className="text-sm text-mist-100">{label}</div>
        {detail && <div className="text-xs text-mist-500">{detail}</div>}
      </div>
    </div>
  );
}
