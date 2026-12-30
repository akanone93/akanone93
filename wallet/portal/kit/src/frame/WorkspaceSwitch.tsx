// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Popover } from '@base-ui/react/popover';
import { Check, ChevronDown, ExternalLink, type LucideIcon } from 'lucide-react';
import { useState } from 'react';
import { useNavigate } from 'react-router';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';

export type Workspace = { key: string; name: string; line: string; icon: LucideIcon; to: string; outside?: boolean };

function Entry({ item: w, current, close }: { item: Workspace; current: string; close: () => void }) {
  const nav = useNavigate();
  const inner = (
    <>
      <w.icon size={20} strokeWidth={1.5} aria-hidden className={w.key === current ? 'text-accent' : 'text-mist-400'} />
      <span className="min-w-0 flex-1">
        <span className="block text-sm text-mist-100">{w.name}</span>
        <span className="mt-0.5 block text-xs leading-[18px] text-mist-400">{w.line}</span>
      </span>
      {w.key === current && <Check size={16} aria-label={en.frame.openNow} className="mt-0.5 text-mist-100" />}
      {w.outside && <ExternalLink size={16} aria-label={en.frame.another} className="mt-0.5 text-mist-400" />}
    </>
  );
  const look =
    'relative flex w-full cursor-pointer items-start gap-3 border-t border-ink-750 px-4 py-4 text-start outline-none first:border-t-0 hover:bg-ink-800 focus-visible:bg-ink-800';
  const go = () => {
    close();
    nav(w.to);
  };
  return w.outside ? (
    <a href={w.to} rel="noreferrer" onClick={close} className={look}>
      {inner}
    </a>
  ) : (
    <button type="button" onClick={go} className={look}>
      {inner}
    </button>
  );
}

/**
 * Which workspace is open, and the way to the other one. Another system (`outside`) is a plain link
 * to its own address: it has its own session and its own rights, and nothing is handed over.
 */
export function WorkspaceSwitch({ items, current }: { items: Workspace[]; current: string }) {
  const [open, setOpen] = useState(false);
  const now = items.find((i) => i.key === current) ?? items[0];
  if (!now) return null;
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger className="flex h-12 cursor-pointer items-center gap-2.5 border-e border-ink-750 px-4 text-sm text-mist-100 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white data-[popup-open]:bg-ink-850">
        <now.icon size={16} strokeWidth={1.75} aria-hidden />
        <span className="font-semibold max-[399px]:sr-only">{now.name}</span>
        <ChevronDown size={14} aria-hidden className={cx('text-mist-400 transition-transform', open && 'rotate-180')} />
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner align="start" sideOffset={0} className="z-50">
          <Popover.Popup className="edge-flare w-[340px] bg-ink-850 shadow-[0_8px_24px_rgba(0,0,0,0.5)] outline outline-1 outline-ink-700">
            <Popover.Title className="sr-only">{en.frame.workspaces}</Popover.Title>
            {items.map((w) => (
              <Entry key={w.key} item={w} current={current} close={() => setOpen(false)} />
            ))}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
