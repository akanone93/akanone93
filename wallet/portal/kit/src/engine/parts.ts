// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The states of a part (§2.2), and what a list reads and keeps in its address. */
import type { Outcome, Refusal } from './client';
import type { Input } from './inputs';
import type { Record_ } from './wire';

export type Part =
  | { state: 'loading' }
  | { state: 'ready'; value: Record_; at: string }
  | { state: 'empty'; why: 'nothing' | 'filtered' | 'area'; area?: string }
  /** The address does not name the record of this part; these can be chosen. */
  | { state: 'empty'; why: 'unnamed'; choices: readonly Readonly<Record<string, string>>[]; typed: readonly Input[] }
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

/** No action is possible while the connection is lost or a value is not current. That nothing is there yet is current. */
export const actionsAllowed = (online: boolean, part: Part): boolean =>
  online && (part.state === 'ready' || part.state === 'empty');

export function sentence(part: Part, creates: string, ask = 'Ask your head of unit.'): string {
  const time = (at: string | null) => (at ? at.slice(11, 19) : 'no time');
  switch (part.state) {
    case 'loading':
      return 'Reading.';
    case 'ready':
      return `As of ${time(part.at)}.`;
    case 'empty':
      if (part.why === 'unnamed') {
        if (part.choices.length > 0) return 'Choose one of these.';
        return part.typed.length > 0 ? 'Say what to show.' : 'Shown once an entry is open.';
      }
      if (part.why === 'area') return `Nothing in your area: ${part.area}.`;
      return part.why === 'filtered' ? 'Nothing with this filter.' : creates;
    case 'stale':
      return `Not known, last value ${time(part.at)}.`;
    case 'missing':
      return `This page needs the right ${part.right.join(' or ')}. ${ask}`;
    case 'failed': {
      const { text, code, at, reference } = part.refusal;
      return [text, code, at, reference].filter(Boolean).join(' · ');
    }
  }
}

export const BLOCK = 50;
/** The next block is read before the end is reached. */
export const readsNext = (seen: number, loaded: number, more: boolean): boolean => more && loaded - seen <= BLOCK / 5;

/** A name or number of a person never filters a list: it goes through the search for a customer. */
export const looksPersonal = (text: string): boolean => /(\d[\s./-]?){7,}|@/.test(text);
