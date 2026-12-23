/**
 * Fields the standard does not have: money, choice from a long list, long text, tick, file, and
 * the second entry of an amount by another person. Shapes and heights are the standard's.
 */
import { useId, useRef, useState, type DragEvent, type ReactNode } from 'react';
import { Checkbox } from '@base-ui/react/checkbox';
import { Combobox } from '@base-ui/react/combobox';
import { Field } from '@base-ui/react/field';
import { AlertTriangle, Check, CheckCircle2, ChevronDown, FileUp, Loader2, X } from 'lucide-react';
import { cx } from './primitives';

const LABEL = 'mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300';
const BOX = 'border-b border-ink-500 bg-ink-850 text-sm text-mist-100 outline-none placeholder:text-mist-500 hover:bg-ink-800 focus:outline-2 focus:-outline-offset-2 focus:outline-white data-invalid:outline-2 data-invalid:-outline-offset-2 data-invalid:outline-rose-500';

function Below({ error, helper }: { error?: string | null; helper?: ReactNode }) {
  if (error)
    return (
      <Field.Error match className="mt-1.5 flex items-start gap-1.5 text-xs leading-4 text-rose-400">
        <AlertTriangle size={12} aria-hidden className="mt-0.5 shrink-0" />
        {error}
      </Field.Error>
    );
  return helper ? <Field.Description className="mt-1.5 text-xs leading-4 text-mist-400">{helper}</Field.Description> : null;
}

/* ---- Money ------------------------------------------------------------------------------- */

