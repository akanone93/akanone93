// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The component kit: Base UI (headless, accessible) parts styled after the
 * IBM Carbon Design System, Gray 100 theme. Pages use these, not native controls.
 */
import { type ReactNode, type ReactElement, useId } from 'react';
import { Accordion as BAccordion } from '@base-ui/react/accordion';
import { Collapsible } from '@base-ui/react/collapsible';
import { AlertDialog } from '@base-ui/react/alert-dialog';
import { Drawer } from '@base-ui/react/drawer';
import { Field } from '@base-ui/react/field';
import { Input } from '@base-ui/react/input';
import { Meter as BMeter } from '@base-ui/react/meter';
import { Radio } from '@base-ui/react/radio';
import { RadioGroup } from '@base-ui/react/radio-group';
import { ScrollArea } from '@base-ui/react/scroll-area';
import { Select as BSelect } from '@base-ui/react/select';
import { Separator } from '@base-ui/react/separator';
import { Switch } from '@base-ui/react/switch';
import { Tabs as BTabs } from '@base-ui/react/tabs';
import { Toast } from '@base-ui/react/toast';
import { Tooltip } from '@base-ui/react/tooltip';
import { Check, ChevronDown, X, CheckCircle2, AlertTriangle, Info, XCircle } from 'lucide-react';

function cx(...c: (string | false | null | undefined)[]) {
  return c.filter(Boolean).join(' ');
}

/* ---- Field label (Carbon label-01) ----------------------------------------- */

export function FieldLabel({ children, id, className }: { children: ReactNode; id?: string; className?: string }) {
  return (
    <div id={id} className={cx('mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300', className)}>
      {children}
    </div>
  );
}

/* ---- Content switcher: single choice, radio semantics ---------------------- */

export type SegOption = { value: string; label: ReactNode; ariaLabel?: string; title?: string; dim?: boolean; disabled?: boolean; attrs?: Record<string, string> };

export function Segmented({
  label,
  value,
  onChange,
  options,
  size = 'md',
  testId,
  className,
  hideLabel,
}: {
  label: string;
  value: string | null;
  onChange: (v: string) => void;
  options: SegOption[];
  size?: 'sm' | 'md';
  testId?: string;
  className?: string;
  hideLabel?: boolean;
}) {
  const id = useId();
  return (
    <div data-testid={testId} className={cx('min-w-0 max-w-full', className)}>
      {!hideLabel && <FieldLabel id={id}>{label}</FieldLabel>}
      <RadioGroup
        aria-labelledby={hideLabel ? undefined : id}
        aria-label={hideLabel ? label : undefined}
        value={value ?? ''}
        onValueChange={(v) => onChange(String(v))}
        className="no-bar inline-flex max-w-full overflow-x-auto border border-ink-500"
      >
        {options.map((o, i) => (
          <Radio.Root
            key={o.value}
            value={o.value}
            disabled={o.disabled}
            aria-label={o.ariaLabel}
            title={o.title}
            {...(o.attrs ?? {})}
            className={cx(
              'relative flex cursor-pointer select-none items-center gap-1.5 whitespace-nowrap text-sm text-mist-300 outline-none transition-colors duration-100',
              size === 'sm' ? 'h-8 shrink-0 px-3' : 'h-10 shrink-0 px-3 sm:px-4',
              i > 0 && 'before:absolute before:left-0 before:top-2 before:bottom-2 before:w-px before:bg-ink-500 data-checked:before:hidden',
              'hover:bg-ink-800 hover:text-mist-100',
              'data-checked:bg-mist-100 data-checked:text-ink-900 data-checked:font-medium',
              'focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white data-checked:focus-visible:outline-accent-strong',
              'data-disabled:cursor-not-allowed data-disabled:text-ink-500',
              o.dim && 'opacity-50',
            )}
          >
            {o.label}
          </Radio.Root>
        ))}
      </RadioGroup>
    </div>
  );
}

/* ---- Dropdown --------------------------------------------------------------- */

