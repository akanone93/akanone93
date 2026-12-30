// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Field } from '@base-ui/react/field';
import { type ReactNode, useState } from 'react';
import { en } from '../messages/en';
import { decimals, parts } from '../money/format';
import { cx } from '../ui/primitives';
import { typedMinor } from '../work/SecondEntry';
import { Below, BOX, LABEL } from './field';

/** An amount. The code stands in the field, thousands are grouped while typing, and the value is minor units. */
export function MoneyField({
  label,
  value,
  onChange,
  currency,
  helper,
  error,
  className,
}: {
  label: string;
  value: bigint | null;
  onChange: (minor: bigint | null) => void;
  currency: string;
  helper?: ReactNode;
  error?: string | null;
  className?: string;
}) {
  const digits = decimals(currency) ?? 0;
  const show = (v: bigint | null) => {
    const p = v === null ? null : parts({ minor: v, currency });
    return p ? `${p.whole}${p.part && `.${p.part}`}` : '';
  };
  const [text, setText] = useState(show(value));
  const [bad, setBad] = useState(false);
  return (
    <Field.Root invalid={!!error || bad} className={cx('flex flex-col', className)}>
      <Field.Label className={LABEL}>{label}</Field.Label>
      <div className="relative">
        <span
          aria-hidden
          className="pointer-events-none absolute start-4 top-1/2 -translate-y-1/2 text-xs text-mist-400"
        >
          {currency}
        </span>
        <Field.Control
          value={text}
          inputMode="decimal"
          autoComplete="off"
          onChange={(e) => {
            const raw = e.target.value;
            const v = typedMinor(raw, currency);
            setText(raw);
            setBad(raw !== '' && v === null);
            onChange(v);
          }}
          onBlur={() => !bad && setText(show(typedMinor(text, currency)))}
          className={cx(BOX, 'tnum h-10 w-full ps-14 pe-4 text-end')}
        />
      </div>
      <Below error={error ?? (bad ? en.forms.amount(currency, digits) : null)} helper={helper} />
    </Field.Root>
  );
}
