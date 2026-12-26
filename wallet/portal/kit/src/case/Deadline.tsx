// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { AlertTriangle, Clock } from 'lucide-react';
import { cx } from '../ui/primitives';

export type Urgency = 'calm' | 'soon' | 'late';

/** Time left in words, with a sign for its urgency: a clock, a triangle, a filled triangle. */
export function Deadline({
  text,
  urgency = 'calm',
  className,
}: {
  text: string;
  urgency?: Urgency;
  className?: string;
}) {
  return (
    <span
      className={cx(
        'tnum inline-flex items-center gap-1.5 whitespace-nowrap text-xs',
        urgency === 'late' ? 'text-rose-300' : urgency === 'soon' ? 'text-amber-200' : 'text-mist-400',
        className,
      )}
    >
      {urgency === 'calm' ? (
        <Clock size={12} aria-hidden />
      ) : (
        <AlertTriangle size={12} aria-hidden fill={urgency === 'late' ? 'currentColor' : 'none'} fillOpacity={0.35} />
      )}
      {text}
    </span>
  );
}
