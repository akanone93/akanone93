// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Strict readers of answers. A member, a state, a length or a currency that is not expected refuses the
 * whole answer: a part of a document would be read as the document.
 */
import { moneyText } from '@wallet/portal-kit/money-text';

export class Unreadable extends Error {}

export type Reader<T> = (value: unknown) => T;

const fail = (): never => {
  throw new Unreadable();
};

export const text =
  (most = 200): Reader<string> =>
  (value) =>
    typeof value === 'string' && value.length <= most ? value : fail();

export const day: Reader<string> = (value) => {
  const found = text(40)(value);
  return /^\d{4}-\d{2}-\d{2}(T[\d:.]+(Z|[+-]\d{2}:\d{2}))?$/.test(found) ? found : fail();
};

export const oneOf =
  <T extends string>(words: Readonly<Record<string, T>>): Reader<T> =>
  (value) =>
    typeof value === 'string' && Object.hasOwn(words, value) ? (words[value] ?? fail()) : fail();

export const list =
  <T>(item: Reader<T>, most: number): Reader<T[]> =>
  (value) => {
    if (value === undefined) return [];
    return Array.isArray(value) && value.length <= most ? value.map(item) : fail();
  };

export const optional =
  <T>(reader: Reader<T>): Reader<T | null> =>
  (value) =>
    value === undefined ? null : reader(value);

type Shape = Record<string, Reader<unknown>>;
type Read<S extends Shape> = { [K in keyof S]: ReturnType<S[K]> };

/** An object with these members and no other. */
export const object =
  <S extends Shape>(shape: S): Reader<Read<S>> =>
  (value) => {
    if (typeof value !== 'object' || value === null || Array.isArray(value)) return fail();
    if (Object.keys(value).some((name) => !Object.hasOwn(shape, name))) return fail();
    const given = value as Record<string, unknown>;
    return Object.fromEntries(
      Object.entries(shape).map(([name, read]) => [name, read(Object.hasOwn(given, name) ? given[name] : undefined)]),
    ) as Read<S>;
  };

export type Amount = { currency: string; text: string };

/** An amount in whole minor units of a known currency. A count of zero is left out on the wire. */
export const money: Reader<Amount> = (value) => {
  const found = object({ currencyCode: text(3), minorUnits: optional(text(20)) })(value);
  const shown = moneyText({ currency: found.currencyCode, minor: found.minorUnits ?? '0' });
  return shown === null ? fail() : { currency: found.currencyCode, text: shown };
};

/** One document holds one currency. */
export function oneCurrency(...amounts: (Amount | null)[]): void {
  if (new Set(amounts.flatMap((amount) => (amount ? [amount.currency] : []))).size > 1) fail();
}

/** The answer as read, or null where any of it cannot be taken. */
export function taken<T>(reader: Reader<T>, value: unknown): T | null {
  try {
    return reader(value);
  } catch (error) {
    if (error instanceof Unreadable) return null;
    throw error;
  }
}