export function Select<T extends string>({
  label,
  value,
  onChange,
  items,
  placeholder,
  className,
  testId,
  compact,
  ariaLabel,
}: {
  label?: string;
  ariaLabel?: string;
  value: T | null;
  onChange: (v: T) => void;
  items: { value: T; label: ReactNode }[];
  placeholder?: string;
  className?: string;
  testId?: string;
  compact?: boolean;
}) {
  return (
    <BSelect.Root items={items} value={value} onValueChange={(v) => v != null && onChange(v as T)}>
      <div className={cx('flex flex-col', className)} data-testid={testId}>
        {label && <BSelect.Label className="mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300">{label}</BSelect.Label>}
        <BSelect.Trigger aria-label={ariaLabel} className={cx(compact ? 'h-8 min-w-0 pl-3' : 'h-10 min-w-48 pl-4', 'flex cursor-pointer items-center justify-between gap-3 border-b border-ink-500 bg-ink-850 pr-3 text-left text-sm text-mist-100 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white data-popup-open:bg-ink-800')}>
          <BSelect.Value className="truncate data-placeholder:text-mist-500" placeholder={placeholder} />
          <BSelect.Icon className="text-mist-100 transition-transform data-popup-open:rotate-180">
            <ChevronDown size={16} />
          </BSelect.Icon>
        </BSelect.Trigger>
      </div>
      <BSelect.Portal>
        <BSelect.Positioner className="z-[90] outline-none" sideOffset={0} alignItemWithTrigger={false}>
          <BSelect.Popup className="min-w-[var(--anchor-width)] origin-[var(--transform-origin)] bg-ink-850 shadow-[0_2px_6px_rgba(0,0,0,0.3)] outline-none transition-[opacity,transform] duration-100 data-ending-style:opacity-0 data-starting-style:-translate-y-1 data-starting-style:opacity-0">
            <BSelect.List className="max-h-[var(--available-height)] overflow-y-auto">
              {items.map((it) => (
                <BSelect.Item
                  key={it.value}
                  value={it.value}
                  className="group relative grid h-10 cursor-pointer grid-cols-[1fr_16px] items-center gap-3 px-4 text-sm text-mist-300 outline-none select-none data-highlighted:bg-ink-800 data-highlighted:text-mist-100 data-selected:bg-ink-750 data-selected:text-mist-100 [&+&]:before:absolute [&+&]:before:inset-x-4 [&+&]:before:top-0 [&+&]:before:h-px [&+&]:before:bg-ink-750 data-highlighted:before:hidden"
                >
                  <BSelect.ItemText className="truncate">{it.label}</BSelect.ItemText>
                  <BSelect.ItemIndicator>
                    <Check size={16} />
                  </BSelect.ItemIndicator>
                </BSelect.Item>
              ))}
            </BSelect.List>
          </BSelect.Popup>
        </BSelect.Positioner>
      </BSelect.Portal>
    </BSelect.Root>
  );
}

/* ---- Tabs (Carbon line tabs) ------------------------------------------------- */

export function Tabs({
  value,
  onChange,
  tabs,
  className,
  children,
  label,
}: {
  value: string;
  onChange?: (v: string) => void;
  tabs: { value: string; label: ReactNode; testId?: string }[];
  className?: string;
  children?: ReactNode;
  label: string;
}) {
  return (
    <BTabs.Root value={value} onValueChange={(v) => onChange?.(String(v))} className={className}>
      <BTabs.List aria-label={label} className="no-bar relative flex overflow-x-auto border-b border-ink-750">
        {tabs.map((t) => (
          <BTabs.Tab
            key={t.value}
            value={t.value}
            data-testid={t.testId}
            className="relative h-12 shrink-0 cursor-pointer whitespace-nowrap px-4 text-sm text-mist-300 outline-none transition-colors hover:text-mist-100 data-active:font-semibold data-active:text-mist-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
          >
            {t.label}
          </BTabs.Tab>
        ))}
        <BTabs.Indicator className="absolute bottom-[-1px] left-0 h-[2px] w-[var(--active-tab-width)] translate-x-[var(--active-tab-left)] bg-accent transition-[translate,width] duration-200 ease-[var(--ease-productive)]" />
      </BTabs.List>
      {children}
    </BTabs.Root>
  );
}
export const TabPanel = BTabs.Panel;

/* ---- Toggle (Carbon toggle: green when on) ----------------------------------- */

