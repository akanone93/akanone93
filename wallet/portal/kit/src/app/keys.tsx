// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Single keys of a page. They never act in a field, with a modifier or over a sheet. */
import { Dialog } from '@base-ui/react/dialog';
import { useEffect, useState } from 'react';
import { en } from '../messages/en';
import { setSingleKeys, singleKeys } from './settings';

export type PageKey = { key: string; says: string; act: () => void };

const busy = (target: EventTarget | null) =>
  (target instanceof HTMLElement && target.closest('input, textarea, select, [contenteditable]') !== null) ||
  document.querySelector('[role="dialog"]') !== null;

/** Runs a page key; never in a field, with a modifier, over a sheet, or when the person switched them off. */
export function useSingleKeys(keys: readonly PageKey[], onList?: () => void, on = singleKeys()) {
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (e.repeat || e.ctrlKey || e.metaKey || e.altKey || busy(e.target)) return;
      if (e.key === '?') onList?.();
      else if (on) keys.find((k) => k.key === e.key.toLowerCase())?.act();
    };
    window.addEventListener('keydown', press);
    return () => window.removeEventListener('keydown', press);
  }, [keys, onList, on]);
}

export function PageKeys({ keys }: { keys: readonly PageKey[] }) {
  const [on, setOn] = useState(singleKeys);
  const [listed, setListed] = useState(false);
  useSingleKeys(keys, () => setListed(true), on);
  return (
    <Dialog.Root open={listed} onOpenChange={setListed}>
      <Dialog.Trigger className="min-h-8 text-sm text-link">{en.keys.list}</Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 bg-black/60" />
        <Dialog.Popup className="fixed inset-x-4 top-16 mx-auto max-w-[420px] bg-ink-850 p-6">
          <Dialog.Title className="text-lg text-mist-100">{en.keys.list}</Dialog.Title>
          <dl className="my-3 text-sm text-mist-300">
            {keys.map((k) => (
              <div key={k.key} className="flex gap-3 py-1">
                <dt className="font-mono uppercase text-mist-100">{k.key}</dt>
                <dd>{k.says}</dd>
              </div>
            ))}
          </dl>
          <label className="flex min-h-8 items-center gap-2 text-sm text-mist-100">
            <input
              type="checkbox"
              checked={on}
              onChange={(e) => {
                setSingleKeys(e.target.checked);
                setOn(e.target.checked);
              }}
            />
            {en.keys.off}
          </label>
          <Dialog.Close className="min-h-8 text-sm text-link">{en.keys.close}</Dialog.Close>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
