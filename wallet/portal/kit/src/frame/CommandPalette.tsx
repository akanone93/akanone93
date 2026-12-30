// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
// biome-ignore-all lint/a11y/useSemanticElements: a combobox with a list of its own
// biome-ignore-all lint/a11y/useFocusableInteractive: the field holds the focus and names the active option
// biome-ignore-all lint/a11y/useKeyWithClickEvents: the field moves and chooses by keyboard
import { Dialog } from '@base-ui/react/dialog';
import { CornerDownLeft, type LucideIcon, Search } from 'lucide-react';
import { type KeyboardEvent, useEffect, useMemo, useRef, useState } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';
import { recognise } from './recognise';

export type Command = {
  key: string;
  group: 'open' | 'go' | 'do';
  /** Without the right the command is not offered. */
  right: boolean;
  label: string;
  note?: string;
  icon: LucideIcon;
  words?: string;
  keys?: string;
  run: () => void;
};

function useRows(
  commands: Command[],
  q: string,
  kind: string | undefined,
  onFind: (text: string, kind: string) => void,
  onRecord: (text: string) => Command[],
): Command[] {
  const found = useMemo(() => {
    const w = q.toLowerCase().split(/\s+/).filter(Boolean);
    return commands.filter(
      (c) =>
        c.right && w.every((x) => `${c.label} ${c.words ?? ''} ${en.frame.group[c.group]}`.toLowerCase().includes(x)),
    );
  }, [q, commands]);
  // A record is opened by its complete number only. There is no search with a part of a value (OPS-010).
  const rows: Command[] = kind
    ? [
        {
          key: '__find',
          group: 'open',
          right: true,
          label: `${kind}: ${q.trim()}`,
          note: en.frame.byForm,
          icon: Search,
          run: () => onFind(q.trim(), kind),
        },
        ...onRecord(q.trim()),
        ...found,
      ]
    : [...onRecord(q.trim()), ...found];
  return rows;
}

/** Ctrl K, Cmd K, or a slash outside a field. */
function useOpenKeys(onOpenChange: (o: boolean) => void) {
  useEffect(() => {
    const f = (e: globalThis.KeyboardEvent) => {
      const typing = (e.target as HTMLElement | null)?.closest('input, textarea, [contenteditable]');
      if (((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') || (e.key === '/' && !typing)) {
        e.preventDefault();
        onOpenChange(true);
      }
    };
    window.addEventListener('keydown', f);
    return () => window.removeEventListener('keydown', f);
  }, [onOpenChange]);
}

function Option({
  command: c,
  head,
  on,
  point,
  go,
}: {
  command: Command;
  head: boolean;
  on: boolean;
  point: () => void;
  go: () => void;
}) {
  return (
    <div>
      {head && <div className="px-4 pb-1 pt-3 text-xs text-mist-500">{en.frame.group[c.group]}</div>}
      <div
        id={`palette-${c.key}`}
        role="option"
        aria-selected={on}
        onMouseMove={point}
        onClick={go}
        className={cx(
          'flex h-11 cursor-pointer items-center gap-3 px-4 text-sm',
          on ? 'bg-ink-750 text-mist-100' : 'text-mist-300',
        )}
      >
        <c.icon size={16} strokeWidth={1.75} aria-hidden className="shrink-0 text-mist-400" />
        <span className="min-w-0 flex-1 truncate">{c.label}</span>
        {c.note && <span className="hidden truncate text-xs text-mist-500 sm:block">{c.note}</span>}
        {c.keys && <kbd className="key">{c.keys}</kbd>}
        {on && <CornerDownLeft size={14} aria-hidden className="text-mist-400" />}
      </div>
    </div>
  );
}

/** Opened with Ctrl K, Cmd K or a slash. It goes to pages, opens records from a pasted text and starts actions. */
export function CommandPalette({
  open,
  onOpenChange,
  commands,
  onFind,
  onRecord = () => [],
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  commands: Command[];
  onFind: (text: string, kind: string) => void;
  /** The other pages of a recognised record. */
  onRecord?: (text: string) => Command[];
}) {
  const [q, setQ] = useState('');
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  const kind = recognise(q);
  const rows = useRows(commands, q, kind, onFind, onRecord);
  useOpenKeys(onOpenChange);
  // What was typed can name a record: it does not stay in the box (PRT-513).
  useEffect(() => {
    if (open) return;
    setQ('');
    setAt(0);
  }, [open]);
  const go = (c?: Command) => {
    if (!c) return;
    onOpenChange(false);
    setQ('');
    setAt(0);
    c.run();
  };
  const keys = (e: KeyboardEvent) => {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const n = Math.min(rows.length - 1, Math.max(0, at + (e.key === 'ArrowDown' ? 1 : -1)));
      setAt(n);
      list.current?.querySelector(`#palette-${CSS.escape(rows[n]?.key ?? '')}`)?.scrollIntoView({ block: 'nearest' });
    }
    if (e.key === 'Enter' && !e.repeat) go(rows[at]);
  };
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-[80] bg-ink-950/60 transition-opacity duration-150 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <Dialog.Viewport className="fixed inset-0 z-[81] flex items-start justify-center p-3 pt-[12dvh]">
          <Dialog.Popup className="edge-flare flex max-h-[70dvh] w-full max-w-[640px] flex-col bg-ink-850 shadow-[0_8px_32px_rgba(0,0,0,0.5)] outline-none transition-[opacity,transform] duration-150 ease-[var(--ease-expressive)] data-ending-style:opacity-0 data-starting-style:-translate-y-1 data-starting-style:opacity-0">
            <Dialog.Title className="sr-only">{en.find.label}</Dialog.Title>
            <div className="relative flex h-14 shrink-0 items-center gap-3 border-b border-ink-750 px-4 focus-within:outline-2 focus-within:-outline-offset-2 focus-within:outline-white">
              <Search size={18} aria-hidden className="text-mist-400" />
              <input
                value={q}
                // biome-ignore lint/a11y/noAutofocus: the box is opened to type into it
                autoFocus
                onChange={(e) => {
                  setQ(e.target.value);
                  setAt(0);
                }}
                role="combobox"
                aria-expanded="true"
                aria-controls="palette-list"
                aria-activedescendant={rows[at] ? `palette-${rows[at].key}` : undefined}
                aria-label={en.find.label}
                placeholder={en.frame.paste}
                onKeyDown={keys}
                className="h-full min-w-0 flex-1 bg-transparent text-base text-mist-100 outline-none placeholder:text-mist-500 focus-visible:outline-none"
              />
              {kind && <span className="shrink-0 text-xs text-blue-300">{kind}</span>}
            </div>
            <div
              ref={list}
              id="palette-list"
              role="listbox"
              aria-label={en.frame.results}
              className="scroll-thin min-h-0 flex-1 overflow-y-auto py-1"
            >
              {rows.length === 0 && <p className="px-4 py-8 text-center text-sm text-mist-400">{en.frame.nothing}</p>}
              {rows.map((c, i) => (
                <Option
                  key={c.key}
                  command={c}
                  head={rows[i - 1]?.group !== c.group}
                  on={i === at}
                  point={() => setAt(i)}
                  go={() => go(c)}
                />
              ))}
            </div>
          </Dialog.Popup>
        </Dialog.Viewport>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
