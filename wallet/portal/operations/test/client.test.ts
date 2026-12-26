// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { Once } from '../../kit/src/act/once';
import { Client, newSessionKey, passOf, type Transport } from '../src/client';
import { MESSAGES } from '../src/client.gen';
import { PAGES } from '../src/pages.gen';
import { fieldsOf, fits, statesOf } from '../src/wire';

const decode = (text: string) =>
  Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0));
const key = await newSessionKey();
const reply =
  (status: number, body: unknown): Transport =>
  async () =>
    new Response(JSON.stringify(body), { status });
const view = { viewId: '00000000-0000-4000-8000-000000000001', field: 'phone', reason: 'call' };

test('every field of the tables has a type that is read', () => {
  const known = /^(string|bytes|bool|u?int32|u?int64|google\.protobuf\.\w+|map<.+)$/;
  for (const message of Object.keys(MESSAGES)) {
    for (const [name, field] of fieldsOf(message) ?? []) {
      const ok = known.test(field.type) || field.type in MESSAGES || statesOf(field.type).length > 0;
      expect(ok, `${message}.${name}: ${field.type}`).toBe(true);
    }
  }
});

test('a pass verifies only with the session key and only for its content', async () => {
  expect(key.privateKey.extractable).toBe(false);
  await expect(crypto.subtle.exportKey('pkcs8', key.privateKey)).rejects.toThrow();
  const pass = JSON.parse(await passOf(key, 'token', 'ops.GetDay', '{}'));
  expect(Object.keys(pass)).toEqual(['bh', 'iat', 'key', 'nonce', 'op', 'sig', 'token']);
  const { bh, iat, nonce, op, token, sig } = pass;
  const bytes = new TextEncoder().encode(`wallet pass 1\0${JSON.stringify({ bh, iat, nonce, op, token })}`);
  const alg = { name: 'ECDSA', hash: 'SHA-256' };
  expect(await crypto.subtle.verify(alg, key.publicKey, decode(sig), bytes)).toBe(true);
  // A stolen token with another key makes a pass whose key is not the one that the token names.
  const thief = JSON.parse(await passOf(await newSessionKey(), 'token', 'ops.GetDay', '{}'));
  expect(thief.key).not.toBe(pass.key);
  expect(await crypto.subtle.verify(alg, key.publicKey, decode(thief.sig), bytes)).toBe(false);
});

// Verifies: PRT-046.
test('an unknown field, an unknown state and an unspecified state are refused', () => {
  const name = 'OpsServiceRevealValueResponse';
  expect(fits(name, { value: 'x' })).toBe(true);
  expect(fits(name, { value: 'x', more: 1 })).toBe(false);
  expect(fits(name, { value: 1 })).toBe(false);
  for (const reason of ['OPS_VIEW_REASON_NEW', 'OPS_VIEW_REASON_UNSPECIFIED']) {
    expect(fits('OpsServiceOpenCustomerRequest', { partyId: 'p', reason })).toBe(false);
  }
});

// Verifies: PRT-013.
test('a refusal shows the code and the catalogue text, never the words of the server', async () => {
  const client = new Client(key, reply(403, { code: 'permission_denied', message: 'WLT-0005 row 7 of Abebe' }));
  const found = await client.call('ops.RevealValue', view, crypto.randomUUID());
  expect(found.kind === 'refused' && found.refusal.code).toBe('WLT-0005');
  expect(JSON.stringify(found)).not.toContain('Abebe');
});

test('a lost or unreadable answer to a change is not known, and a change without a key is not sent', async () => {
  let sent = 0;
  const lost: Transport = async () => {
    sent += 1;
    throw new Error('gone');
  };
  const client = new Client(key, lost);
  expect((await client.call('ops.RevealValue', view, 'k')).kind).toBe('unknown');
  expect((await client.call('ops.RevealValue', view)).kind).toBe('refused');
  expect(sent).toBe(1);
  const odd = new Client(key, reply(200, { value: 'x', surprise: true }));
  expect((await odd.call('ops.RevealValue', view, 'k')).kind).toBe('unknown');
});

// Verifies: PRT-001. Example: PRT-001/a.
test('a call that the card of the page does not name does not leave the browser', async () => {
  let sent = 0;
  const client = new Client(key, async () => {
    sent += 1;
    return new Response('{}');
  });
  const card = PAGES.find((page) => page.id === 'OP-10');
  if (!card) throw new Error('OP-10');
  expect((await client.forPage(card)('party.Get', {})).kind).toBe('refused');
  expect(sent).toBe(0);
});

// Verifies: PRT-040, PRT-044.
test('a double press and a lost answer make one request with one key', async () => {
  const keys: string[] = [];
  const client = new Client(key, async (_path, init) => {
    keys.push(init.headers['idempotency-key'] ?? '');
    if (keys.length === 1) throw new Error('lost');
    return new Response('{"value":"x"}');
  });
  const once = new Once<typeof view>(
    () => async (body, id) => {
      const found = await client.call('ops.RevealValue', body, id);
      if (found.kind === 'unknown') throw new Error('not known yet');
      return { ok: found.kind === 'ok', text: found.kind };
    },
    { patience: 1000, pauses: [1] },
  );
  const first = once.start(view);
  expect(await once.start(view)).toBeNull();
  expect((await first)?.ok).toBe(true);
  expect(keys).toEqual([keys[0] ?? '', keys[0] ?? '']);
});
