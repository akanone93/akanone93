// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Search } from 'lucide-react';
import { en } from '../messages/en';

/** The entry to the box, in the middle of the header. */
export function FindButton({ onOpen }: { onOpen: () => void }) {
  return (
    <button
      type="button"
      onClick={onOpen}
      className="flex h-8 cursor-pointer items-center gap-2.5 bg-ink-850 px-3 text-sm text-mist-400 outline-none transition-colors hover:bg-ink-800 hover:text-mist-200 focus-visible:outline-2 focus-visible:outline-white md:w-[300px] xl:w-[420px]"
    >
      <Search size={15} aria-hidden />
      <span className="hidden flex-1 truncate text-start md:block">{en.find.label}</span>
      <span className="hidden gap-1 md:flex" aria-hidden>
        <kbd className="key">Ctrl</kbd>
        <kbd className="key">K</kbd>
      </span>
      <span className="sr-only">{en.frame.ctrlK}</span>
    </button>
  );
}
