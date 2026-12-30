// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The fields of a form from the interface description, and the fault of each. */
import type { Operation } from './model';
import type { Record_, Wire } from './wire';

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
  if (rule === 'number' || rule === 'long number') return /^\d{1,9}$/.test(value) ? null : 'This is no number.';
  if (/ date$/.test(rule)) return /^\d{4}-\d{2}-\d{2}$/.test(value) ? null : 'This is no date, such as 2026-12-31.';
  if (rule === 'currency') return /^[A-Z]{3}$/.test(value) ? null : 'Three capital letters are needed.';
  if (rule === 'code') return /^[\w.:-]{1,100}$/.test(value) ? null : 'This is no code.';
  return null;
}

export type Input = { name: string; rule: string; optional: boolean; choices: readonly string[] };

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
    request[input.name] =
      input.rule === 'yes or no' ? value === 'yes' : input.rule === 'number' ? Number(value) : value;
  }
  return { request, faults };
}

export function inputsFor(operationOf: (op: string) => Operation | null, { fieldsOf, statesOf }: Wire) {
  /** The fields that a person fills. Null where one cannot be typed: such an action is not offered to be sent. */
  function inputsOf(op: string, known: Record_): Input[] | null {
    const inputs: Input[] = [];
    for (const [name, field] of fieldsOf(operationOf(op)?.input ?? '') ?? []) {
      if (name in known) continue;
      const choices = statesOf(field.type).filter((code) => !code.endsWith('_UNSPECIFIED'));
      const number = field.type.match(/^u?int(32|64)$/)?.[1];
      if (!field.repeated && number) {
        inputs.push({ name, rule: number === '32' ? 'number' : 'long number', optional: field.optional, choices: [] });
      } else if (!field.repeated && field.type === 'bool') {
        inputs.push({ name, rule: 'yes or no', optional: field.optional, choices: ['yes', 'no'] });
      } else if (!field.repeated && (choices.length > 0 || field.type === 'string')) {
        inputs.push({ name, rule: field.rule, optional: field.optional, choices });
      } else if (!field.optional) return null;
    }
    return inputs;
  }

  return inputsOf;
}
