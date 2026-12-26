// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The states of a part (§2.2), and what a list reads and keeps in its address. */
import { type Outcome, operationOf, type Refusal } from './client';
import { fieldsOf, type Record_, statesOf } from './wire';

export type Part =
  | { state: 'loading' }
  | { state: 'ready'; value: Record_; at: string }
  | { state: 'empty'; why: 'nothing' | 'filtered' | 'area'; area?: string }
  /** The source is silent: the last value stays with its time. */
  | { state: 'stale'; value: Record_ | null; at: string | null }
  | { state: 'missing'; right: readonly string[] }
  | { state: 'failed'; refusal: Refusal };

export type Why = { filtered: boolean; area?: string };

export function partOf(before: Part, outcome: Outcome, why: Why): Part {
  if (outcome.kind === 'refused') return { state: 'failed', refusal: outcome.refusal };
  if (outcome.kind === 'unknown') return lost(before);
  const rows = Object.values(outcome.value).find(Array.isArray);
  if (Object.keys(outcome.value).length > 0 && rows?.length !== 0) {
    return { state: 'ready', value: outcome.value, at: outcome.at };
  }
  if (why.area) return { state: 'empty', why: 'area', area: why.area };
  return { state: 'empty', why: why.filtered ? 'filtered' : 'nothing' };
}

export function lost(before: Part): Part {
  if (before.state === 'ready') return { state: 'stale', value: before.value, at: before.at };
  if (before.state === 'stale') return before;
  return { state: 'stale', value: null, at: null };
}

/** No action is possible while the connection is lost or a value is not current. */
export const actionsAllowed = (online: boolean, part: Part): boolean => online && part.state === 'ready';

export function sentence(part: Part, creates: string): string {
  const time = (at: string | null) => (at ? at.slice(11, 19) : 'no time');
  switch (part.state) {
    case 'loading':
      return 'Reading.';
    case 'ready':
      return `As of ${time(part.at)}.`;
    case 'empty':
      if (part.why === 'area') return `Nothing in your area: ${part.area}.`;
      return part.why === 'filtered' ? 'Nothing with this filter.' : creates;
    case 'stale':
      return `Not known, last value ${time(part.at)}.`;
    case 'missing':
      return `This page needs the right ${part.right.join(' or ')}. Ask your head of unit.`;
    case 'failed': {
      const { text, code, at, reference } = part.refusal;
      return [text, code, at, reference].filter(Boolean).join(' · ');
    }
  }
}

export const BLOCK = 50;
/** The next block is read before the end is reached. */
export const readsNext = (seen: number, loaded: number, more: boolean): boolean => more && loaded - seen <= BLOCK / 5;

export type Filter = { name: string; codes: readonly string[] | null };

/** Only the filters that the operation offers; those with codes may stand in the address. */
export function filtersOf(op: string): Filter[] {
  const input = operationOf(op)?.input;
  return [...(fieldsOf(input ?? '') ?? [])]
    .filter(([name, field]) => !/^(page|pageSize|pageToken|cursor)$/.test(name) && field.rule !== 'personal')
    .map(([name, field]) => {
      const codes = statesOf(field.type).filter((code) => !code.endsWith('_UNSPECIFIED'));
      return { name, codes: codes.length > 0 ? codes : null };
    });
}

export function toAddress(op: string, chosen: Readonly<Record<string, string>>): string {
  const query = new URLSearchParams();
  for (const filter of filtersOf(op)) {
    const value = chosen[filter.name];
    if (value && filter.codes?.includes(value)) query.set(filter.name, value);
  }
  return query.toString();
}

export function fromAddress(op: string, query: string): Record<string, string> {
  return Object.fromEntries(new URLSearchParams(toAddress(op, Object.fromEntries(new URLSearchParams(query)))));
}

/** A name or number of a person never filters a list: it goes through the search for a customer. */
export const looksPersonal = (text: string): boolean => /(\d[\s./-]?){7,}|@/.test(text);
