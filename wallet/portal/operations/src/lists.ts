// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Blocks of 50, the place that is kept, and the counts of the navigation. */
import { operationOf } from './client';
import { BLOCK } from './parts';
import { fieldsOf, type Record_, statesOf } from './wire';

const fields = (op: string) => fieldsOf(operationOf(op)?.input ?? '') ?? new Map();

/** The request of one block; the filters are those of the address, with codes only. */
export function blockOf(op: string, chosen: Readonly<Record<string, string>>, token?: string): Record_ {
  const request: Record_ = {};
  for (const [name, field] of fields(op)) {
    if (name === 'pageSize') request[name] = BLOCK;
    else if (token && /^(cursor|pageToken)$/.test(name)) request[name] = token;
    else if (chosen[name] && statesOf(field.type).includes(chosen[name])) request[name] = chosen[name];
  }
  return request;
}

export function blockRead(value: Record_): { rows: Record_[]; next: string | null } {
  const rows = Object.values(value).find(Array.isArray) ?? [];
  const next = value.nextCursor ?? value.nextPageToken;
  return { rows: rows as Record_[], next: typeof next === 'string' && next !== '' ? next : null };
}

export type Place = { rows: Record_[]; next: string | null; scroll: number };

/** In memory only; emptied when the session ends. */
export const places = new Map<string, Place>();

export const COUNTS: Readonly<Record<string, { op: string; state: RegExp }>> = {
  Work: { op: 'ops.ListQueue', state: /_NEW$/ },
  Changes: { op: 'staff.ListChanges', state: /_WAITING$/ },
  Applications: { op: 'onboarding.ListApplications', state: /_REVIEW$/ },
  Differences: { op: 'settlement.ListExceptions', state: /_OPEN$/ },
  Risk: { op: 'risk.ListCases', state: /_OPEN$/ },
};

export function countRequest(label: string): { op: string; request: Record_ } | null {
  const count = COUNTS[label];
  if (!count) return null;
  const state = statesOf(fields(count.op).get('state')?.type ?? '').find((s) => count.state.test(s));
  return { op: count.op, request: blockOf(count.op, state ? { state } : {}) };
}

/** A count is said only where every row has been read. */
export function countRead(value: Record_): number | null {
  const { rows, next } = blockRead(value);
  return next ? null : rows.length;
}
