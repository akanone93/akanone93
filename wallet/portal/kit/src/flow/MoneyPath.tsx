// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import type { LucideIcon } from 'lucide-react';
import { Fragment, type ReactNode } from 'react';
import { cx } from '../ui/primitives';
import { type Leg, LegLine } from './LegLine';

export type Stop = {
  key: string;
  icon: LucideIcon;
  title: ReactNode;
  sub?: ReactNode;
  amount?: ReactNode;
  held?: boolean;
};
/** From where to where, through what, and how far the money has come. */
export function MoneyPath({ stops, legs, label }: { stops: Stop[]; legs: Leg[]; label: string }) {
  return (
    <ol aria-label={label} className="flex flex-col md:flex-row md:items-start">
      {stops.map((s, i) => (
        <Fragment key={s.key}>
          <li className="flex items-center gap-3 md:w-[148px] md:flex-col md:items-center md:gap-0 md:text-center">
            <span
              className={cx(
                'relative flex size-10 shrink-0 items-center justify-center text-mist-100',
                s.held ? 'hatch bg-ink-750' : 'bg-ink-750',
              )}
            >
              <s.icon size={18} strokeWidth={1.6} aria-hidden />
            </span>
            <span className="min-w-0 md:mt-3 md:w-full">
              <span className="block truncate text-sm text-mist-100">{s.title}</span>
              {s.sub && <span className="block truncate text-xs text-mist-400">{s.sub}</span>}
              {s.amount && <span className="mt-1 block text-sm">{s.amount}</span>}
            </span>
          </li>
          {legs[i] && <LegLine leg={legs[i]} />}
        </Fragment>
      ))}
    </ol>
  );
}
