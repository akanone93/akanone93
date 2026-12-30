// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { Field } from '@base-ui/react/field';
import { AlertTriangle } from 'lucide-react';
import type { ReactNode } from 'react';

export const LABEL = 'mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300';
export const BOX =
  'border-b border-ink-500 bg-ink-850 text-sm text-mist-100 outline-none placeholder:text-mist-500 hover:bg-ink-800 focus:outline-2 focus:-outline-offset-2 focus:outline-white data-invalid:outline-2 data-invalid:-outline-offset-2 data-invalid:outline-rose-500';

export function Below({ error, helper }: { error?: string | null; helper?: ReactNode }) {
  if (error)
    return (
      <Field.Error match className="mt-1.5 flex items-start gap-1.5 text-xs leading-4 text-rose-400">
        <AlertTriangle size={12} aria-hidden className="mt-0.5 shrink-0" />
        {error}
      </Field.Error>
    );
  return helper ? (
    <Field.Description className="mt-1.5 text-xs leading-4 text-mist-400">{helper}</Field.Description>
  ) : null;
}
