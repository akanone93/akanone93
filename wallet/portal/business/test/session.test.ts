// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { newSessionKey } from '../../kit/src/engine/client';
import { openChangeOf } from '../../kit/src/engine/show';
import { Desk } from '../../kit/src/phone/approval';
import { PAGES } from '../src/pages.gen';
import { base64Text, CARRY, portsFor } from '../src/phone';
import { redacted } from '../src/salary';
import { IDLE_LIFE, rightsIn, timeOf } from '../src/session';
import { stopAll } from '../src/stop';
import { Client, marked, operationOf } from '../src/tables';
import { heard } from '../src/tabs';
import { PART, partsOf } from '../src/upload';

const sent: { path: string; body: string }[] = [];
const transport = async (path: string, init: { body: string }) => {
  sent.push({ path, body: init.body });
  return new Response('{}');
};
const client = async () => new Client(await newSessionKey(), transport);

// Verifies: PRT-520.
// Example: PRT-520/a.
test('no marked operation leaves the client of a page, whatever the request', async () => {
  const c = await client();
  const ops = PAGES.flatMap((p) => p.calls.map((x) => x.op)).filter((op) => operationOf(op) && marked(op));
  expect(ops).toContain('business.DecideApproval');
  expect(ops).toContain('movement.Submit');
  sent.length = 0;
  for (const op of new Set(ops)) {
    const answer = await c.call(op, {}, 'key');
    expect(answer.kind === 'refused' && answer.refusal.code).toBe('WLT-0012');
  }
  expect(sent).toEqual([]);
  expect(CARRY).toBeNull();
});

// Verifies: PRT-550.
// Example: PRT-550/a.
test('a private key does not leave the browser, as text or as bytes', async () => {
  const c = await client();
  // Put together here: the text is a header without a key, and no file should look as if it held one.
  const MARK = ['PRIVATE', 'KEY'].join(' ');
  const pem = `-----BEGIN EC ${MARK}-----\nAAAA\n-----END EC ${MARK}-----`;
  const jwk = `{"kty":"EC","d":"${'a'.repeat(43)}"}`;
  sent.length = 0;
  for (const key of [pem, jwk, base64Text(pem)]) {
    const request = { part: { position: 0, content: key } };
    const answer = await c.call('business.UploadFile', request, 'key');
    expect(answer.kind === 'refused' && answer.refusal.text).toContain('Replace this key');
  }
  expect(sent).toEqual([]);
});

// Verifies: PRT-510, PRT-511.
test('rights come from the active relations of this person to this company alone', () => {
  const relation = { fromRef: 'pty_1', toRef: 'biz_1', state: 'PARTY_RELATION_STATE_ACTIVE' };
  const rights = rightsIn(
    [
      { ...relation, kind: 'PARTY_RELATION_KIND_BUSINESS_USER_OF', rights: ['company.files.view'] },
      { ...relation, toRef: 'biz_2', rights: ['company.manage'] },
      { ...relation, fromRef: 'pty_9', rights: ['company.manage'] },
      { ...relation, state: 'PARTY_RELATION_STATE_ENDED', rights: ['company.manage'] },
    ],
    'pty_1',
    'biz_1',
  );
  expect([...rights].sort()).toEqual(['company.files.view', 'company.user']);
});

// Verifies: PRT-512, PRT-514.
test('another company or an ended session stops a tab, and idle time ends it with 2 min of notice', () => {
  expect(heard({ organisation: 'biz_2', name: 'Sample Trading PLC' }, 'biz_1')).toEqual({
    kind: 'other',
    name: 'Sample Trading PLC',
  });
  expect(heard({ organisation: 'biz_1', name: 'x' }, 'biz_1')).toBeNull();
  expect(heard({ ended: true }, 'biz_1')).toEqual({ kind: 'ended' });
  for (const junk of [null, 'x', {}, { organisation: 7 }]) expect(heard(junk, 'biz_1')).toBeNull();
  expect(timeOf(0, IDLE_LIFE - 130_000)).toEqual({ ended: false, left: null });
  expect(timeOf(0, IDLE_LIFE - 60_000)).toEqual({ ended: false, left: 60 });
  expect(timeOf(0, IDLE_LIFE)).toEqual({ ended: true, left: null });
});

