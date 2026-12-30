// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Which page an address is, who may open it, what the navigation shows and what an ID opens. */
import type { Card } from './model';

export type Rights = ReadonlySet<string>;
export type Match = { card: Card; params: Record<string, string> };
export type Entry = { group: string; label: string; page: string; tabs: readonly [string, string][] };
export type Opening =
  | { kind: 'page'; match: Match }
  /** Says the right and nothing of the record. `probe` is read so that the module refuses and records it. */
  | { kind: 'refused'; need: readonly string[]; probe: string | null }
  | { kind: 'nothing' };

/** Whether the rights open the page. Nothing that is unknown opens anything. */
export function may(card: Card, rights: Rights | null): boolean {
  if (card.who === 'nobody') return true;
  if (rights === null) return false;
  if (card.who === 'signedIn') return true;
  if (card.rights.length === 0) return false;
  return card.all ? card.rights.every((r) => rights.has(r)) : card.rights.some((r) => rights.has(r));
}

function fit(pattern: string, parts: readonly string[]): Record<string, string> | null {
  const wanted = pattern.split('/');
  if (wanted.length !== parts.length) return null;
  const params: Record<string, string> = {};
  for (const [i, want] of wanted.entries()) {
    const part = parts[i] ?? '';
    if (want.startsWith(':') && /^[\w-]{1,80}$/.test(part)) params[want.slice(1)] = part;
    else if (want !== part) return null;
  }
  return params;
}

/** The page of an address; a written word wins over a parameter. */
export function match(path: string, pages: readonly Card[]): Match | null {
  const parts = path.split(/[?#]/)[0]?.split('/') ?? [];
  let best: (Match & { loose: number }) | null = null;
  for (const card of pages) {
    for (const address of card.addresses) {
      const params = fit(address, parts);
      if (!params) continue;
      const loose = Object.keys(params).length;
      if (!best || loose < best.loose) best = { card, params, loose };
    }
  }
  return best && { card: best.card, params: best.params };
}

export function entry(group: string, label: string, page: string, tabs: string = ''): Entry {
  const pairs = tabs === '' ? [] : tabs.split(';');
  return {
    group,
    label,
    page,
    tabs: pairs.map((t) => [t.slice(t.lastIndexOf(' ') + 1), t.slice(0, t.lastIndexOf(' '))]),
  };
}

export type Site = {
  pages: readonly Card[];
  navigation: readonly Entry[];
  /** The page that an ID with this prefix opens; an ID that is not listed stays plain text. */
  opensId: Readonly<Record<string, string>>;
  /**
   * Records whose ID says nothing of their kind: a record with all of these fields opens the page, whose
   * address takes the values in this order.
   */
  opensRecord?: readonly { has: readonly string[]; page: string }[];
};

const PART = /^[\w-]{1,64}$/;

/** The addresses of one portal. */
export function guardOf({ pages, navigation: entries, opensId, opensRecord = [] }: Site) {
  function open(path: string, rights: Rights | null): Opening {
    const found = match(path, pages);
    if (!found) return { kind: 'nothing' };
    if (may(found.card, rights)) return { kind: 'page', match: found };
    const probe = found.card.calls.find((call) => /\.(Get|List)/.test(call.op))?.op ?? null;
    return { kind: 'refused', need: found.card.rights, probe };
  }

  /** The entries and tabs that the person can open; an entry with nothing to open is not shown. */
  function navigation(rights: Rights | null): Entry[] {
    const opens = (id: string) => pages.some((card) => card.id === id && may(card, rights));
    return entries.flatMap((item) => {
      const tabs = item.tabs.filter(([id]) => opens(id));
      const page = opens(item.page) ? item.page : tabs[0]?.[0];
      return page ? [{ ...item, page, tabs }] : [];
    });
  }

  function addressOf(id: string, rights: Rights | null): string | null {
    const [, prefix = ''] = id.match(/^([a-z]{3})_[0-9a-z]{26}$/) ?? [];
    const card = pages.find((page) => page.id === opensId[prefix]);
    const address = card?.addresses.find((a) => a.includes(':'));
    if (!card || !address || !may(card, rights)) return null;
    return address.replace(/:\w+/, id).replace(/\/:\w+/g, '');
  }

  /** The page of a record that is known by its fields. */
  function addressOfRecord(record: Readonly<Record<string, unknown>>, rights: Rights | null): string | null {
    const found = opensRecord.find(({ has }) => has.every((name) => record[name] !== undefined));
    const card = pages.find((page) => page.id === found?.page);
    let address = card?.addresses.find((a) => a.includes(':'));
    if (!found || !card || !address || !may(card, rights)) return null;
    for (const name of found.has) {
      if (!address.includes(':')) break;
      const value = String(record[name]);
      if (!PART.test(value)) return null;
      address = address.replace(/:\w+/, value);
    }
    return address;
  }

  /** The first address of a page without a part that has to be chosen. */
  const addressOfPage = (id: string): string =>
    pages.find((page) => page.id === id)?.addresses.find((a) => !a.includes(':')) ?? '/';

  return { open, navigation, addressOf, addressOfRecord, addressOfPage, match: (path: string) => match(path, pages) };
}
