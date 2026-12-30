// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The steps of an action by its class, its reasons, and what has to be looked at again (§2.5, §2.6). */
import { inputsFor } from '@wallet/portal-kit/engine/inputs';
import { operationOf } from './client';
import type { Record_ } from './wire';
import * as wire from './wire';

export type Class = 'S0' | 'S1' | 'S2' | 'S3' | 'S4';
export type Step = 'reason' | 'values' | 'effect' | 'sign' | 'approve' | 'approveInConsole' | 'wait' | 'result';

const FIRST: Step[] = ['reason', 'values', 'effect'];
const STEPS: Readonly<Record<Class, readonly Step[]>> = {
  S0: [...FIRST, 'result'],
  S1: [...FIRST, 'sign', 'result'],
  S2: [...FIRST, 'sign', 'approve', 'result'],
  S3: [...FIRST, 'sign', 'approveInConsole', 'result'],
  S4: [...FIRST, 'sign', 'approveInConsole', 'wait', 'result'],
};

/** Without a class that is known, the strictest one counts. */
export const stepsOf = (cls: string | undefined): readonly Step[] => STEPS[(cls ?? 'S4') as Class] ?? STEPS.S4;

/** The names of the values that differ. An action that is prepared is checked again when one does. */
export function changed(before: Record_, after: Record_): string[] {
  const names = new Set([...Object.keys(before), ...Object.keys(after)]);
  return [...names].filter((name) => JSON.stringify(before[name]) !== JSON.stringify(after[name])).sort();
}

export type Prepared = { op: string; seen: Record_; signed: boolean };

/** After a change of the record the sheet is closed where the action is no longer possible. */
export function recheck(prepared: Prepared, now: Record_, possible: (record: Record_) => boolean) {
  const marks = changed(prepared.seen, now);
  return { marks, close: !possible(now), askAgain: marks.length > 0 };
}

export type OpenChange = { subject: string; operation: string; preparedAt: string; open: boolean };

/** The open change that stands in place of the action. */
export const openChange = (changes: readonly OpenChange[], subject: string, operation: string): OpenChange | null =>
  changes.find((c) => c.open && c.subject === subject && c.operation === operation) ?? null;

export function whoSigns(roles: readonly string[], signedIn: boolean | null): string {
  const who = `${roles.join(' or ')} can sign this.`;
  if (signedIn === null) return `${who} Not known whether one is signed in.`;
  return signedIn ? `${who} One is signed in now.` : `${who} None is signed in now.`;
}

export const after = (happened: string, next: string, told: string | null): string[] => [
  happened,
  next,
  told ? `The customer is told: ${told}` : 'Not known what the customer is told.',
];

/** A form that has not been sent asks once before the page is left. Drafts lie on the server only. */
export class Unsent {
  private dirty = false;
  private asked = false;
  typed(): void {
    this.dirty = true;
    this.asked = false;
  }
  saved(): void {
    this.dirty = false;
  }
  mayLeave(): boolean {
    if (!this.dirty || this.asked) return true;
    this.asked = true;
    return false;
  }
}

export const GRACE = 30 * 60_000;
/** An older portal asks to load the new one; after 30 min it changes nothing. */
export function versionState(mine: string, offered: string | null, since: number | null, now: number) {
  if (offered === null || offered === mine) return 'current';
  return now - (since ?? now) >= GRACE ? 'refuses' : 'asks';
}

const DAY = 86_400_000;
/** From 180 days before it staff are warned of the end of the security corrections (QLT-064). */
export function supportNotice(until: string, now: number): string | null {
  const end = Date.parse(`${until}T00:00:00Z`);
  // A day that cannot be read is no promise.
  if (!/^\d{4}-\d{2}-\d{2}$/.test(until) || Number.isNaN(end))
    return 'This release names no day until which it gets security corrections.';
  if (now >= end + DAY) return `This release gets no security corrections since ${until}. Install the next one now.`;
  if (now < end - 180 * DAY) return null;
  return `This release gets security corrections until ${until}. Plan the next one.`;
}

export const BULK = 50;
export const bulkAllowed = (named: boolean, rows: number): boolean => named && rows >= 1 && rows <= BULK;

/** Whether the module wants a signature: by the class of the card, or by its declaration where none is named. */
export function needsSignature(op: string, cls: string | undefined): boolean {
  if (cls !== undefined) return cls !== 'S0';
  return operationOf(op)?.approval !== 'NONE';
}

export type { Input, Reason } from '@wallet/portal-kit/engine/inputs';
export { filled, reasonFault, ruleFault } from '@wallet/portal-kit/engine/inputs';
export const inputsOf = inputsFor(operationOf, wire);