// Verifies: PRT-521, PRT-522.
test('the sheet shows what the module wrote, and a record that changes withdraws the question', async () => {
  const calls: string[] = [];
  const answers: Record<string, object> = {
    'identity.PrepareApproval': {
      approvalId: 'apr_1',
      content: base64Text('pay ETB 120,000.00'),
      expiresAt: new Date(Date.now() + 60_000).toISOString(),
    },
    'identity.GetApproval': { state: 'IDENTITY_APPROVAL_STATE_GRANTED' },
  };
  let record = 'one';
  const ports = portsFor({
    client: {
      call: async (op) => {
        calls.push(op);
        return { kind: 'ok', value: answers[op] as never, at: '' };
      },
    },
    op: 'business.SetRules',
    request: { amount: '12000' },
    carry: async () => {
      calls.push('carried');
      return { kind: 'done', words: 'Changed' };
    },
    record: () => record,
    current: () => true,
  });
  const desk = new Desk(() => undefined);
  await desk.ask(ports);
  expect(desk.view.written?.receiver).toBe('pay ETB 120,000.00');
  record = 'two';
  await desk.poll();
  expect(desk.view.note).toBe('changed');
  expect(calls).not.toContain('carried');
});

// Verifies: PRT-530.
// Example: PRT-530/a.
test('a salary file that the server answers in full is cut to what the right allows', () => {
  const answer = {
    file: { kind: 'BUSINESS_FILE_KIND_SALARIES', number: 212, warnings: 3, fileHash: 'h' },
    lines: [{ targetMasked: 'secret' }],
  };
  const cut = redacted(answer, new Set(['company.files.view']));
  expect(cut).toEqual({ file: { kind: 'BUSINESS_FILE_KIND_SALARIES', number: 212 } });
  expect(redacted(answer, new Set(['company.salary.view']))).toEqual(answer);
});

// Verifies: PRT-540, PRT-541.
test('a file goes as it is, in parts, with its length and digest in the first', async () => {
  const bytes = new Uint8Array(PART + 5).fill(65);
  const parts = await partsOf(bytes, 'BUSINESS_FILE_KIND_SUPPLIERS', 'text/csv');
  expect(parts.map((p) => p.position)).toEqual([0, 1]);
  expect(parts[0]?.head).toMatchObject({ sizeBytes: String(PART + 5) });
  expect(parts[1]?.head).toBeUndefined();
  expect(atob(String(parts[1]?.content))).toBe('AAAAA');
  expect(await partsOf(new Uint8Array(0), 'x', 'text/csv')).toEqual([]);
});

// Verifies: PRT-515.
test('a stop without an answer is asked again with the same key', async () => {
  const keys: string[] = [];
  let unsure = 0;
  const answer = await stopAll(
    {
      call: async (_op, _request, key) => {
        keys.push(key ?? '');
        return keys.length < 2 ? { kind: 'unknown', at: '' } : { kind: 'ok', value: { received: true }, at: '' };
      },
    },
    'biz_1',
    'k',
    () => {
      unsure += 1;
    },
  );
  expect([answer, keys, unsure]).toEqual(['stopped', ['k', 'k'], 1]);
});

// Verifies: PRT-042.
// Example: PRT-042/a.
test('an open change of the same action stands in its place', () => {
  const change = {
    operation: 'identity.UnblockAccess',
    state: 'STAFF_CHANGE_STATE_WAITING',
    preparedAt: '2026-12-26T10:00:00Z',
    signerRoleCodes: ['supervisor'],
  };
  expect(openChangeOf([{ change }], 'identity.UnblockAccess')).toContain('supervisor can sign it');
  expect(openChangeOf([{ changes: [change] }], 'identity.BlockAccess')).toBeNull();
  expect(openChangeOf([{ change: { ...change, state: 'STAFF_CHANGE_STATE_DONE' } }], change.operation)).toBeNull();
});
