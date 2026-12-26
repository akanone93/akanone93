// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The rows of a change, computed from the signed content itself and from nothing else. */
import { moneyText } from '../money/format';
import { type Content, read } from './canonical';
import { digestOf } from './digest';

export type Row = { name: string; before: string | null; after: string; changed: boolean };
export type Signable = { statement: string; content: Content; digest: string; effect: string };

const text = (value: string | readonly string[] | undefined): string | null =>
  value === undefined ? null : typeof value === 'string' ? value : value.join(', ');

/** Reads statement and content; null if either is not canonical or the digest is not that of the content. */
export async function signable(statement: string, content: string): Promise<Signable | null> {
  const said = read(statement);
  const found = read(content);
  const digest = text(said?.get('digest'));
  const effect = text(said?.get('effect'));
  if (!found || !digest || !effect || digest !== (await digestOf(content))) return null;
  return { statement, content: found, digest, effect };
}

/** A member `now.x` is the value of today, `new.x` the value asked for; every other member is shown as it is. */
export function rows(content: Content, amounts: readonly string[]): Row[] {
  const currency = text(content.get('currency')) ?? '';
  const shown = (name: string, key: string): string | null => {
    const value = text(content.get(key));
    if (value === null || !amounts.includes(name)) return value;
    return /^-?\d+$/.test(value) ? (moneyText({ minor: value, currency }) ?? value) : value;
  };
  const names = new Set([...content.keys()].map((key) => key.replace(/^(now|new)\./, '')));
  return [...names].map((name) => {
    if (!content.has(`new.${name}`) && !content.has(`now.${name}`)) {
      return { name, before: null, after: shown(name, name) ?? '', changed: true };
    }
    const before = shown(name, `now.${name}`);
    const after = shown(name, `new.${name}`);
    return { name, before, after: after ?? '', changed: before !== after };
  });
}

/** Names of the members whose value differs between two contents. */
export function differing(a: string, b: string): string[] {
  const [x, y] = [read(a), read(b)];
  if (!x || !y) return [];
  const names = new Set([...x.keys(), ...y.keys()]);
  return [...names].filter((name) => text(x.get(name)) !== text(y.get(name)));
}