/** Text to minor units. Returns null for anything that is not an amount of this currency. */
export function parseMinor(text: string, digits: number): number | null {
  const t = text.replace(/[\s, ’']/g, '');
  const m = /^(\d{1,13})(?:\.(\d*))?$/.exec(t);
  if (!m || (m[2]?.length ?? 0) > digits) return null;
  return Number(m[1]) * 10 ** digits + Number((m[2] ?? '').padEnd(digits, '0') || 0);
}

/** An amount. The code stands in the field, thousands are grouped while typing, and the value is minor units. */
export function MoneyField({ label, value, onChange, currency, digits = 2, helper, error, className }: { label: string; value: number | null; onChange: (minor: number | null) => void; currency: string; digits?: number; helper?: ReactNode; error?: string | null; className?: string }) {
  const show = (v: number | null) => (v == null ? '' : `${Math.floor(v / 10 ** digits).toLocaleString('en-GB')}${digits ? `.${String(v % 10 ** digits).padStart(digits, '0')}` : ''}`);
  const [text, setText] = useState(show(value));
  const [bad, setBad] = useState(false);
  return (
    <Field.Root invalid={!!error || bad} className={cx('flex flex-col', className)}>
      <Field.Label className={LABEL}>{label}</Field.Label>
      <div className="relative">
        <span aria-hidden className="pointer-events-none absolute start-4 top-1/2 -translate-y-1/2 text-xs text-mist-400">
          {currency}
        </span>
        <Field.Control
          value={text}
          inputMode="decimal"
          autoComplete="off"
          onChange={(e) => {
            const raw = e.target.value;
            const v = parseMinor(raw, digits);
            const [a, b] = raw.replace(/[\s,]/g, '').split('.');
            setText(v == null ? raw : Number(a || 0).toLocaleString('en-GB') + (b !== undefined ? `.${b}` : ''));
            setBad(raw !== '' && v == null);
            onChange(raw === '' ? null : v);
          }}
          onBlur={() => !bad && setText(show(parseMinor(text, digits)))}
          className={cx(BOX, 'tnum h-10 w-full ps-14 pe-4 text-end')}
        />
      </div>
      <Below error={error ?? (bad ? `An amount in ${currency} has digits and ${digits ? `at most ${digits} decimals` : 'no decimals'}.` : null)} helper={helper} />
    </Field.Root>
  );
}

/**
 * The amount, typed again by the second person. The amount of the proposal is not shown here and
 * is not sent to the browser: the server compares. Equal amounts light the line under the field.
 */
export function Rekey({ label = 'Type the amount again', currency, digits = 2, check, onEqual }: { label?: string; currency: string; digits?: number; check: (minor: number) => Promise<{ equal: boolean; left: number }>; onEqual: () => void }) {
  const [v, setV] = useState<number | null>(null);
  const [state, setState] = useState<'idle' | 'busy' | 'equal' | 'differs'>('idle');
  const [left, setLeft] = useState<number | null>(null);
  const run = async () => {
    if (v == null) return;
    setState('busy');
    const r = await check(v);
    setLeft(r.left);
    setState(r.equal ? 'equal' : 'differs');
    if (r.equal) onEqual();
  };
  return (
    <div className="relative">
      <div className={cx('flex items-end gap-2', state === 'equal' && 'pointer-events-none')}>
        <MoneyField
          label={label}
          value={v}
          currency={currency}
          digits={digits}
          onChange={(x) => {
            setV(x);
            if (state !== 'equal') setState('idle');
          }}
          className="min-w-0 flex-1"
        />
        <button type="button" onClick={run} disabled={v == null || state === 'busy' || state === 'equal' || left === 0} className="flex h-10 shrink-0 cursor-pointer items-center gap-3 bg-ink-750 px-4 text-sm text-mist-100 outline-none hover:bg-ink-700 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white disabled:cursor-not-allowed disabled:text-ink-500">
          Compare
          {state === 'busy' ? <Loader2 size={16} className="animate-spin" /> : <Check size={16} />}
        </button>
      </div>
      {state === 'equal' && (
        <div className="horizon sweep mt-px" aria-hidden>
          <span data-state="proven" />
        </div>
      )}
      <p role="status" className={cx('mt-1.5 flex min-h-4 items-center gap-1.5 text-xs leading-4', state === 'differs' ? 'text-rose-300' : 'text-mist-400')}>
        {state === 'equal' && (
          <>
            <CheckCircle2 size={13} className="text-emerald-400" aria-hidden /> Equal to the proposal.
          </>
        )}
        {state === 'differs' && (
          <>
            <AlertTriangle size={13} aria-hidden /> {left ? `Not the amount of the proposal. ${left === 1 ? 'One try' : `${left} tries`} left.` : 'Not the amount of the proposal. The proposal goes back to the person who made it.'}
          </>
        )}
        {(state === 'idle' || state === 'busy') && 'Read it from the source document, not from this page.'}
      </p>
    </div>
  );
}

/* ---- Text and ticks ------------------------------------------------------------------------ */

/** Long text with a counter: reasons, notes, answers. */
export function AreaField({ label, value, onChange, max, rows = 3, placeholder, helper, error }: { label: string; value: string; onChange: (v: string) => void; max: number; rows?: number; placeholder?: string; helper?: ReactNode; error?: string | null }) {
  const left = max - value.length;
  return (
    <Field.Root invalid={!!error || left < 0} className="flex flex-col">
      <div className="flex items-baseline justify-between">
        <Field.Label className={LABEL}>{label}</Field.Label>
        <span className={cx('tnum text-xs', left < 0 ? 'text-rose-300' : 'text-mist-500')}>{left < 0 ? `${-left} too many` : `${value.length} of ${max}`}</span>
      </div>
      <Field.Control render={<textarea rows={rows} />} value={value} placeholder={placeholder} onChange={(e) => onChange(e.target.value)} className={cx(BOX, 'w-full resize-y px-4 py-2.5 leading-5')} />
      <Below error={error} helper={helper} />
    </Field.Root>
  );
}

/** One tick with its sentence. The whole line can be pressed. */
export function CheckRow({ checked, onChange, children, note }: { checked: boolean; onChange: (v: boolean) => void; children: ReactNode; note?: ReactNode }) {
  return (
    <label className="flex cursor-pointer items-start gap-3 py-2 text-sm">
      <Checkbox.Root checked={checked} onCheckedChange={onChange} className="mt-0.5 flex size-4 shrink-0 items-center justify-center border border-mist-300 outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white data-checked:border-mist-100 data-checked:bg-mist-100">
        <Checkbox.Indicator className="text-ink-900">
          <Check size={12} strokeWidth={3} />
        </Checkbox.Indicator>
      </Checkbox.Root>
      <span className="min-w-0">
        <span className="text-mist-100">{children}</span>
        {note && <span className="mt-0.5 block text-xs leading-[18px] text-mist-400">{note}</span>}
      </span>
    </label>
  );
}

/* ---- Choice from a long list ------------------------------------------------------------------ */

export type Option = { value: string; label: string; note?: string };

/** Type to find, for lists above 12 entries: banks, branches, categories, languages, staff. */
export function Combo({ label, value, onChange, options, placeholder, helper }: { label: string; value: string | null; onChange: (v: string | null) => void; options: Option[]; placeholder?: string; helper?: ReactNode }) {
  const now = options.find((o) => o.value === value) ?? null;
  return (
    <Combobox.Root items={options} value={now} onValueChange={(o) => onChange(o ? (o as Option).value : null)} itemToStringLabel={(o: Option) => o.label} isItemEqualToValue={(a: Option, b: Option) => a.value === b.value} autoHighlight>
      <div className="flex flex-col">
        <Combobox.Label className={LABEL}>{label}</Combobox.Label>
        <div className="relative">
          <Combobox.Input placeholder={placeholder} className={cx(BOX, 'h-10 w-full ps-4 pe-16')} />
          <div className="absolute end-0 top-0 flex h-10 items-center">
            <Combobox.Clear aria-label="Clear" className="flex size-8 cursor-pointer items-center justify-center text-mist-400 hover:text-white">
              <X size={14} />
            </Combobox.Clear>
            <Combobox.Trigger aria-label="Open the list" className="flex size-9 cursor-pointer items-center justify-center text-mist-100">
              <ChevronDown size={16} />
            </Combobox.Trigger>
          </div>
        </div>
        {helper && <div className="mt-1.5 text-xs leading-4 text-mist-400">{helper}</div>}
      </div>
      <Combobox.Portal>
        <Combobox.Positioner sideOffset={0} className="z-[90] outline-none">
          <Combobox.Popup className="w-[var(--anchor-width)] bg-ink-850 shadow-[0_2px_6px_rgba(0,0,0,0.3)] outline-none transition-[opacity,transform] duration-100 data-ending-style:opacity-0 data-starting-style:-translate-y-1 data-starting-style:opacity-0">
            <Combobox.Empty className="px-4 py-3 text-sm text-mist-400 empty:hidden">Nothing with this name.</Combobox.Empty>
            <Combobox.List className="scroll-thin max-h-72 overflow-y-auto">
              {(o: Option) => (
                <Combobox.Item key={o.value} value={o} className="grid min-h-10 cursor-pointer grid-cols-[1fr_16px] items-center gap-3 border-t border-ink-750 px-4 py-2 text-sm text-mist-300 outline-none select-none first:border-t-0 data-highlighted:bg-ink-800 data-highlighted:text-mist-100 data-selected:bg-ink-750 data-selected:text-mist-100">
                  <span className="min-w-0">
                    <span className="block truncate">{o.label}</span>
                    {o.note && <span className="block truncate text-xs text-mist-500">{o.note}</span>}
                  </span>
                  <Combobox.ItemIndicator>
                    <Check size={16} />
                  </Combobox.ItemIndicator>
                </Combobox.Item>
              )}
            </Combobox.List>
          </Combobox.Popup>
        </Combobox.Positioner>
      </Combobox.Portal>
    </Combobox.Root>
  );
}

/* ---- Files ---------------------------------------------------------------------------------------- */

export type FileState =
  | { step: 'none' }
  | { step: 'sending'; name: string; done: number }
  | { step: 'checking'; name: string; lines: number; checked: number }
  | { step: 'ready'; name: string; lines: number; errors: number; warnings: number };

/** A file from choosing to the result of its check. Solid lines are fine, hatched ones wait, diamonds need a look. */
export function FileCheck({ label, accept, limit, state, onFile, onRemove, children }: { label: string; accept: string; limit: string; state: FileState; onFile: (f: File) => void; onRemove: () => void; children?: ReactNode }) {
  const input = useRef<HTMLInputElement>(null);
  const [over, setOver] = useState(false);
  const id = useId();
  const drop = (e: DragEvent) => {
    e.preventDefault();
    setOver(false);
    const f = e.dataTransfer.files[0];
    if (f) onFile(f);
  };
  if (state.step === 'none')
    return (
      <div>
        <div id={id} className={LABEL}>
          {label}
        </div>
        <button type="button" aria-describedby={id} onClick={() => input.current?.click()} onDragOver={(e) => (e.preventDefault(), setOver(true))} onDragLeave={() => setOver(false)} onDrop={drop} className={cx('flex min-h-24 w-full cursor-pointer items-center gap-4 border border-dashed px-5 text-start text-sm outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white', over ? 'border-accent bg-ink-800' : 'border-ink-500 bg-ink-850 hover:bg-ink-800')}>
          <FileUp size={24} strokeWidth={1.5} aria-hidden className="shrink-0 text-mist-400" />
          <span>
            <span className="block text-mist-100">Choose a file or drop it here</span>
            <span className="mt-0.5 block text-xs text-mist-400">{limit}</span>
          </span>
        </button>
        <input ref={input} type="file" accept={accept} hidden onChange={(e) => e.target.files?.[0] && onFile(e.target.files[0])} />
      </div>
    );
  const total = state.step === 'sending' ? 1 : state.lines;
  const good = state.step === 'sending' ? state.done : state.step === 'checking' ? state.checked / total : (total - state.errors - state.warnings) / total;
  return (
    <div className="bg-ink-850">
      <div className="flex items-center gap-3 px-4 py-3 text-sm">
        <span className="min-w-0 flex-1">
          <span className="block truncate text-mist-100">{state.name}</span>
          <span role="status" className="tnum block text-xs text-mist-400">
            {state.step === 'sending' && `Sending, ${Math.round(state.done * 100)}%`}
            {state.step === 'checking' && `Checking line ${state.checked.toLocaleString('en-GB')} of ${state.lines.toLocaleString('en-GB')}`}
            {state.step === 'ready' && `${state.lines.toLocaleString('en-GB')} lines: ${state.errors ? `${state.errors} with errors` : 'no errors'}${state.warnings ? `, ${state.warnings} to look at` : ''}`}
          </span>
        </span>
        <button type="button" aria-label="Remove the file" onClick={onRemove} className="flex size-8 cursor-pointer items-center justify-center text-mist-400 outline-none hover:bg-ink-750 hover:text-white focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
          <X size={16} />
        </button>
      </div>
      <div className="flex h-1 gap-[2px]" aria-hidden>
        <span className="bg-accent transition-[width] duration-300" style={{ width: `${good * 100}%` }} />
        {state.step === 'ready' ? (
          <>
            {state.warnings > 0 && <span className="min-w-1 bg-amber-400" style={{ width: `${(state.warnings / total) * 100}%` }} />}
            {state.errors > 0 && <span className="min-w-1 bg-rose-500" style={{ width: `${(state.errors / total) * 100}%` }} />}
          </>
        ) : (
          <span className="hatch flex-1 [--hatch:#6f6f6f]" />
        )}
      </div>
      {children}
    </div>
  );
}
