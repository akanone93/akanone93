// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * A stand-in for the modules: answers from their cases.json, checks the pass, and refuses by the
 * permission tables. It proves the portal against the tables, not the modules themselves.
 */
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import type { Transport } from '../src/client';

const WALLET = resolve(import.meta.dir, '../../..');
const json = (path: string) => JSON.parse(readFileSync(join(WALLET, path), 'utf8'));
const found = (pattern: string) => [...new Bun.Glob(pattern).scanSync({ cwd: WALLET })].sort();

/** Operation to the permissions that open it. */
export const OPENED_BY = new Map<string, Set<string>>();
for (const file of found('registers/rights/*.json')) {
  for (const permission of json(file).permissions) {
    for (const op of permission.operations) {
      OPENED_BY.set(op, (OPENED_BY.get(op) ?? new Set()).add(permission.name));
    }
  }
}

const FOLDER: Record<string, string> = {
  account: 'accounts',
  agent: 'agents',
  card: 'cards',
  config: 'configuration',
  connector: 'connectors',
  insight: 'insights',
  market: 'marketplace',
  message: 'messages',
  ops: 'operations',
  party: 'parties',
  report: 'reporting',
  wallet: 'wallets',
};

export function answerOf(op: string): unknown {
  const [module = '', name] = op.split('.');
  const path = `backend/modules/${FOLDER[module] ?? module}/cases.json`;
  const file = found(path).length > 0 ? json(path) : [];
  // One module keeps shared objects beside its cases.
  const cases = Array.isArray(file) ? file : file.cases;
  return cases.find((c: { operation: string; answer?: unknown }) => c.operation === name && c.answer)?.answer;
}

/** The delivered roles of operations.md §14. */
export function roles(): Map<string, Set<string>> {
  const text = readFileSync(join(WALLET, 'docs/modules/operations.md'), 'utf8');
  const table = text.split('## 14. Delivered roles')[1]?.split('\n## ')[0] ?? '';
  const out = new Map<string, Set<string>>();
  for (const [, role = '', cell = ''] of table.matchAll(/^\| `(\w+)` \| (.+) \|$/gm)) {
    const rights = new Set<string>(role === 'access_admin' ? [] : ['wallet.ops.daily']);
    for (const group of cell.split(' · ')) {
      const [, module, list = ''] = group.match(/^`(\w+)`: (.+)$/) ?? [];
      if (module) for (const name of list.split(', ')) rights.add(`wallet.${module}.${name.match(/^[\w.]+/)?.[0]}`);
    }
    if (rights.has('wallet.ops.search')) rights.add('wallet.party.search');
    out.set(role, rights);
  }
  return out;
}

export function standIn(rights: ReadonlySet<string>, token: string, seen: string[] = []): Transport {
  return async (_path, init) => {
    const pass = JSON.parse(init.headers['wallet-pass'] ?? '{}');
    const op: string = pass.op;
    seen.push(op);
    const refuse = (code: string) =>
      new Response(JSON.stringify({ code: 'permission_denied', message: code }), { status: 403 });
    if (pass.token !== token || !pass.sig) return refuse('WLT-0003');
    if (![...(OPENED_BY.get(op) ?? [])].some((right) => rights.has(right))) return refuse('WLT-0005');
    return new Response(JSON.stringify(answerOf(op) ?? {}));
  };
}
