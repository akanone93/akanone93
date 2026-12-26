// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Checkbox } from '@base-ui/react/checkbox';
import { Field } from '@base-ui/react/field';
import { Check } from 'lucide-react';
import type { ReactNode } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';
import { Below, BOX, LABEL } from './field';

/** Long text with a counter: reasons, notes, answers. */
export function AreaField({
  label,
  value,
  onChange,
  max,
  rows = 3,
  placeholder,
  helper,
  error,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
  max: number;
  rows?: number;
  placeholder?: string;
  helper?: ReactNode;
  error?: string | null;
}) {
  const left = max - value.length;
  return (
    <Field.Root invalid={!!error || left < 0} className="flex flex-col">
      <div className="flex items-baseline justify-between">
        <Field.Label className={LABEL}>{label}</Field.Label>
        <span className={cx('tnum text-xs', left < 0 ? 'text-rose-300' : 'text-mist-500')}>
          {left < 0 ? en.forms.over(-left) : en.forms.count(value.length, max)}
        </span>
      </div>
      <Field.Control
        render={<textarea rows={rows} />}
        value={value}
        placeholder={placeholder}
        onChange={(e) => onChange(e.target.value)}
        className={cx(BOX, 'w-full resize-y px-4 py-2.5 leading-5')}
      />
      <Below error={error} helper={helper} />
    </Field.Root>
  );
}

/** One tick with its sentence. The whole line can be pressed. */
export function CheckRow({
  checked,
  onChange,
  children,
  note,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  children: ReactNode;
  note?: ReactNode;
}) {
  return (
    // biome-ignore lint/a11y/noLabelWithoutControl: the checkbox inside is the control
    <label className="flex cursor-pointer items-start gap-3 py-2 text-sm">
      <Checkbox.Root
        checked={checked}
        onCheckedChange={onChange}
        className="mt-0.5 flex size-4 shrink-0 items-center justify-center border border-mist-300 outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white data-checked:border-mist-100 data-checked:bg-mist-100"
      >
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
