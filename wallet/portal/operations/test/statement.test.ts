// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import vectors from '../../../proofs/vectors/staff.json';
import { base64url, challengeOf } from '../../kit/src/sign/digest';
import { actionOf, prepared } from '../src/prepare';
import { directOffer, formOf, type Members, offerOf, sha256, signaturesOf, statementOf } from '../src/statement';
import type { Record_ } from '../src/wire';

// Verifies: PRT-040.
test('the bytes and challenges are those of the vectors of wallet/proofs', async () => {
  const good = vectors.filter((v) => v.expect === 'ok');
  expect(good.length).toBeGreaterThan(1);
  for (const vector of good) {
    const m = JSON.parse(vector.text) as Record<string, string>;
    // The vector gives the digest, not the content: every other byte is made here.
    const { digest, not_before: notBefore, expires, ...rest } = m;
    const made = await statementOf({ ...(rest as unknown as Members), notBefore, expires }, 'x');
    const own = base64url((await sha256('x')) as Uint8Array<ArrayBuffer>);
    expect(made.replace(own, digest ?? '')).toBe(vector.text ?? '');
    const nonce = Uint8Array.from((vector.nonce_hex ?? '').match(/../g) ?? [], (h) => Number.parseInt(h, 16));
    expect(base64url(await challengeOf(nonce, vector.text ?? ''))).toBe(vector.challenge ?? '');
  }
});

// Verifies: PRT-040.
test('a content that does not fit its digest gives nothing to sign', async () => {
  const content = '{"subject":"level_1"}';
  const change = {
    kind: 'STAFF_CHANGE_KIND_ACCESS',
    op: 'staff.AssignRole',
    ref: 'r:1',
    effect: 'STAFF_CHANGE_EFFECT_LOOSENS',
    preparedAt: '2026-12-01T09:00:00.000Z',
    expiresAt: '2026-12-02T09:00:00.000Z',
    content: btoa(content),
    digest: [...(await sha256(content))].map((b) => b.toString(16).padStart(2, '0')).join(''),
  };
  expect((await offerOf(change))?.statement).toContain('"kind":"access"');
  expect(await offerOf({ ...change, content: btoa('{"subject":"level_2"}') })).toBeNull();
  expect(await offerOf({ ...change, ref: '' })).toBeNull();
});

// Verifies: PRT-040, STF-062. The same vectors as those of the doors (kit/program signed_tests.rs).
test('the form of a request is the one that every door makes of its call', async () => {
  const request = { b: true, a: { y: '2', x: 7 }, list: ['q', 'p'], checks: [{ passed: false }, { passed: true }] };
  expect(formOf(request)).toBe(
    '{"a.x":"7","a.y":"2","b":"true","checks.0.passed":"false","checks.1.passed":"true","list":["q","p"]}',
  );
  for (const empty of [{ a: '' }, { a: [] }, { a: {} }, { a: [{}] }, { 'a.b': 'c' }, { a: [{ b: 'c' }, 'd'] }])
    expect(formOf(empty as unknown as Record_)).toBeNull();
  const offer = await directOffer('wallet.LiftRestriction', { walletId: 'wal_1', note: { code: 'x' } }, 0);
  expect(offer?.content).toBe('{"note.code":"x","walletId":"wal_1"}');
  expect(offer?.statement).toContain('"kind":"stop_lift"');
  expect(await directOffer('wallet.LiftRestriction', { walletId: '' }, 0)).toBeNull();
});

// Verifies: PRT-040, OPS-031.
test('an action is prepared with its direction, its record and the whole request', () => {
  const party = 'pty_01jv000000e00800000000000a';
  const request = { partyId: party, state: 'PARTY_STATE_ACTIVE', reasonCode: 'cleared' };
  const made = prepared('party.SetStatus', request, 'cleared', 'v');
  expect(made).toMatchObject({ action: 'party.SetStatus:release', subjectId: party, reason: 'cleared', viewId: 'v' });
  expect(atob(String(made?.content))).toBe(
    `{"partyId":"${party}","reasonCode":"cleared","state":"PARTY_STATE_ACTIVE"}`,
  );
  expect(actionOf('party.SetStatus', { state: 'PARTY_STATE_RESTRICTED' })).toBe('party.SetStatus:restrict');
  expect(actionOf('agent.SetAgentStatus', { action: 'AGENT_STATUS_ACTION_SUSPEND' })).toBe(
    'agent.SetAgentStatus:suspend',
  );
  expect(actionOf('wallet.Close', {})).toBe('wallet.Close');
  expect(prepared('wallet.Close', { reasonCode: 'x' }, 'x')).toBeNull();
});

// Verifies: PRT-040, STF-033.
test('a change goes with the signature of its preparer and one that approves it', async () => {
  const content = '{"a":"b"}';
  const signed = (personId: string, origin: string) => ({
    personId,
    origin: `STAFF_SIGNATURE_ORIGIN_${origin}`,
    evidence: {
      credentialId: btoa(personId),
      nonce: 'AA==',
      authenticatorData: '+/8=',
      clientDataJson: 'AA==',
      signature: 'AA==',
    },
  });
  const change = {
    kind: 'STAFF_CHANGE_KIND_RESOLUTION',
    op: 'wallet.Close',
    ref: 'wal_1',
    effect: 'STAFF_CHANGE_EFFECT_LOOSENS',
    preparedBy: 'p',
    preparedAt: '2026-12-01T09:00:00.000Z',
    expiresAt: '2026-12-02T09:00:00.000Z',
    content: btoa(content),
    digest: [...(await sha256(content))].map((b) => b.toString(16).padStart(2, '0')).join(''),
  };
  const header = await signaturesOf({
    ...change,
    signatures: [signed('a', 'PORTAL'), signed('c', 'CONSOLE'), signed('p', 'PORTAL')],
  });
  const both = header?.split(',').map((one) => one.split(';')) ?? [];
  expect(both.map((one) => atob(one[2] ?? ''))).toEqual(['p', 'c']);
  expect(both[0]?.[3]).toBe('-_8');
  expect(await signaturesOf({ ...change, signatures: [signed('p', 'PORTAL')] })).toBeNull();
  expect(await signaturesOf(change)).toBeNull();
});