export function Toggle({
  checked,
  onChange,
  label,
  description,
  testId,
  disabled,
  stateText = true,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: ReactNode;
  description?: ReactNode;
  testId?: string;
  disabled?: boolean;
  stateText?: boolean;
}) {
  return (
    <label className={cx('flex cursor-pointer items-start justify-between gap-4', disabled && 'cursor-not-allowed opacity-50')}>
      <span className="min-w-0">
        <span className="block text-sm text-mist-100">{label}</span>
        {description && <span className="mt-0.5 block text-xs leading-4 text-mist-400">{description}</span>}
      </span>
      <span className="flex shrink-0 items-center gap-2">
        <Switch.Root
          checked={checked}
          onCheckedChange={(v) => onChange(v)}
          disabled={disabled}
          data-testid={testId}
          className="relative h-6 w-12 shrink-0 cursor-pointer rounded-full bg-ink-500 outline-none transition-colors duration-100 data-checked:bg-emerald-500 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-white"
        >
          <Switch.Thumb className="absolute left-[3px] top-[3px] h-[18px] w-[18px] rounded-full bg-mist-100 transition-transform duration-100 ease-[var(--ease-productive)] data-checked:translate-x-6" />
        </Switch.Root>
        {stateText && <span className="w-6 text-sm text-mist-300">{checked ? 'On' : 'Off'}</span>}
      </span>
    </label>
  );
}

/* ---- Side panel (Drawer from the right) -------------------------------------- */

export function SidePanel({
  open,
  onOpenChange,
  title,
  description,
  children,
  testId,
  width = 420,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: ReactNode;
  description?: ReactNode;
  children: ReactNode;
  testId?: string;
  width?: number;
}) {
  return (
    <Drawer.Root open={open} onOpenChange={onOpenChange} swipeDirection="right">
      <Drawer.Portal>
        <Drawer.Backdrop className="fixed inset-0 z-[80] bg-ink-950/60 transition-opacity duration-200 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <Drawer.Viewport className="fixed inset-0 z-[81] flex items-stretch justify-end">
          <Drawer.Popup
            data-testid={testId}
            style={{ width }}
            className="edge-flare flex h-full max-w-full flex-col border-l border-ink-750 bg-ink-850 text-mist-100 outline-none shadow-[-8px_0_24px_rgba(0,0,0,0.45)] [transform:translateX(var(--drawer-swipe-movement-x))] transition-transform duration-[240ms] ease-[var(--ease-expressive)] data-ending-style:[transform:translateX(100%)] data-starting-style:[transform:translateX(100%)]"
          >
            <div className="flex items-start justify-between gap-4 border-b border-ink-750 px-6 py-5">
              <div>
                <Drawer.Title className="text-xl font-normal leading-7 text-mist-100">{title}</Drawer.Title>
                {description && <Drawer.Description className="mt-1 text-sm text-mist-400">{description}</Drawer.Description>}
              </div>
              <Drawer.Close aria-label="Close" className="-mr-3 -mt-2 flex h-10 w-10 cursor-pointer items-center justify-center text-mist-100 hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
                <X size={18} />
              </Drawer.Close>
            </div>
            <Drawer.Content className="scroll-thin flex-1 overflow-y-auto">{children}</Drawer.Content>
          </Drawer.Popup>
        </Drawer.Viewport>
      </Drawer.Portal>
    </Drawer.Root>
  );
}

/* ---- Modal (Carbon modal with full-bleed footer buttons) --------------------- */

