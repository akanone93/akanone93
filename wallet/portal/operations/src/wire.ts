// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Reads an answer strictly against the generated tables: an unknown field, an unknown state or another
 * form makes the whole answer void. A part that believed half an answer would show what nobody said.
 */
import { ENUMS, MESSAGES } from './client.gen';
import type { Field } from './model';

export type Value = string | number | boolean | null | Value[] | { [name: string]: Value };
export type Record_ = { [name: string]: Value };

const WELL_KNOWN = new Set(['google.protobuf.Timestamp', 'google.protobuf.Duration']);

/**
 * The own permissions of the caller, for display only (STF-020). The interface description gets this
 * member; until the tables are made from it, the reader knows it from here.
 */
const ADDED: Readonly<Record<string, string>> = {
  StaffServiceFinishSignInResponse: 'rights string r code',
  StaffServiceRenewTokenResponse: 'rights string r code',
};

export function fieldsOf(message: string): ReadonlyMap<string, Field> | null {
  const made = MESSAGES[message];
  const more = ADDED[message];
  const row =
    made !== undefined && more && !made.split('|').some((f) => f.startsWith('rights ')) ? `${made}|${more}` : made;
  if (row === undefined) return null;
  return new Map(
    row
      .split('|')
      .filter((part) => part !== '')
      .map((part) => {
        const [name = '', type = '', marks = '-', ...rule] = part.split(' ');
        return [name, { type, repeated: marks === 'r', optional: marks === 'o', rule: rule.join(' ') }];
      }),
  );
}

export const statesOf = (name: string): readonly string[] => ENUMS[name]?.split(' ') ?? [];

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

function mapFits(type: string, value: unknown): boolean {
  const inner = type.match(/^map<string,\s*([\w.]+)>$/)?.[1];
  if (inner === undefined) return false;
  return isObject(value) && Object.values(value).every((member) => oneFits(inner, member));
}

function oneFits(type: string, value: unknown): boolean {
  if (type === 'string' || type === 'bytes' || WELL_KNOWN.has(type)) return typeof value === 'string';
  if (type === 'bool') return typeof value === 'boolean';
  if (/^u?int32$/.test(type)) return Number.isSafeInteger(value);
  if (/^u?int64$/.test(type)) return typeof value === 'string' && /^-?\d{1,20}$/.test(value);
  if (type.startsWith('map<')) return mapFits(type, value);
  if (ENUMS[type] !== undefined) {
    return typeof value === 'string' && !value.endsWith('_UNSPECIFIED') && statesOf(type).includes(value);
  }
  return fits(type, value);
}

/** Whether a value is exactly of this message. A field that is left out has its default. */
export function fits(message: string, value: unknown): value is Record_ {
  const fields = fieldsOf(message);
  if (!fields || !isObject(value)) return false;
  return Object.entries(value).every(([name, member]) => {
    const field = fields.get(name);
    if (!field) return false;
    if (!field.repeated) return oneFits(field.type, member);
    return Array.isArray(member) && member.every((item) => oneFits(field.type, item));
  });
}
