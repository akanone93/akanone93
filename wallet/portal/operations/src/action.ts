// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The steps of an action by its class, its reasons, and what has to be looked at again (§2.5, §2.6). */
import { operationOf } from './client';
import { fieldsOf, type Record_, statesOf } from './wire';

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

export type Reason = { code: string; label: string; text: boolean };

/** The fault of a chosen reason, or null. */
export function reasonFault(reasons: readonly Reason[], code: string, text: string): string | null {
  const reason = reasons.find((r) => r.code === code);
  if (!reason) return 'Choose a reason.';
  if (!reason.text) return null;
  const length = [...text.trim()].length;
  if (length < 10 || length > 500) return 'Write 10 to 500 characters.';
  return /(\d[\s./-]?){7,}/.test(text) ? 'Take the telephone, card or identity number out.' : null;
}

/** The rule of a field from the interface description; the answer of the server decides. */
export function ruleFault(rule: string, value: string): string | null {
  if (value === '') return 'This field is needed.';
  if (rule === 'uuid') return /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(value) ? null : 'This is no ID.';
  if (/^[a-z]{3}_$/.test(rule)) return value.startsWith(rule) ? null : `An ID that starts with ${rule} is needed.`;
  if (rule === 'code') return /^[\w.:-]{1,100}$/.test(value) ? null : 'This is no code.';
  return null;
}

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

export const BULK = 50;
export const bulkAllowed = (named: boolean, rows: number): boolean => named && rows >= 1 && rows <= BULK;

/** Whether the module wants a signature: by the class of the card, or by its declaration where none is named. */
export function needsSignature(op: string, cls: string | undefined): boolean {
  if (cls !== undefined) return cls !== 'S0';
  return operationOf(op)?.approval !== 'NONE';
}

export type Input = { name: string; rule: string; optional: boolean; choices: readonly string[] };

/** The fields that a person fills. Null where one cannot be typed: such an action is not offered to be sent. */
export function inputsOf(op: string, known: Record_): Input[] | null {
  const inputs: Input[] = [];
  for (const [name, field] of fieldsOf(operationOf(op)?.input ?? '') ?? []) {
    if (name in known) continue;
    const choices = statesOf(field.type).filter((code) => !code.endsWith('_UNSPECIFIED'));
    if (!field.repeated && (choices.length > 0 || field.type === 'string')) {
      inputs.push({ name, rule: field.rule, optional: field.optional, choices });
    } else if (!field.optional) return null;
  }
  return inputs;
}

/** The request of the form and the fault of each field. An empty optional field is left out. */
export function filled(inputs: readonly Input[], values: Readonly<Record<string, string>>) {
  const request: Record_ = {};
  const faults: Record<string, string> = {};
  for (const input of inputs) {
    const value = values[input.name] ?? '';
    if (value === '' && input.optional) continue;
    const text = input.name === 'reason' && input.rule === 'text';
    const fault = text
      ? reasonFault([{ code: 'text', label: '', text: true }], 'text', value)
      : ruleFault(input.rule, value);
    if (fault) faults[input.name] = fault;
    request[input.name] = value;
  }
  return { request, faults };
}
