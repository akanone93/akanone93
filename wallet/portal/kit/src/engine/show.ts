// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Values of an answer as a page shows them: money with its currency, long lists cut and said so. */

import { moneyText } from '../money/format';
import type { Record_, Value } from './wire';
import { wordsOf } from './words';

/** No part draws more entries than this at once (PRT-542). */
export const MOST_SHOWN = 200;

/** The text of an amount; null where the value is no amount. An unknown currency is not known. */
export function amountOf(value: Value): string | null {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return null;
  const { currencyCode, minorUnits, ...more } = value;
  if (typeof currencyCode !== 'string' || Object.keys(more).length > 0) return null;
  return moneyText({ currency: currencyCode, minor: String(minorUnits ?? '0') }) ?? 'Not known';
}

/** The text of one cell. */
/** A state or kind of the interface is said in words; every other text stays as it is. */
export const readable = (text: string): string =>
  /^[A-Z][A-Z0-9]*(_[A-Z0-9]+){2,}$/.test(text) ? wordsOf(text) : text;

export function cellOf(value: Value | undefined): string {
  if (value === undefined || value === null) return 'Not known';
  const amount = amountOf(value);
  if (amount !== null) return amount;
  if (Array.isArray(value)) return value.map(cellOf).join(', ').slice(0, 300);
  if (typeof value === 'object') return Object.values(value).map(cellOf).join(' · ').slice(0, 300);
  return readable(String(value)).slice(0, 300);
}

/** An open change of this action that a page holds, which stands in place of the action (PRT-042). */
export function openChangeOf(values: readonly Record_[], op: string): string | null {
  const changes = values.flatMap((value) => [value.change, ...(Array.isArray(value.changes) ? value.changes : [])]);
  for (const change of changes) {
    if (typeof change !== 'object' || change === null || Array.isArray(change)) continue;
    const { operation, state, preparedAt, askedAt, signerRoleCodes: roles } = change;
    if (operation !== op || typeof state !== 'string' || !/_(WAITING|OPEN|PREPARED|PENDING)$/.test(state)) continue;
    const at = preparedAt ?? askedAt;
    const who = Array.isArray(roles) && roles.length > 0 ? ` ${roles.join(' or ')} can sign it.` : '';
    return `A change for this waits since ${typeof at === 'string' ? at : 'an unknown time'}.${who}`;
  }
  return null;
}
