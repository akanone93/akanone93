// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Without `company.salary.view` a salary file shows no line, name or account (PRT-530). */
import type { Record_, Value } from '@wallet/portal-kit/engine/wire';

const SHOWN = new Set(['fileId', 'kind', 'number', 'total', 'executeOn', 'state', 'orderId']);
const SALARIES = 'BUSINESS_FILE_KIND_SALARIES';

const isRecord = (value: Value): value is Record_ =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

const holds = (value: Value): boolean =>
  value === SALARIES || (typeof value === 'object' && value !== null && Object.values(value).some(holds));

function cut(value: Value): Value {
  if (Array.isArray(value)) return value.map(cut);
  if (!isRecord(value)) return value;
  if (value.kind === SALARIES) return Object.fromEntries(Object.entries(value).filter(([name]) => SHOWN.has(name)));
  return Object.fromEntries(Object.entries(value).map(([name, member]) => [name, cut(member)]));
}

/** What a server answers beyond the right is dropped before it is kept or drawn. */
export function redacted(value: Record_, rights: ReadonlySet<string>): Record_ {
  if (rights.has('company.salary.view') || !holds(value)) return value;
  const lines = Object.entries(value).filter(([name]) => name !== 'lines');
  return cut(Object.fromEntries(lines)) as Record_;
}
