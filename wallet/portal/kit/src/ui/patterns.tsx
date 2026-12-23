// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Page patterns: titles, figure tiles, live stamp, landing blocks, settings rows,
 * sticky status bar, filter bar, back-office side navigation.
 */
import { useState, type ReactNode } from 'react';
import { NavLink } from 'react-router';
import { Slider } from '@base-ui/react/slider';
import { ArrowRight, RotateCcw, Search, SlidersHorizontal, type LucideIcon } from 'lucide-react';
import { Card, Skeleton, Tag, cx } from './primitives';
import { SidePanel } from './kit';

/* ---- Titles ------------------------------------------------------------------ */

/** Small uppercase label above a page title (settings, product pages). */
export function Eyebrow({ children, tone = 'accent' }: { children: ReactNode; tone?: 'accent' | 'muted' }) {
  return <div className={cx('text-[11px] font-semibold uppercase tracking-[0.12em]', tone === 'accent' ? 'text-accent' : 'text-mist-500')}>{children}</div>;
}

/** The title of a back-office page: breadcrumb, H1, one line of context, actions on the right. */
export function PageTitle({ section, title, sub, right }: { section?: string; title: string; sub?: ReactNode; right?: ReactNode }) {
  return (
    <div className="mb-5 flex flex-wrap items-end gap-3">
      <div className="min-w-0">
        {section && (
          <div className="mb-1.5 hidden text-xs text-mist-400 sm:block">
            <span>{section}</span>
            <span className="mx-2 text-ink-500">/</span>
            <span className="text-mist-300">{title}</span>
          </div>
        )}
        <h1 className="text-2xl font-normal leading-8 text-mist-100 sm:text-[28px] sm:leading-9">{title}</h1>
        {sub && <p className="mt-1 max-w-3xl text-sm text-mist-300">{sub}</p>}
      </div>
      {right && <div className="ml-auto flex items-center gap-2">{right}</div>}
    </div>
  );
}

/** A section heading on a long reading page (reference data, sources). */
export function SectionTitle({ title, sub, right }: { title: string; sub?: string; right?: ReactNode }) {
  return (
    <div className="mb-3 flex items-end gap-3">
      <div>
        <h2 className="text-[28px] font-light leading-9 text-mist-100">{title}</h2>
        {sub && <p className="mt-0.5 max-w-4xl text-[13px] leading-relaxed text-mist-400">{sub}</p>}
      </div>
      <div className="ml-auto">{right}</div>
    </div>
  );
}

/** The heading inside a card: 16px title, 12px explanation of how to read it. */
export function CardHead({ title, sub, right }: { title: string; sub?: string; right?: ReactNode }) {
  return (
    <div className="mb-4 flex items-start gap-3">
      <div className="min-w-0">
        <h2 className="text-base font-normal leading-6 text-mist-100">{title}</h2>
        {sub && <p className="mt-0.5 text-xs leading-[18px] text-mist-400">{sub}</p>}
      </div>
      {right && <div className="ml-auto">{right}</div>}
    </div>
  );
}

/* ---- Figures ----------------------------------------------------------------- */

/** "Live · updated 14:05:22", with a green dot that pings while fetching. */
export function LiveStamp({ at, fetching }: { at?: string; fetching?: boolean }) {
  return (
    <span className="flex items-center gap-2 text-xs text-mist-400">
      <span className="relative flex size-2">
        <span className={cx('absolute inline-flex size-full rounded-full bg-emerald-400 opacity-60', fetching && 'animate-ping')} />
        <span className="relative inline-flex size-2 rounded-full bg-emerald-400" />
      </span>
      Live{at ? ` · updated ${at}` : ''}
    </span>
  );
}

/**
 * A key figure. Put four in `grid grid-cols-2 gap-px bg-ink-750 xl:grid-cols-4`:
 * the 1px gap shows the background as hairlines. Clickable tiles open the rows behind the figure.
 */
