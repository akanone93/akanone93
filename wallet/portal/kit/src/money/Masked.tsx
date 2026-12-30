// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Lock } from 'lucide-react';
import { en } from '../messages/en';
import { NotKnown } from './NotKnown';

const HIDDEN = '•';

/** A masked value with a lock. A text without the mask sign is refused: the value never gets into the page. */
export function Masked({ label, masked }: { label: string; masked: string | null }) {
  return (
    <span className="inline-flex min-w-0 items-center gap-1.5 text-sm">
      <span className="sr-only">
        {label}, {en.signs.masked}:
      </span>
      {masked?.includes(HIDDEN) ? (
        <>
          <Lock size={11} aria-hidden className="shrink-0 text-mist-400" />
          <span data-private={label} className="ltr min-w-0 truncate tracking-[0.08em] text-mist-300">
            {masked}
          </span>
        </>
      ) : (
        <NotKnown />
      )}
    </span>
  );
}
