// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

// The fixed part of the client; errors-gen writes the codes below it.

/** An amount in smallest units, a whole number as text; `Number()` would lose digits. */
export interface WalletMoney {
  currency_code: string;
  minor_units: string;
}

/** A count, an amount, text (an instant in UTC or the name of a field) or several names. */
export type WalletErrorValue = number | string | WalletMoney | readonly string[];

/**
 * What the caller has to do. `after` gives whole seconds. `read_state` means that money may have
 * moved: read the state of this movement and do not repeat.
 */
export type WalletAdvice =
  | { retry: 'no' }
  | { retry: 'after'; retry_after: number }
  | { retry: 'new_intention' }
  | { retry: 'read_state'; movement_id: string; record_id?: never }
  | { retry: 'read_state'; record_id: string; movement_id?: never };

/** A failure as a program answers it. */
export type WalletError = WalletAdvice & {
  /** null for a code that this release does not know. */
  code: WalletErrorCode | null;
  /** The code as it was received. */
  code_text: string;
  reason: string;
  message_key: string;
  message_args: Record<string, WalletErrorValue>;
  next_step?: string;
  trace_id: string;
};

export interface WalletErrorEntry {
  module: string;
  reason: string;
  /** English text for staff pages; null where the documents give none. */
  fallback: string | null;
}

type Fields = Record<string, unknown>;

const MAX_COUNT = 4294967295;

function isFields(value: unknown): value is Fields {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isCount(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= MAX_COUNT;
}

function isMoney(value: unknown): value is WalletMoney {
  if (!isFields(value) || Object.keys(value).length !== 2) return false;
  const { currency_code: currency, minor_units: units } = value;
  if (typeof currency !== 'string' || !/^[A-Z]{3}$/.test(currency)) return false;
  if (typeof units !== 'string' || !/^(0|-?[1-9][0-9]{0,18})$/.test(units)) return false;
  return BigInt.asIntN(64, BigInt(units)) === BigInt(units);
}

function isNames(value: unknown): value is readonly string[] {
  const isName = (name: unknown) => typeof name === 'string' && /^[a-z][a-z0-9_.]{0,49}$/.test(name);
  return Array.isArray(value) && value.length <= 20 && value.every(isName);
}

function isValue(value: unknown): value is WalletErrorValue {
  return typeof value === 'string' || isCount(value) || isMoney(value) || isNames(value);
}

function readAdvice(fields: Fields): WalletAdvice | null {
  const { retry, retry_after: after, movement_id: movement, record_id: record } = fields;
  const named = movement !== undefined || record !== undefined;
  if (retry === 'after') {
    return isCount(after) && !named ? { retry, retry_after: after } : null;
  }
  if (retry === 'read_state') {
    if (after !== undefined) return null;
    if (record === undefined) {
      const known = typeof movement === 'string' && /^mov_[0-7][0-9a-hjkmnp-tv-z]{25}$/.test(movement);
      return known ? { retry, movement_id: movement } : null;
    }
    const form = /^(?!mov_)[a-z]{3}_[0-7][0-9a-hjkmnp-tv-z]{25}$/;
    const known = movement === undefined && typeof record === 'string' && form.test(record);
    return known ? { retry, record_id: record } : null;
  }
  if (after !== undefined || named) return null;
  return retry === 'no' || retry === 'new_intention' ? { retry } : null;
}

/** Whether this release knows the code. */
export function isWalletErrorCode(code: string): code is WalletErrorCode {
  return (walletErrors as ReadonlyMap<string, WalletErrorEntry>).has(code);
}

/**
 * Reads an answer. Fields that this release does not know are left out. Returns null if a known
 * field is missing or malformed or if the advice does not fit its field; then the outcome is
 * unknown.
 */
export function readWalletError(answer: unknown): WalletError | null {
  if (!isFields(answer)) return null;
  const { code, reason, message_key, message_args, next_step, trace_id } = answer;
  const advice = readAdvice(answer);
  if (advice === null || !isFields(message_args)) return null;
  if (typeof code !== 'string' || !/^WLT-[0-9]{4}$/.test(code)) return null;
  if (typeof reason !== 'string' || typeof message_key !== 'string') return null;
  if (typeof trace_id !== 'string') return null;
  if (next_step !== undefined && typeof next_step !== 'string') return null;
  const values: [string, WalletErrorValue][] = [];
  for (const [name, value] of Object.entries(message_args)) {
    if (!isValue(value)) return null;
    values.push([name, value]);
  }
  return {
    code: isWalletErrorCode(code) ? code : null,
    code_text: code,
    reason,
    message_key,
    message_args: Object.fromEntries(values),
    ...advice,
    ...(next_step === undefined ? {} : { next_step }),
    trace_id,
  };
}

/** The answer as it stands on the wire. */
export function writeWalletError(error: WalletError): Record<string, unknown> {
  const { code: _known, code_text, ...fields } = error;
  return { code: code_text, ...fields };
}
