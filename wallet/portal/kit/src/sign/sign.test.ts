// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { type Content, read, write } from './canonical';
import { base64url, challengeOf, digestOf, fingerprint, fromBase64url } from './digest';
import { differing, type Forms, isInstant, type Offer, type Readable, readOffer } from './statement';
import vector from './vector.json';

type Row = { name: string; expect: string; text?: string };
const shared: Row[] = JSON.parse(
  readFileSync(join(import.meta.dir, '../../../../proofs/vectors/canonical.json'), 'utf8'),
);

const forms: Forms = {
  'config.Activate': {
    title: 'Limits',
    subject: { member: 'subject', words: { level_1: 'level 1' } },
    lines: [{ label: 'Per payment', type: 'money', was: 'now.per_payment', will: 'new.per_payment' }],
  },
};
const members = (extra: Record<string, string | string[]> = {}): Record<string, string | string[]> => ({
  currency: 'ETB',
  'new.per_payment': '500000000',
  'now.per_payment': '5000000',
  subject: 'level_1',
  ...extra,
});
const signed = {
  kind: 'policy',
  op: 'config.Activate',
  ref: 'cfg_01jv0000000000000000000000:4',
  effect: 'loosens',
  not_before: '2027-01-04T21:00:00.000Z',
  expires: '2027-01-08T09:20:00.000Z',
};

async function offer(content: Record<string, string | string[]>, change: Record<string, string> = {}): Promise<Offer> {
  const text = write(new Map(Object.entries(content)));
  const statement = new Map(Object.entries({ ...signed, digest: await digestOf(text), ...change }));
  for (const [name, value] of statement) if (value === '') statement.delete(name);
  return { statement: write(statement), content: text };
}

async function readable(of: Offer, by = forms): Promise<Readable> {
  const reading = await readOffer(of, by);
  if (!reading.ok) throw new Error(reading.why);
  return reading;
}

describe('canonical form', () => {
  // Verifies: UIX-031.
  test('reads exactly what the library of the server reads', () => {
    const texts = shared.filter((row) => row.text !== undefined && !row.name.endsWith('bytes'));
    expect(texts.length).toBeGreaterThan(40);
    for (const { name, text = '', expect: wanted } of texts) {
      expect(read(text, 256) !== null, name).toBe(wanted === 'ok');
    }
    for (const row of shared.filter((r) => /^25[67] bytes/.test(r.name))) {
      expect(read(row.text ?? '', 256) !== null, row.name).toBe(row.expect === 'ok');
    }
  });

  // Verifies: UIX-031.
  test('a member with the name of an inner part of the language is an ordinary member', () => {
    expect(read('{"__proto__":"a","constructor":"b"}')?.get('__proto__')).toBe('a');
  });
});

describe('digest', () => {
  // Verifies: UIX-030.
  test('digest, short form and challenge equal the vector made elsewhere', async () => {
    expect(await digestOf(vector.content)).toBe(vector.digest);
    expect(fingerprint(vector.digest)).toEqual(vector.fingerprint);
    const nonce = fromBase64url(vector.nonce);
    expect(nonce).toHaveLength(32);
    expect(base64url(await challengeOf(nonce ?? new Uint8Array(), vector.statement))).toBe(vector.challenge);
  });

  // Verifies: UIX-030.
  test.each(['', 'AAAA', `${vector.digest}=`, `${vector.digest.slice(0, -1)}+`, `${vector.digest.slice(0, -1)}N`])(
    '%p is no digest',
    (text) => {
      expect(fingerprint(text)).toBeNull();
    },
  );

  // Verifies: UIX-033.
  test('a challenge needs a nonce of 32 bytes', () => {
    expect(challengeOf(new Uint8Array(31), 'x')).rejects.toThrow(RangeError);
  });
});

