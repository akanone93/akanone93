// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Popover } from '@base-ui/react/popover';
import type { ReactNode } from 'react';
import { en } from '../messages/en';

/** A figure that explains itself: what it counts, from where, as of when, and a way to the records. */
export function Explain({
  children,
  title,
  text,
  rows,
  onOpen,
}: {
  children: ReactNode;
  title: string;
  text: ReactNode;
  rows: [string, ReactNode][];
  onOpen?: () => void;
}) {
  return (
    <Popover.Root>
      <Popover.Trigger className="cursor-help border-b border-dotted border-mist-500 text-start outline-none hover:border-mist-100 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white">
        {children}
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner sideOffset={8} align="start" className="z-[95]">
          <Popover.Popup className="edge-flare w-80 bg-ink-850 p-4 text-sm shadow-[0_8px_32px_rgba(0,0,0,0.5)] outline outline-1 outline-ink-700">
            <Popover.Title className="text-base text-mist-100">{title}</Popover.Title>
            <Popover.Description className="mt-1 leading-5 text-mist-300">{text}</Popover.Description>
            <dl className="mt-3 divide-y divide-ink-750 border-t border-ink-750 text-xs">
              {rows.map(([k, v]) => (
                <div key={k} className="grid grid-cols-[88px_minmax(0,1fr)] gap-3 py-2">
                  <dt className="text-mist-400">{k}</dt>
                  <dd className="tnum text-mist-200">{v}</dd>
                </div>
              ))}
            </dl>
            {onOpen && (
              <button
                type="button"
                onClick={onOpen}
                className="mt-3 cursor-pointer text-sm text-link outline-none hover:underline focus-visible:outline-2 focus-visible:outline-white"
              >
                {en.evidence.openRecords} →
              </button>
            )}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
