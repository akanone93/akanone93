// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import vectors from '../../../proofs/vectors/staff.json';
import { base64url, challengeOf } from '../../kit/src/sign/digest';
import { directOffer, type Members, offerOf, sha256, statementOf } from '../src/statement';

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
  expect(await directOffer('ops.DecideItem', { itemId: 'a' }, 0)).toBeNull();
});