describe('reading an offer', () => {
  // Verifies: UIX-031.
  // Example: UIX-031/a.
  test('title and values come from the content, whatever text came with it', async () => {
    const reading = await readable({ statement: vector.statement, content: vector.content });
    expect(reading.title).toBe('Limits, level 1');
    expect(reading.changes).toEqual([
      {
        label: 'Per payment',
        note: undefined,
        was: { type: 'money', money: { minor: '5000000', currency: 'ETB' } },
        will: { type: 'money', money: { minor: '500000000', currency: 'ETB' } },
      },
    ]);
    expect(await readOffer(await offer(members({ title: 'Small correction' })), forms)).toMatchObject({
      ok: false,
      why: 'unknown',
    });
    expect(await readOffer(await offer(members({ subject: 'Small correction' })), forms)).toMatchObject({
      why: 'unknown',
    });
  });

  // Verifies: UIX-030, UIX-031.
  test('one changed byte of the content does not fit the digest', async () => {
    const good = await offer(members());
    const bad = { ...good, content: good.content.replace('"500000000"', '"600000000"') };
    expect(await readOffer(bad, forms)).toMatchObject({ ok: false, why: 'digest' });
  });

  // Verifies: UIX-030.
  test.each([
    ['a member that no line shows', members({ fee: '0' }), {}, 'unknown'],
    ['a line without any value', { currency: 'ETB', subject: 'level_1' }, {}, 'unknown'],
    ['an amount that is no whole number', members({ 'new.per_payment': '5e6' }), {}, 'unknown'],
    ['an amount with a leading zero', members({ 'new.per_payment': '05' }), {}, 'unknown'],
    ['an amount in no currency', members({ currency: 'XXY' }), {}, 'unknown'],
    ['a list in place of an amount', members({ 'new.per_payment': ['1', '2'] }), {}, 'unknown'],
    ['no subject', { currency: 'ETB', 'now.per_payment': '1' }, {}, 'unknown'],
    ['an operation without a form', members(), { op: 'config.Other' }, 'unknown'],
    ['an operation named like an inner part', members(), { op: 'constructor' }, 'unknown'],
    ['another reference than the statement', members({ ref: 'cfg_other' }), {}, 'contradicts'],
    ['another effect than the statement', members({ effect: 'tightens' }), {}, 'contradicts'],
    ['a foreign kind', members(), { kind: 'gift' }, 'form'],
    ['a foreign effect', members(), { effect: 'harmless' }, 'form'],
    ['a foreign member', members(), { title: 'Small correction' }, 'form'],
    ['no time of its end', members(), { expires: '' }, 'form'],
    ['a day that does not exist', members(), { expires: '2027-02-30T00:00:00.000Z' }, 'form'],
    ['an amount without its currency', members(), { amount: '5' }, 'form'],
  ] as const)('is refused with %s', async (_, content, change, why) => {
    expect(await readOffer(await offer(content as never, change), forms)).toMatchObject({ ok: false, why });
  });

  // Verifies: UIX-030.
  test('equal values are counted, new and removed ones are changes', async () => {
    const many: Forms = {
      'config.Activate': {
        title: 'Limits',
        lines: ['a', 'b', 'c'].map((n) => ({ label: n, type: 'count' as const, was: `now.${n}`, will: `new.${n}` })),
      },
    };
    const reading = await readable(await offer({ 'now.a': '1', 'new.a': '1', 'new.b': '2', 'now.c': '3' }), many);
    expect(reading.same).toBe(1);
    expect(reading.changes.map((c) => [c.label, c.was !== null, c.will !== null])).toEqual([
      ['b', false, true],
      ['c', true, false],
    ]);
  });

  // Verifies: UIX-032.
  test('names the lines that differ between two contents', async () => {
    const before = await readable(await offer(members()));
    const after = await readable(await offer(members({ 'new.per_payment': '7000000' })));
    expect(differing(before, after)).toEqual(['Per payment']);
    expect(differing(before, before)).toEqual([]);
  });

  test.each([
    ['2027-01-04T21:00:00.000Z', true],
    ['2027-01-04T21:00:00Z', false],
    ['2027-01-04T24:00:00.000Z', false],
    ['2027-01-04T21:00:00.000+03:00', false],
  ])('instant %p: %p', (text, good) => {
    expect(isInstant(text)).toBe(good);
  });
});

test('writing and reading again gives the same content', () => {
  const content: Content = new Map<string, string | string[]>([
    ['～', '1'],
    ['😀', ['a', 'a']],
    ['a', '\u0000"\\\n'],
  ]);
  expect(read(write(content))).toEqual(new Map([...content].sort(([a], [b]) => (a === 'a' ? -1 : b === 'a' ? 1 : 0))));
});
