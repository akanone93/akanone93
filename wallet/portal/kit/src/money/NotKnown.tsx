// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { CircleHelp } from 'lucide-react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

/** The last value that was read, with its time. */
export type Last = { at: string; value?: string };

/** A value that is missing or could not be read: never zero, empty or healthy. */
export function NotKnown({ last, className }: { last?: Last; className?: string }) {
  const t = en.signs;
  const text = !last ? t.notKnown : last.value ? t.notKnownValue(last.at, last.value) : t.notKnownAt(last.at);
  return (
    <span className={cx('tnum inline-flex items-center gap-1.5 text-mist-400', className)}>
      <CircleHelp size={14} aria-hidden className="shrink-0" />
      {text}
    </span>
  );
}
