// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { ArrowRight } from 'lucide-react';
import { useState } from 'react';
import { en } from '../messages/en';
import { type Money, moneyText, shortText } from './format';
import { type Last, NotKnown } from './NotKnown';

export type FigureProps = {
  /** What is counted. */
  label: string;
  /** As of when. */
  asOf: string;
  value: Money | bigint | number | null;
  last?: Last;
  /** Shows a shortened amount that opens the exact one. */
  short?: boolean;
  /** Passed only if the person has the right to the records behind the figure. */
  onOpen?: () => void;
};

const COUNT = new Intl.NumberFormat('en-GB');

function texts(value: FigureProps['value'], short: boolean | undefined) {
  if (value === null) return null;
  if (typeof value === 'bigint') return { shown: COUNT.format(value), exact: null };
  if (typeof value === 'number') return Number.isFinite(value) ? { shown: COUNT.format(value), exact: null } : null;
  const exact = moneyText(value);
  const shown = short ? shortText(value) : exact;
  return exact === null || shown === null ? null : { shown, exact: shown === exact ? null : exact };
}

/** A figure that says what it counts and as of when, and opens the records behind it. */
export function Figure({ label, asOf, value, last, short, onOpen }: FigureProps) {
  const [open, setOpen] = useState(false);
  const text = texts(value, short);
  const big = 'tnum ltr block text-[28px] font-light leading-9 text-mist-100 sm:text-[32px] sm:leading-10';
  return (
    <div className="flex min-h-[128px] min-w-0 flex-col items-start gap-1 bg-ink-850 p-4">
      <div className="text-sm text-mist-300">{label}</div>
      {!text ? (
        <NotKnown last={last} className="mt-1 text-base" />
      ) : text.exact ? (
        <button
          type="button"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
          title={en.signs.showExact}
          className={`${big} cursor-pointer underline decoration-ink-500 decoration-dotted underline-offset-4 outline-none hover:text-white focus-visible:outline-2 focus-visible:outline-white`}
        >
          {text.shown}
        </button>
      ) : (
        <span className={big}>{text.shown}</span>
      )}
      {open && text?.exact && (
        <div className="tnum text-xs text-mist-200">
          {en.signs.exact}: <span className="ltr">{text.exact}</span>
        </div>
      )}
      <div className="tnum mt-auto text-xs leading-[18px] text-mist-400">{en.signs.asOf(asOf)}</div>
      {onOpen && (
        <button
          type="button"
          onClick={onOpen}
          className="flex min-h-8 cursor-pointer items-center gap-1.5 text-xs text-link outline-none hover:underline focus-visible:outline-2 focus-visible:outline-white"
        >
          {en.signs.openRecords}
          <ArrowRight size={14} aria-hidden />
        </button>
      )}
    </div>
  );
}
