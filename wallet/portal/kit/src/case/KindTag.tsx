// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import type { ReactNode } from 'react';
import { Tag, type TagColor } from '../ui/primitives';

/** Marks what kind of matter a case is, in the standard's tag colours. */
export const KIND_COLOR: Record<string, TagColor> = {
  fraud: 'orange',
  screening: 'purple',
  approval: 'blue',
  difference: 'yellow',
  dispute: 'cyan',
  application: 'gray',
};
export function KindTag({ kind, children }: { kind: string; children: ReactNode }) {
  return <Tag color={KIND_COLOR[kind] ?? 'gray'}>{children}</Tag>;
}
