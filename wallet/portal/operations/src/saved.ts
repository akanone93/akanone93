// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Saved filters: a name, a page and codes; the find box opens them by keyboard (OPS-110). */
import { useCallback, useEffect, useState } from 'react';
import { DESCRIPTIONS } from './engine';
import { addressOfPage, may, PORTAL_PAGES } from './guard';
import { filtersOf, toAddress } from './lists';
import type { Signed } from './session';
import type { OpsFilter } from './types.gen';

const OPENS = 'wallet.ops.daily';
/** What the module takes as a name: no run of digits that could be a number of a person. */
const NAME = /^[A-Za-z][A-Za-z0-9_.-]{0,63}$/;

export const NAME_RULE = 'Use letters and at most 3 figures in a row.';

/** The name as a code, or null where it could hold a value of a person. */
export function nameOf(text: string): string | null {
  const name = text.trim().replace(/\s+/g, '-');
  return NAME.test(name) && !/[0-9](?:[^a-z0-9]*[0-9]){3}/.test(name) ? name : null;
}

const listOf = (page: string) => DESCRIPTIONS.find((d) => d.id === page)?.reads[0]?.op ?? null;

/** Only codes that a filter of the list offers; anything else is left out. */
export function codesOf(op: string, chosen: Readonly<Record<string, string>>): string[] {
  return filtersOf(op).flatMap(({ name, codes }) => {
    const value = chosen[name];
    return value && codes?.includes(value) ? [`${name}:${value}`] : [];
  });
}

/** Where a saved filter leads, or null where the person may not open the page or no code fits. */
export function addressOfSaved(filter: OpsFilter, rights: Signed['rights']): string | null {
  const page = PORTAL_PAGES.find((p) => p.id === filter.page);
  const op = listOf(filter.page ?? '');
  if (!page || !op || !may(page, rights) || !page.addresses.some((a) => !a.includes(':'))) return null;
  const pairs = (filter.codes ?? []).map((code) => code.split(':'));
  const query = toAddress(op, Object.fromEntries(pairs.filter((p) => p.length === 2)));
  return query ? `${addressOfPage(page.id)}?${query}` : null;
}

export type Saved = {
  filters: OpsFilter[];
  /** Saves the filters of a page under a name; the answer says what is wrong, or nothing. */
  save: (page: string, name: string, chosen: Readonly<Record<string, string>>) => Promise<string | null>;
};

export function useSaved(signed: Signed | null): Saved {
  const [filters, setFilters] = useState<OpsFilter[]>([]);
  const client = signed?.client;
  const may = !!signed?.rights.has(OPENS);
  useEffect(() => {
    let current = true;
    setFilters([]);
    if (client && may)
      client.call('ops.ListFilters', {}).then((found) => {
        if (current && found.kind === 'ok') setFilters((found.value.filters ?? []) as OpsFilter[]);
      });
    return () => {
      current = false;
    };
  }, [client, may]);
  const save = useCallback<Saved['save']>(
    async (page, text, chosen) => {
      const name = nameOf(text);
      if (!name) return NAME_RULE;
      const codes = codesOf(listOf(page) ?? '', chosen);
      if (!client || !may || codes.length === 0) return 'These filters cannot be saved.';
      const found = await client.call('ops.PutFilter', { name, page, codes }, crypto.randomUUID());
      if (found.kind !== 'ok') return found.kind === 'refused' ? found.refusal.text : 'Not known yet. Send it again.';
      const kept = found.value.filter as OpsFilter;
      setFilters((all) => [...all.filter((f) => f.name !== name), kept]);
      return null;
    },
    [client, may],
  );
  return { filters, save };
}