export function Kpi({ label, value, note, onClick }: { label: string; value: string | null; note?: ReactNode; onClick?: () => void }) {
  const body = (
    <>
      <div className="text-sm text-mist-300">{label}</div>
      {value == null ? <Skeleton className="mt-3 h-9 w-28" /> : <div className="tnum mt-2 text-[28px] font-light leading-9 text-mist-100 sm:text-[32px] sm:leading-10">{value}</div>}
      {note && <div className="mt-2 text-xs leading-[18px] text-mist-400">{note}</div>}
    </>
  );
  return onClick ? (
    <button type="button" onClick={onClick} className="group relative min-h-[128px] cursor-pointer bg-ink-850 p-4 text-left outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
      {body}
      <ArrowRight size={14} className="absolute right-4 top-4 text-mist-500 opacity-0 transition-opacity group-hover:opacity-100" />
    </button>
  ) : (
    <div className="min-h-[128px] bg-ink-850 p-4">{body}</div>
  );
}

/** Secondary counts, in one strip under the key figures: `<MiniStrip><Mini …/>…</MiniStrip>`. */
export function MiniStrip({ children }: { children: ReactNode }) {
  return <div className="no-bar mt-px flex overflow-x-auto bg-ink-750">{children}</div>;
}

export function Mini({ label, value, onClick, hint, tone }: { label: string; value?: number; onClick?: () => void; hint?: string; tone?: 'bad' }) {
  const inner = (
    <>
      <span className={cx('tnum text-lg font-light', tone === 'bad' ? 'text-rose-300' : 'text-mist-100')}>{value == null ? '…' : value.toLocaleString('en-US')}</span>
      <span className="text-xs text-mist-400">{label}</span>
    </>
  );
  const cls = 'flex min-w-[132px] flex-1 flex-col items-start gap-0.5 bg-ink-850 px-4 py-2.5 text-left';
  return onClick ? (
    <button type="button" onClick={onClick} title={hint} className={cx(cls, 'cursor-pointer outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white [&+*]:ml-px')}>
      {inner}
    </button>
  ) : (
    <div className={cx(cls, '[&+*]:ml-px')}>{inner}</div>
  );
}

/** A smaller figure tile for admin pages. */
export function Stat({ label, value, note }: { label: string; value: ReactNode; note?: ReactNode }) {
  return (
    <div className="min-h-[112px] bg-ink-850 p-4">
      <div className="text-sm text-mist-300">{label}</div>
      <div className="tnum mt-2 text-[28px] font-light leading-9 text-mist-100">{value}</div>
      {note && <div className="mt-1.5 text-xs leading-[18px] text-mist-400">{note}</div>}
    </div>
  );
}

/* ---- Landing blocks ------------------------------------------------------------ */

/** A live figure under the hero. Three in `grid grid-cols-3 gap-px bg-ink-750`. */
export function Metric({ label, value, chip }: { label: string; value: string; chip?: ReactNode }) {
  return (
    <div className="bg-ink-900 px-3 pb-4 pt-3 sm:px-4">
      <div className="tnum text-[28px] font-light leading-[36px] text-mist-100 sm:text-[42px] sm:leading-[50px]">{value}</div>
      <div className="mt-1 flex flex-wrap items-center gap-1.5 text-xs text-mist-400">
        {label} {chip}
      </div>
    </div>
  );
}

