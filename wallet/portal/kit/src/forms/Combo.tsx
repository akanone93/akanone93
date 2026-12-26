// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Combobox } from '@base-ui/react/combobox';
import { Check, ChevronDown, X } from 'lucide-react';
import type { ReactNode } from 'react';
import { en } from '../messages/en';
import { cx } from '../ui/primitives';
import { BOX, LABEL } from './field';

export type Option = { value: string; label: string; note?: string };

/** Type to find, for lists above 12 entries: banks, branches, categories, languages, staff. */
export function Combo({
  label,
  value,
  onChange,
  options,
  placeholder,
  helper,
}: {
  label: string;
  value: string | null;
  onChange: (v: string | null) => void;
  options: Option[];
  placeholder?: string;
  helper?: ReactNode;
}) {
  const now = options.find((o) => o.value === value) ?? null;
  return (
    <Combobox.Root
      items={options}
      value={now}
      onValueChange={(o) => onChange(o ? (o as Option).value : null)}
      itemToStringLabel={(o: Option) => o.label}
      isItemEqualToValue={(a: Option, b: Option) => a.value === b.value}
      autoHighlight
    >
      <div className="flex flex-col">
        <Combobox.Label className={LABEL}>{label}</Combobox.Label>
        <div className="relative">
          <Combobox.Input aria-label={label} placeholder={placeholder} className={cx(BOX, 'h-10 w-full ps-4 pe-16')} />
          <div className="absolute end-0 top-0 flex h-10 items-center">
            <Combobox.Clear
              aria-label={en.forms.clear}
              className="flex size-8 cursor-pointer items-center justify-center text-mist-400 hover:text-white"
            >
              <X size={14} />
            </Combobox.Clear>
            <Combobox.Trigger
              aria-label={en.forms.openList}
              className="flex size-9 cursor-pointer items-center justify-center text-mist-100"
            >
              <ChevronDown size={16} />
            </Combobox.Trigger>
          </div>
        </div>
        {helper && <div className="mt-1.5 text-xs leading-4 text-mist-400">{helper}</div>}
      </div>
      <List />
    </Combobox.Root>
  );
}

function List() {
  return (
    <Combobox.Portal>
      <Combobox.Positioner sideOffset={0} className="z-[90] outline-none">
        <Combobox.Popup className="w-[var(--anchor-width)] bg-ink-850 shadow-[0_2px_6px_rgba(0,0,0,0.3)] outline-none transition-[opacity,transform] duration-100 data-ending-style:opacity-0 data-starting-style:-translate-y-1 data-starting-style:opacity-0">
          <Combobox.Empty className="px-4 py-3 text-sm text-mist-400 empty:hidden">{en.forms.nothing}</Combobox.Empty>
          <Combobox.List className="scroll-thin max-h-72 overflow-y-auto">
            {(o: Option) => (
              <Combobox.Item
                key={o.value}
                value={o}
                className="grid min-h-10 cursor-pointer grid-cols-[1fr_16px] items-center gap-3 border-t border-ink-750 px-4 py-2 text-sm text-mist-300 outline-none select-none first:border-t-0 data-highlighted:bg-ink-800 data-highlighted:text-mist-100 data-selected:bg-ink-750 data-selected:text-mist-100"
              >
                <span className="min-w-0">
                  <span className="block truncate">{o.label}</span>
                  {o.note && <span className="block truncate text-xs text-mist-500">{o.note}</span>}
                </span>
                <Combobox.ItemIndicator>
                  <Check size={16} />
                </Combobox.ItemIndicator>
              </Combobox.Item>
            )}
          </Combobox.List>
        </Combobox.Popup>
      </Combobox.Positioner>
    </Combobox.Portal>
  );
}
