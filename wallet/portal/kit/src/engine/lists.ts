// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Filters, blocks of 50 and the place that is kept. */
import type { Operation } from './model';
import { BLOCK } from './parts';
import type { Record_, Wire } from './wire';

export type Filter = { name: string; codes: readonly string[] | null };

export function blockRead(value: Record_): { rows: Record_[]; next: string | null } {
  const rows = Object.values(value).find(Array.isArray) ?? [];
  const next = value.nextCursor ?? value.nextPageToken;
  return { rows: rows as Record_[], next: typeof next === 'string' && next !== '' ? next : null };
}

export type Place = { rows: Record_[]; next: string | null; scroll: number };

/** In memory only; emptied when the session ends. */
export const places = new Map<string, Place>();

export function listsOf(operationOf: (op: string) => Operation | null, { fieldsOf, statesOf }: Wire) {
  const fields = (op: string) => fieldsOf(operationOf(op)?.input ?? '') ?? new Map();

  /** The request of one block; the filters are those of the address, with codes only. */
  function blockOf(op: string, chosen: Readonly<Record<string, string>>, token?: string): Record_ {
    const request: Record_ = {};
    for (const [name, field] of fields(op)) {
      if (name === 'pageSize') request[name] = BLOCK;
      else if (token && /^(cursor|pageToken)$/.test(name)) request[name] = token;
      else if (chosen[name] && statesOf(field.type).includes(chosen[name])) request[name] = chosen[name];
    }
    return request;
  }

  /** Only the filters that the operation offers; those with codes may stand in the address. */
  function filtersOf(op: string): Filter[] {
    const input = operationOf(op)?.input;
    return [...(fieldsOf(input ?? '') ?? [])]
      .filter(([name, field]) => !/^(page|pageSize|pageToken|cursor)$/.test(name) && field.rule !== 'personal')
      .map(([name, field]) => {
        const codes = statesOf(field.type).filter((code) => !code.endsWith('_UNSPECIFIED'));
        return { name, codes: codes.length > 0 ? codes : null };
      });
  }

  function toAddress(op: string, chosen: Readonly<Record<string, string>>): string {
    const query = new URLSearchParams();
    for (const filter of filtersOf(op)) {
      const value = chosen[filter.name];
      if (value && filter.codes?.includes(value)) query.set(filter.name, value);
    }
    return query.toString();
  }

  function fromAddress(op: string, query: string): Record<string, string> {
    return Object.fromEntries(new URLSearchParams(toAddress(op, Object.fromEntries(new URLSearchParams(query)))));
  }

  return { blockOf, filtersOf, toAddress, fromAddress };
}