/** One figure in the full-width band: `grid grid-cols-2 md:grid-cols-4` inside a section with border-b. */
export function Figure({ value, label, legend }: { value: string; label: string; legend?: { label: string; color: string }[] }) {
  return (
    <div className="border-l border-t border-ink-750 px-5 py-6 sm:px-8 sm:py-8 md:border-t-0 [&:nth-child(odd)]:border-l-0 md:[&:nth-child(odd)]:border-l md:first:border-l-0">
      <div className="tnum text-[32px] font-light leading-[40px] text-mist-100 sm:text-[42px] sm:leading-[50px]">{value}</div>
      <div className="mt-2 max-w-[24ch] text-sm text-mist-300">{label}</div>
      {legend && (
        <div className="mt-3 flex flex-wrap gap-x-3 gap-y-1">
          {legend.map((l) => (
            <span key={l.label} className="flex items-center gap-1.5 text-xs text-mist-400">
              <span className="h-[3px] w-3" style={{ background: l.color }} />
              {l.label}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

/** A principle or promise. Three in `grid grid-cols-1 md:grid-cols-3`. Icon: 32px, strokeWidth 1.25. */
export function Point({ icon, title, text }: { icon: ReactNode; title: string; text: string }) {
  return (
    <div className="border-t border-ink-600 pb-6 pr-4 pt-6 md:pr-10 md:[&+&]:border-l md:[&+&]:border-l-ink-750 md:[&+&]:pl-8">
      <div className="text-blue-400">{icon}</div>
      <div className="mt-6 text-xl font-normal leading-7 text-mist-100 md:mt-10">{title}</div>
      <p className="mt-2 text-sm leading-5 text-mist-300">{text}</p>
    </div>
  );
}

/* ---- Settings ------------------------------------------------------------------- */

/** A settings section: H2, one line of context, then a card whose rows are split by hairlines. */
export function SettingsSection({ id, title, sub, children }: { id: string; title: string; sub?: string; children: ReactNode }) {
  return (
    <section id={id} className="scroll-mt-[120px]">
      <h2 className="text-xl font-normal leading-7 text-mist-100">{title}</h2>
      {sub && <p className="mt-1 max-w-3xl text-sm leading-6 text-mist-400">{sub}</p>}
      <Card className="mt-4 divide-y divide-ink-750">{children}</Card>
    </section>
  );
}

/** "Changed" tag and a link back to the default, beside a setting's label. */
export function Changed({ on, onReset }: { on: boolean; onReset: () => void }) {
  if (!on) return null;
  return (
    <span className="inline-flex items-center gap-1">
      <Tag color="blue" className="h-5 px-2 text-[11px]">
        Changed
      </Tag>
      <button type="button" onClick={onReset} className="flex h-6 cursor-pointer items-center gap-1 px-1.5 text-xs text-link hover:underline">
        <RotateCcw size={11} /> Default
      </button>
    </span>
  );
}

/** One setting: label and help on the left, the control on the right (stacked on phones). */
export function SettingRow({ label, help, changed, onReset, children }: { label: ReactNode; help?: string; changed?: boolean; onReset?: () => void; children: ReactNode }) {
  return (
    <div className="grid grid-cols-1 gap-3 px-4 py-4 sm:px-5 md:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)] md:items-center">
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-2 text-sm text-mist-100">
          {label}
          {onReset && <Changed on={!!changed} onReset={onReset} />}
        </div>
        {help && <p className="mt-0.5 text-xs leading-[18px] text-mist-400">{help}</p>}
      </div>
      <div className="flex items-center gap-4">{children}</div>
    </div>
  );
}

/** A slider with a tick at the default value and the value written on the right. */
export function RangeControl({
  value,
  min,
  max,
  step,
  defaultValue,
  label,
  format,
  onChange,
  onCommit,
}: {
  value: number;
  min: number;
  max: number;
  step: number;
  defaultValue?: number;
  label: string;
  format: (v: number) => string;
  onChange: (v: number) => void;
  onCommit?: (v: number) => void;
}) {
  return (
    <>
      <Slider.Root value={value} min={min} max={max} step={step} onValueChange={(n) => onChange(n as number)} onValueCommitted={(n) => onCommit?.(n as number)} className="min-w-0 flex-1">
        <Slider.Control className="flex h-8 w-full touch-none items-center">
          <Slider.Track className="relative h-1 w-full rounded-full bg-ink-600">
            <Slider.Indicator className="rounded-full bg-accent" />
            {defaultValue != null && (
              <span className="absolute top-1/2 h-3 w-px -translate-y-1/2 bg-mist-400" style={{ left: `${((defaultValue - min) / (max - min)) * 100}%` }} title={`Default: ${format(defaultValue)}`} />
            )}
            <Slider.Thumb aria-label={label} className="size-4 rounded-full bg-white shadow-[0_0_0_4px_rgba(69,137,255,0.35)] outline-none focus-visible:shadow-[0_0_0_4px_#ffffff]" />
          </Slider.Track>
        </Slider.Control>
      </Slider.Root>
      <span className="tnum w-24 shrink-0 text-right text-sm text-mist-100">{format(value)}</span>
    </>
  );
}

/**
 * A bar that sticks under the header (top-12) and spans the page gutters:
 * what changed, whether it is saved, and the page's actions on the right.
 */
export function StickyBar({ children, right }: { children: ReactNode; right?: ReactNode }) {
  return (
    <div className="sticky top-12 z-20 -mx-4 mb-6 flex flex-wrap items-center gap-3 border-b border-ink-750 bg-ink-900/95 px-4 py-2.5 backdrop-blur sm:-mx-6 sm:px-6 lg:-mx-8 lg:px-8">
      {children}
      {right && <div className="ml-auto flex items-center gap-2">{right}</div>}
    </div>
  );
}

/* ---- Filter bar --------------------------------------------------------------------- */

/**
 * One row of filters above the figures they filter. On a phone, search and the time window stay
 * in the row and the rest open in a side sheet, with a count of how many are on.
 * `fields(stacked)` renders the filters: compact selects in the row, labelled ones in the sheet.
 */
export function FilterBar({
  search,
  timeWindow,
  fields,
  active,
  onClear,
  right,
}: {
  search?: ReactNode;
  timeWindow?: ReactNode;
  fields: (stacked: boolean) => ReactNode;
  active: number;
  onClear: () => void;
  right?: ReactNode;
}) {
  const [sheet, setSheet] = useState(false);
  return (
    <div className="mb-5">
      <div className="flex flex-wrap items-center gap-2 bg-ink-850 p-2">
        {search}
        {timeWindow}
        <div className="hidden flex-wrap items-center gap-2 lg:flex">{fields(false)}</div>
        <button type="button" onClick={() => setSheet(true)} className="flex h-8 cursor-pointer items-center gap-2 bg-ink-750 px-3 text-sm text-mist-100 hover:bg-ink-700 lg:hidden">
          <SlidersHorizontal size={14} /> Filters{active > 0 && <span className="tnum rounded-full bg-accent px-1.5 text-[11px] font-semibold text-white">{active}</span>}
        </button>
        {active > 0 && (
          <button type="button" onClick={onClear} className="h-8 cursor-pointer px-2 text-sm text-link hover:underline">
            Clear{active > 1 ? ` ${active} filters` : ' filter'}
          </button>
        )}
        {right && <div className="ml-auto flex items-center gap-2">{right}</div>}
      </div>
      <SidePanel open={sheet} onOpenChange={setSheet} title="Filters" description="They apply to everything on this page." width={360}>
        <div className="flex flex-col gap-5 p-5">
          {fields(true)}
          <div className="flex gap-2 pt-2">
            <button type="button" onClick={() => setSheet(false)} className="h-10 flex-1 cursor-pointer bg-accent-strong text-sm text-white">
              Show results
            </button>
            {active > 0 && (
              <button type="button" onClick={onClear} className="h-10 cursor-pointer px-4 text-sm text-link">
                Clear all
              </button>
            )}
          </div>
        </div>
      </SidePanel>
    </div>
  );
}

export const SearchIcon = () => <Search size={14} />;

/* ---- Back-office side navigation ---------------------------------------------------- */

export type SideItem = { to: string; label: string; icon: LucideIcon; hint?: string; end?: boolean };

/**
 * The back office: a 264px side bar on desktop (scope picker, sections, a note at the foot),
 * a sticky strip of sections on phones and tablets. Use as the layout of the back-office routes.
 */
export function BackOfficeLayout({ items, scope, note, label = 'Back office', children }: { items: SideItem[]; scope?: ReactNode; note?: ReactNode; label?: string; children: ReactNode }) {
  return (
    <div className="grid min-h-[calc(100dvh-48px)] grid-cols-1 lg:grid-cols-[264px_minmax(0,1fr)]">
      <aside className="hidden border-r border-ink-750 bg-ink-900 lg:sticky lg:top-12 lg:flex lg:h-[calc(100dvh-48px)] lg:flex-col">
        {scope && (
          <div className="border-b border-ink-750 px-4 pb-4 pt-5">
            <div className="mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300">Showing</div>
            {scope}
          </div>
        )}
        <nav className="py-2" aria-label={label}>
          {items.map((n) => (
            <NavLink
              key={n.to}
              to={n.to}
              end={n.end}
              className={({ isActive }) =>
                cx(
                  'relative flex h-12 items-center gap-3 px-4 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
                  isActive ? 'bg-ink-750 font-semibold text-mist-100 before:absolute before:inset-y-0 before:left-0 before:w-[3px] before:bg-accent' : 'text-mist-300 hover:bg-ink-800 hover:text-mist-100',
                )
              }
            >
              <n.icon size={16} strokeWidth={1.75} />
              <span className="flex-1">{n.label}</span>
              {n.hint && <span className="text-[11px] font-normal text-mist-500">{n.hint}</span>}
            </NavLink>
          ))}
        </nav>
        {note && <div className="mx-4 mb-5 mt-auto border-t border-ink-750 pt-4 text-xs leading-[18px] text-mist-400">{note}</div>}
      </aside>

      <div className="sticky top-12 z-30 border-b border-ink-750 bg-ink-900/95 backdrop-blur lg:hidden">
        {scope && <div className="px-4 pt-3">{scope}</div>}
        <nav className="no-bar flex overflow-x-auto px-2" aria-label={label}>
          {items.map((n) => (
            <NavLink
              key={n.to}
              to={n.to}
              end={n.end}
              className={({ isActive }) =>
                cx(
                  'relative flex h-11 shrink-0 items-center gap-2 px-3 text-sm outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
                  isActive ? 'font-semibold text-mist-100 after:absolute after:inset-x-2 after:bottom-0 after:h-[3px] after:bg-accent' : 'text-mist-400',
                )
              }
            >
              <n.icon size={15} strokeWidth={1.75} />
              {n.label}
            </NavLink>
          ))}
        </nav>
      </div>

      <section className="min-w-0 px-4 pb-12 pt-5 sm:px-6 lg:px-8 lg:pt-6">{children}</section>
    </div>
  );
}

/** Tabs that are pages (admin): a row of links with a 2px accent underline on the open one. */
export function PageTabs({ items, label }: { items: { to: string; label: string; end?: boolean }[]; label: string }) {
  return (
    <nav aria-label={label} className="no-bar mb-6 flex overflow-x-auto border-b border-ink-750">
      {items.map((t) => (
        <NavLink
          key={t.to}
          to={t.to}
          end={t.end}
          className={({ isActive }) =>
            cx(
              'relative flex h-10 shrink-0 items-center px-4 text-sm outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
              isActive ? 'text-mist-100 after:absolute after:inset-x-0 after:bottom-[-1px] after:h-[2px] after:bg-accent' : 'text-mist-400',
            )
          }
        >
          {t.label}
        </NavLink>
      ))}
    </nav>
  );
}

/** A footnote under figures: where they come from. */
export function Footnote({ icon, children }: { icon?: ReactNode; children: ReactNode }) {
  return (
    <p className="mt-4 flex items-start gap-2 text-xs leading-5 text-mist-400">
      {icon && <span className="mt-0.5 shrink-0">{icon}</span>}
      <span>{children}</span>
    </p>
  );
}
