// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The lists of this portal and the counts of its navigation. */
import { blockRead, listsOf } from '@wallet/portal-kit/engine/lists';
import { operationOf } from './client';
import type { Record_ } from './wire';
import * as wire from './wire';

export { blockRead, type Place, places } from '@wallet/portal-kit/engine/lists';
export const { blockOf, filtersOf, toAddress, fromAddress } = listsOf(operationOf, wire);

export const COUNTS: Readonly<Record<string, { op: string; state: RegExp }>> = {
  Work: { op: 'ops.ListQueue', state: /_NEW$/ },
  Changes: { op: 'staff.ListChanges', state: /_WAITING$/ },
  Applications: { op: 'onboarding.ListApplications', state: /_REVIEW$/ },
  Differences: { op: 'settlement.ListExceptions', state: /_OPEN$/ },
  Risk: { op: 'risk.ListCases', state: /_OPEN$/ },
};

export function countRequest(label: string): { op: string; request: Record_ } | null {
  const count = COUNTS[label];
  if (!count) return null;
  const state = wire
    .statesOf((wire.fieldsOf(operationOf(count.op)?.input ?? '') ?? new Map()).get('state')?.type ?? '')
    .find((s) => count.state.test(s));
  return { op: count.op, request: blockOf(count.op, state ? { state } : {}) };
}

/** A count is said only where every row has been read. */
export function countRead(value: Record_): number | null {
  const { rows, next } = blockRead(value);
  return next ? null : rows.length;
}
