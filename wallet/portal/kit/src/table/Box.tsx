// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Checkbox } from '@base-ui/react/checkbox';
import { Check, Minus } from 'lucide-react';

export function Box({ on, some, label, change }: { on: boolean; some?: boolean; label: string; change: () => void }) {
  return (
    <Checkbox.Root
      checked={on}
      indeterminate={some && !on}
      onCheckedChange={change}
      aria-label={label}
      className="flex size-4 cursor-pointer items-center justify-center border border-mist-300 bg-transparent outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white data-checked:border-mist-100 data-checked:bg-mist-100 data-indeterminate:bg-mist-100"
    >
      <Checkbox.Indicator className="text-ink-900">
        {some && !on ? <Minus size={12} strokeWidth={3} /> : <Check size={12} strokeWidth={3} />}
      </Checkbox.Indicator>
    </Checkbox.Root>
  );
}