export function ConfirmModal({
  open,
  onOpenChange,
  label,
  title,
  children,
  confirm,
  onConfirm,
  busy,
  danger,
  confirmTestId,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  label?: string;
  title: ReactNode;
  children: ReactNode;
  confirm: string;
  onConfirm: () => void;
  busy?: boolean;
  danger?: boolean;
  confirmTestId?: string;
}) {
  return (
    <AlertDialog.Root open={open} onOpenChange={onOpenChange}>
      <AlertDialog.Portal>
        <AlertDialog.Backdrop className="fixed inset-0 z-[80] bg-ink-950/70 transition-opacity duration-200 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <AlertDialog.Viewport className="fixed inset-0 z-[81] flex items-center justify-center p-6">
          <AlertDialog.Popup className="edge-flare w-full max-w-[560px] bg-ink-850 text-mist-100 outline-none shadow-[0_8px_32px_rgba(0,0,0,0.5)] transition-[opacity,transform] duration-200 ease-[var(--ease-expressive)] data-ending-style:translate-y-2 data-ending-style:opacity-0 data-starting-style:translate-y-2 data-starting-style:opacity-0">
            <div className="px-6 pb-8 pt-5">
              {label && <div className="mb-1 text-xs text-mist-400">{label}</div>}
              <AlertDialog.Title className="text-xl font-normal leading-7">{title}</AlertDialog.Title>
              <AlertDialog.Description render={<div />} className="mt-4 text-sm leading-5 text-mist-300">
                {children}
              </AlertDialog.Description>
            </div>
            <div className="grid h-16 grid-cols-2">
              <AlertDialog.Close className="cursor-pointer bg-ink-500 px-4 pb-6 pt-3 text-left text-sm text-white hover:bg-ink-600 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
                Cancel
              </AlertDialog.Close>
              <button
                onClick={onConfirm}
                disabled={busy}
                data-testid={confirmTestId}
                className={cx(
                  'cursor-pointer px-4 pb-6 pt-3 text-left text-sm text-white disabled:cursor-wait disabled:opacity-70 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
                  danger ? 'bg-rose-600 hover:bg-[#b81921]' : 'bg-accent-strong hover:bg-[#0050e6]',
                )}
              >
                {busy ? 'Working…' : confirm}
              </button>
            </div>
          </AlertDialog.Popup>
        </AlertDialog.Viewport>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

/* ---- Tooltip (Carbon: inverse surface) ---------------------------------------- */

export const TooltipProvider = Tooltip.Provider;

export function Tip({ content, children, side = 'bottom' }: { content: ReactNode; children: ReactElement; side?: 'top' | 'bottom' | 'left' | 'right' }) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger render={children} />
      <Tooltip.Portal>
        <Tooltip.Positioner side={side} sideOffset={8} className="z-[95]">
          <Tooltip.Popup className="max-w-72 bg-mist-100 px-4 py-2 text-xs leading-4 tracking-[0.32px] text-ink-900 shadow-[0_2px_6px_rgba(0,0,0,0.3)] transition-opacity duration-100 data-ending-style:opacity-0 data-starting-style:opacity-0">
            {content}
            <Tooltip.Arrow className="data-[side=bottom]:-top-1.5 data-[side=top]:-bottom-1.5 data-[side=left]:-right-1.5 data-[side=right]:-left-1.5">
              <span className="block h-2 w-2 rotate-45 bg-mist-100" />
            </Tooltip.Arrow>
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

/* ---- Notifications: inline and toast ------------------------------------------ */

type Kind = 'success' | 'error' | 'warning' | 'info';
const KIND: Record<Kind, { bar: string; icon: ReactNode }> = {
  success: { bar: 'border-l-emerald-400', icon: <CheckCircle2 size={20} className="text-emerald-400" /> },
  error: { bar: 'border-l-rose-500', icon: <XCircle size={20} className="text-rose-500" /> },
  warning: { bar: 'border-l-amber-400', icon: <AlertTriangle size={20} className="text-amber-400" /> },
  info: { bar: 'border-l-blue-400', icon: <Info size={20} className="text-blue-400" /> },
};

export function Notice({ kind = 'info', title, children, className, action }: { kind?: Kind; title?: ReactNode; children?: ReactNode; className?: string; action?: ReactNode }) {
  return (
    <div role={kind === 'error' ? 'alert' : 'status'} className={cx('flex items-start gap-3 border-l-[3px] bg-ink-750 py-3 pl-3.5 pr-4 text-sm', KIND[kind].bar, className)}>
      <span className="mt-px shrink-0">{KIND[kind].icon}</span>
      <div className="min-w-0 flex-1 leading-5">
        {title && <span className="font-semibold text-mist-100">{title} </span>}
        <span className="text-mist-300">{children}</span>
      </div>
      {action}
    </div>
  );
}

export const toasts = Toast.createToastManager();

export function notify(kind: Kind, title: string, description?: string) {
  toasts.add({ title, description, type: kind, timeout: 5000 });
}

function ToastList() {
  const { toasts: list } = Toast.useToastManager();
  return list.map((t) => {
    const k = (t.type as Kind) ?? 'info';
    return (
      <Toast.Root
        key={t.id}
        toast={t}
        className={cx(
          'pointer-events-auto flex w-[360px] items-start gap-3 border-l-[3px] bg-ink-750 py-3.5 pl-3.5 pr-2 shadow-[0_2px_6px_rgba(0,0,0,0.4)] transition-[opacity,transform] duration-200 ease-[var(--ease-expressive)] data-ending-style:translate-x-4 data-ending-style:opacity-0 data-starting-style:translate-x-4 data-starting-style:opacity-0',
          KIND[k].bar,
        )}
      >
        <span className="mt-px shrink-0">{KIND[k].icon}</span>
        <Toast.Content className="min-w-0 flex-1">
          <Toast.Title className="text-sm font-semibold text-mist-100" />
          <Toast.Description className="mt-0.5 text-sm leading-5 text-mist-300" />
        </Toast.Content>
        <Toast.Close aria-label="Dismiss" className="flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center text-mist-100 hover:bg-ink-700">
          <X size={16} />
        </Toast.Close>
      </Toast.Root>
    );
  });
}

export function Toaster({ children }: { children: ReactNode }) {
  return (
    <Toast.Provider toastManager={toasts} limit={4}>
      {children}
      <Toast.Portal>
        <Toast.Viewport className="pointer-events-none fixed bottom-6 right-6 z-[100] flex flex-col items-end gap-2 outline-none">
          <ToastList />
        </Toast.Viewport>
      </Toast.Portal>
    </Toast.Provider>
  );
}

/* ---- Accordion ------------------------------------------------------------------ */

export function Accordion({
  items,
  defaultOpen,
  className,
}: {
  items: { value: string; title: ReactNode; meta?: ReactNode; body: ReactNode }[];
  defaultOpen?: string[];
  className?: string;
}) {
  return (
    <BAccordion.Root defaultValue={defaultOpen} multiple className={cx('border-b border-ink-750', className)}>
      {items.map((it) => (
        <BAccordion.Item key={it.value} value={it.value} className="border-t border-ink-750">
          <BAccordion.Header>
            <BAccordion.Trigger className="group flex min-h-12 w-full cursor-pointer items-center gap-4 px-4 py-2.5 text-left text-sm text-mist-100 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
              <span className="min-w-0 flex-1">{it.title}</span>
              {it.meta && <span className="shrink-0 text-xs text-mist-400">{it.meta}</span>}
              <ChevronDown size={16} className="shrink-0 transition-transform duration-200 group-data-[panel-open]:rotate-180" />
            </BAccordion.Trigger>
          </BAccordion.Header>
          <BAccordion.Panel className="h-[var(--accordion-panel-height)] overflow-hidden transition-[height] duration-200 ease-[var(--ease-productive)] data-ending-style:h-0 data-starting-style:h-0">
            <div className="px-4 pb-5 pt-1">{it.body}</div>
          </BAccordion.Panel>
        </BAccordion.Item>
      ))}
    </BAccordion.Root>
  );
}

/* ---- Meter ---------------------------------------------------------------------- */

export function Meter({ value, max = 100, label, valueText, color = '#4589ff', className }: { value: number; max?: number; label?: ReactNode; valueText?: ReactNode; color?: string; className?: string }) {
  return (
    <BMeter.Root value={Math.min(value, max)} max={max} className={cx('w-full', className)}>
      {(label || valueText) && (
        <div className="mb-2 flex items-baseline justify-between gap-3 text-sm">
          {label && <BMeter.Label className="text-mist-300">{label}</BMeter.Label>}
          {valueText && <span className="tnum text-mist-100">{valueText}</span>}
        </div>
      )}
      <BMeter.Track className="h-2 w-full overflow-hidden bg-ink-750">
        <BMeter.Indicator className="h-full transition-[width] duration-500 ease-[var(--ease-productive)]" style={{ background: color }} />
      </BMeter.Track>
    </BMeter.Root>
  );
}

/* ---- Text input ------------------------------------------------------------------ */

export function TextField({
  label,
  value,
  onChange,
  placeholder,
  helper,
  error,
  inputMode,
  type = 'text',
  testId,
  className,
  icon,
  ariaLabel,
}: {
  label?: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  helper?: ReactNode;
  error?: string | null;
  inputMode?: 'text' | 'numeric' | 'decimal' | 'search';
  type?: string;
  testId?: string;
  className?: string;
  icon?: ReactNode;
  ariaLabel?: string;
}) {
  return (
    <Field.Root invalid={!!error} className={cx('flex flex-col', className)}>
      {label && <Field.Label className="mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300">{label}</Field.Label>}
      <div className="relative">
        {icon && <span className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-mist-400">{icon}</span>}
        <Input
          type={type}
          value={value}
          aria-label={ariaLabel}
          onValueChange={(v) => onChange(String(v))}
          placeholder={placeholder}
          inputMode={inputMode}
          data-testid={testId}
          className={cx(
            'h-10 w-full border-b border-ink-500 bg-ink-850 pr-4 text-sm text-mist-100 outline-none placeholder:text-mist-500 hover:bg-ink-800 focus:outline-2 focus:-outline-offset-2 focus:outline-white data-invalid:outline-2 data-invalid:-outline-offset-2 data-invalid:outline-rose-500 [color-scheme:dark]',
            icon ? 'pl-10' : 'pl-4',
          )}
        />
      </div>
      {error ? <Field.Error match className="mt-1 text-xs text-rose-400">{error}</Field.Error> : helper ? <Field.Description className="mt-1 text-xs text-mist-400">{helper}</Field.Description> : null}
    </Field.Root>
  );
}

/* ---- Scroll area, separator ---------------------------------------------------- */

export function Scroll({ children, className, maxHeight }: { children: ReactNode; className?: string; maxHeight?: number | string }) {
  return (
    <ScrollArea.Root className={cx('relative overflow-hidden', className)}>
      <ScrollArea.Viewport className="h-full overscroll-contain outline-none" style={{ maxHeight }}>
        {children}
      </ScrollArea.Viewport>
      <ScrollArea.Scrollbar orientation="vertical" className="flex w-1.5 justify-center opacity-0 transition-opacity data-hovering:opacity-100 data-scrolling:opacity-100">
        <ScrollArea.Thumb className="w-full bg-ink-500" />
      </ScrollArea.Scrollbar>
    </ScrollArea.Root>
  );
}

export function Rule({ className, vertical }: { className?: string; vertical?: boolean }) {
  return <Separator orientation={vertical ? 'vertical' : 'horizontal'} className={cx(vertical ? 'w-px self-stretch bg-ink-750' : 'h-px w-full bg-ink-750', className)} />;
}

/* ---- Data table classes (Carbon data table) ------------------------------------- */

export const T = {
  wrap: 'w-full overflow-x-auto bg-ink-850',
  table: 'w-full border-collapse text-left text-sm',
  thead: 'bg-ink-750',
  th: 'h-12 px-4 text-left text-sm font-semibold text-mist-100 whitespace-nowrap',
  tr: 'border-b border-ink-750 transition-colors hover:bg-ink-800',
  td: 'h-12 px-4 text-mist-300',
  tdStrong: 'h-12 px-4 text-mist-100',
};

export function TableHeader({ title, description, children }: { title: ReactNode; description?: ReactNode; children?: ReactNode }) {
  return (
    <div className="bg-ink-850 px-4 pb-6 pt-4">
      <div className="flex items-start justify-between gap-6">
        <div>
          <h2 className="text-xl font-normal leading-7 text-mist-100">{title}</h2>
          {description && <p className="mt-0.5 text-sm text-mist-400">{description}</p>}
        </div>
        {children && <div className="flex items-center gap-2">{children}</div>}
      </div>
    </div>
  );
}

/* ---- Fold: one collapsible section ------------------------------------------------- */

export function Fold({
  title,
  meta,
  children,
  defaultOpen = false,
  open,
  onOpenChange,
  className,
  icon,
  testId,
  tone = 'plain',
}: {
  title: ReactNode;
  meta?: ReactNode;
  children: ReactNode;
  defaultOpen?: boolean;
  open?: boolean;
  onOpenChange?: (o: boolean) => void;
  className?: string;
  icon?: ReactNode;
  testId?: string;
  tone?: 'plain' | 'card';
}) {
  return (
    <Collapsible.Root defaultOpen={defaultOpen} open={open} onOpenChange={onOpenChange} className={cx(tone === 'card' && 'bg-ink-800', className)} data-testid={testId}>
      <Collapsible.Trigger className={cx('group flex w-full cursor-pointer items-center gap-2 text-left outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white', tone === 'card' ? 'min-h-10 px-3 py-2 hover:bg-ink-750' : 'min-h-8 py-1 hover:text-white')}>
        {icon && <span className="shrink-0 text-mist-500">{icon}</span>}
        <span className="min-w-0 flex-1 text-sm font-semibold text-mist-100">{title}</span>
        {meta && <span className="shrink-0 text-xs text-mist-400">{meta}</span>}
        <ChevronDown size={15} className="shrink-0 text-mist-400 transition-transform duration-200 group-data-[panel-open]:rotate-180" />
      </Collapsible.Trigger>
      <Collapsible.Panel className="h-[var(--collapsible-panel-height)] overflow-hidden transition-[height] duration-200 ease-[var(--ease-productive)] data-ending-style:h-0 data-starting-style:h-0">
        <div className={cx(tone === 'card' ? 'px-3 pb-3 pt-1' : 'pb-1 pt-2')}>{children}</div>
      </Collapsible.Panel>
    </Collapsible.Root>
  );
}
