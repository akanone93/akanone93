// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * A stand-in for the modules: answers from their cases.json, checks the pass, and refuses by the
 * permission tables. It proves the portal against the tables, not the modules themselves.
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { operationOf, type Transport } from '../src/client';

const WALLET = resolve(new URL('.', import.meta.url).pathname, '../../..');
const json = (path: string) => JSON.parse(readFileSync(join(WALLET, path), 'utf8'));

/** Operation to the permissions that open it. */
export const OPENED_BY = new Map<string, Set<string>>();
for (const name of readdirSync(join(WALLET, 'registers/rights'))) {
  const file = `registers/rights/${name}`;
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

/** A case names a shared object as `{"$": "name"}`. */
function resolved(value: unknown, objects: Record<string, unknown>): unknown {
  if (Array.isArray(value)) return value.map((item) => resolved(item, objects));
  if (typeof value !== 'object' || value === null) return value;
  if ('$' in value) return resolved(objects[String(value.$)], objects);
  return Object.fromEntries(Object.entries(value).map(([name, member]) => [name, resolved(member, objects)]));
}

export function answerOf(op: string): unknown {
  const [module = '', name] = op.split('.');
  const path = `backend/modules/${FOLDER[module] ?? module}/cases.json`;
  const file = existsSync(join(WALLET, path)) ? json(path) : [];
  // One module keeps shared objects beside its cases.
  const cases = Array.isArray(file) ? file : file.cases;
  const found = cases.find((c: { operation: string; answer?: unknown }) => c.operation === name && c.answer)?.answer;
  return resolved(found, file.objects ?? {});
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

const bytes = (text: string) =>
  Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0));

/** Whether the pass is signed by the key that began the session, over exactly this body. */
async function signedBy(key: string, pass: Record<string, string>, body: string): Promise<boolean> {
  const { bh, iat, nonce, op, token, sig = '' } = pass;
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(body)));
  if (pass.key !== key.replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '') || !bh) return false;
  if (btoa(String.fromCharCode(...hash)) !== btoa(String.fromCharCode(...bytes(bh)))) return false;
  const signed = token ? { bh, iat, nonce, op, token } : { bh, iat, nonce, op };
  const text = new TextEncoder().encode(`wallet pass 1\0${JSON.stringify(signed)}`);
  const curve = { name: 'ECDSA', namedCurve: 'P-256' };
  const found = await crypto.subtle.importKey('raw', bytes(key), curve, false, ['verify']);
  return crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, found, bytes(sig), text);
}

/** An answer of a module that refuses. */
export class Refuse {
  constructor(readonly code: string) {}
}

export type World = {
  rights: Set<string>;
  /** Operations that were asked, with their bodies. */
  seen: { op: string; body: string; key: string }[];
  /** Answers that replace those of the cases; `null` loses the answer. */
  answers: Map<string, unknown>;
};

export const world = (rights: Iterable<string>): World => ({
  rights: new Set(rights),
  seen: [],
  answers: new Map(),
});

const SESSION = {
  id: 'ses_01m8qedc00e008000000000001',
  personId: 'stf_01m8qedc00e008000000000001',
};

/** A stand-in with sign-in, renewal and rights that can change while a page is open. */
export function modules(state: World): Transport {
  let browser = '';
  const reply = (value: unknown, status = 200) => new Response(JSON.stringify(value), { status });
  const refuse = (code: string) => reply({ code: 'permission_denied', message: code }, 403);
  return async (_path, init) => {
    const pass = JSON.parse(init.headers['wallet-pass'] ?? '{}');
    const op: string = pass.op;
    state.seen.push({ op, body: init.body, key: init.headers['idempotency-key'] ?? '' });
    if (op === 'staff.BeginSignIn') browser = JSON.parse(init.body).browserKey;
    if (!(await signedBy(browser, pass, init.body))) return refuse('WLT-0003');
    const rights = [...state.rights];
    const later = '2030-01-01T00:00:00.000Z';
    if (op === 'staff.BeginSignIn') {
      return reply({ ceremonyId: '00000000-0000-4000-8000-000000000001', challenge: 'c2FtcGxl', expiresAt: later });
    }
    if (op === 'staff.FinishSignIn') return reply({ session: SESSION, token: 't', tokenExpiresAt: later, rights });
    if (pass.token !== 't') return refuse('WLT-0003');
    if (op === 'staff.RenewToken') return reply({ token: 't', tokenExpiresAt: later, rights });
    // An operation of staff that declares no permission is for every signed-in person.
    const everyone = op.startsWith('staff.') && operationOf(op)?.rights.length === 0;
    if (!everyone && ![...(OPENED_BY.get(op) ?? [])].some((right) => state.rights.has(right)))
      return refuse('WLT-0005');
    if (state.answers.has(op)) {
      const set = state.answers.get(op);
      // A function answers by what was asked.
      const answer = typeof set === 'function' ? set(JSON.parse(init.body)) : set;
      if (answer === null) throw new Error('lost');
      if (answer instanceof Refuse) return refuse(answer.code);
      return reply(answer);
    }
    return reply(answerOf(op) ?? {});
  };
}
