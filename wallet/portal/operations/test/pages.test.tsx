// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { Client, newSessionKey, operationOf } from '../src/client';
import { cardOf, DESCRIPTIONS, load, MOST_REQUESTS, visibleReads } from '../src/engine';
import { may, PORTAL_PAGES } from '../src/guard';
import type { Part } from '../src/parts';
import { PageView } from '../src/view-page';
import { fieldsOf, fits } from '../src/wire';
import { answerOf, OPENED_BY, roles, standIn } from './standin';

const key = await newSessionKey();
const BUILT = [
  'own-work.md',
  'people.md',
  'money.md',
  'risk.md',
  'service.md',
  'partners.md',
  'products.md',
  'control.md',
  'setup.md',
  'system.md',
  'access.md',
];

// Verifies: PRT-001, PRT-011.
test('every card of the built files has a page, and a page calls only what its card names', () => {
  const ids = PORTAL_PAGES.filter((c) => BUILT.includes(c.file)).map((c) => c.id);
  expect(DESCRIPTIONS.map((d) => d.id).sort()).toEqual(ids.sort());
  for (const description of DESCRIPTIONS) {
    const named = new Set(cardOf(description.id)?.calls.map((c) => c.op));
    const called = [...description.reads, ...description.acts].map((x) => x.op);
    expect(
      called.filter((op) => !named.has(op)),
      description.id,
    ).toEqual([]);
    expect(description.reads.length).toBeLessThanOrEqual(MOST_REQUESTS);
  }
});

// Verifies: PRT-070. Example: PRT-070/a.
test('for every role every page opens and every operation answers only as the tables say', async () => {
  const all = [...new Set(PORTAL_PAGES.flatMap((card) => card.calls.map((c) => c.op)))];
  const found = roles();
  expect(found.size).toBeGreaterThan(8);
  for (const [role, rights] of found) {
    const client = new Client(key, standIn(rights, 't'));
    client.signedIn('t');
    for (const description of DESCRIPTIONS) {
      const card = cardOf(description.id);
      const states: Part[] = [];
      await load(client, description, rights, {}, (_, state) => states.push(state));
      if (card && !may(card, rights)) expect(states, `${role} ${description.id}`).toEqual([]);
    }
    for (const op of all) {
      const allowed = [...(OPENED_BY.get(op) ?? [])].some((right) => rights.has(right));
      const answer = await client.call(op, {}, crypto.randomUUID());
      if (!allowed) expect(answer.kind, `${role} ${op}`).toBe('refused');
    }
  }
}, 120_000);

// Verifies: PRT-046.
test('the answers of the modules are read by the strict reader', () => {
  const unread = DESCRIPTIONS.flatMap((d) => d.reads.map((r) => r.op)).filter((op) => {
    const answer = answerOf(op);
    return answer !== undefined && !fits(operationOf(op)?.output ?? '', answer);
  });
  expect(unread).toEqual([]);
});

test('a stolen token with no browser key of its session is refused', async () => {
  const client = new Client(key, standIn(new Set(['wallet.ops.daily']), 'mine'));
  client.signedIn('other');
  expect((await client.call('ops.GetDay', {})).kind).toBe('refused');
});

// Verifies: PRT-012, PRT-013, PRT-014, PRT-030.
test('text of a customer is drawn as text, and a lost connection disables every action', () => {
  const description = DESCRIPTIONS.find((d) => d.id === 'OP-13');
  if (!description) throw new Error('OP-13');
  const hostile = '<img src=x onerror=alert(1)>';
  const part: Part = { state: 'ready', value: { items: [{ maskedName: hostile }] }, at: '2026-12-26T10:00:00Z' };
  const html = renderToStaticMarkup(
    <PageView
      title="Applications"
      description={{ ...description, acts: [{ label: 'Go', op: 'ops.TakeNext' }] }}
      rights={new Set(['wallet.ops.queue.work'])}
      parts={new Map([['Applications', part]])}
      online={false}
      onAct={() => {}}
    />,
  );
  expect(html).not.toContain('<img');
  expect(html).toContain('&lt;img');
  expect(html).toContain('disabled=""');
});

// Verifies: PRT-021.
test('every column of a list is a member of its rows', () => {
  const wrong = DESCRIPTIONS.flatMap((d) => {
    const read = d.reads[0];
    if (cardOf(d.id)?.layout !== 'List' || !read) return [];
    const fields = fieldsOf(operationOf(read.op)?.output ?? '') ?? new Map();
    const rows = [...fields.values()].find((f) => f.repeated)?.type ?? '';
    return d.columns.filter((column) => !fieldsOf(rows)?.has(column)).map((column) => `${d.id} ${column}`);
  });
  expect(wrong).toEqual([]);
});

// Verifies: PRT-011.
test('opening a page sends only complete requests, and starts nothing that a person has to decide', async () => {
  const started = new Set<string>();
  const asked = new Set<string>();
  const incomplete: string[] = [];
  const all = new Set([...roles().values()].flatMap((rights) => [...rights]));
  for (const card of PORTAL_PAGES) {
    const description = DESCRIPTIONS.find((d) => d.id === card.id);
    if (!description) continue;
    const client = new Client(key, async (path, { body }) => {
      const [, service = '', method = ''] = path.split('/');
      const op = `${service.replace(/^wallet\.v1\.|Service$/g, '').toLowerCase()}.${method}`;
      const operation = operationOf(op);
      const needed = [...(fieldsOf(operation?.input ?? '') ?? [])].filter(
        ([, f]) => !f.optional && !f.repeated && f.type !== 'bool',
      );
      asked.add(op);
      const sent = JSON.parse(body);
      if (needed.some(([name]) => sent[name] === undefined)) incomplete.push(`${card.id} ${op}`);
      if (operation?.effect !== 'READS') started.add(op);
      return new Response('{}');
    });
    for (const prefix of ['pty', 'mov', 'acc', 'rec', 'cfg']) {
      await load(client, description, all, { id: `${prefix}_01m8qedc00e008000000000001` }, () => {});
    }
    await load(client, description, all, { id: '00000000-0000-4000-8000-000000000001' }, () => {});
  }
  expect(incomplete).toEqual([]);
  expect(asked.size).toBeGreaterThan(100);
  // What is recorded or changed needs a press; the client would refuse it without the key of an intention.
  const changes = DESCRIPTIONS.flatMap((d) => d.reads.filter((r) => operationOf(r.op)?.effect !== 'READS'));
  expect(changes.map((read) => read.op)).toEqual(['ops.GetCustomerSection']);
  expect([...started].sort()).toEqual([]);
});

// Verifies: PRT-011.
test('a part that the address does not name is found in the others, chosen or said, never asked for blindly', async () => {
  const description = DESCRIPTIONS.find((d) => d.id === 'OP-29');
  if (!description) throw new Error('OP-29');
  const rights = new Set(['wallet.market.view']);
  const partner = 'ptn_01m8qedc00e008000000000001';
  const app = (n: number) => ({ miniAppId: `mna_01m8qedc00e00800000000000${n}`, kind: 'MARKET_MINI_APP_KIND_WEB' });
  const versions = async (apps: object[], params: Record<string, string>) => {
    const asked: string[] = [];
    let part: Part = { state: 'loading' };
    const client = new Client(key, async (path, { body }) => {
      if (path.endsWith('/ListVersions')) asked.push(JSON.parse(body).miniAppId);
      const value = path.endsWith('/GetPartner') ? { partner: { partnerId: partner, miniApps: apps } } : {};
      return new Response(JSON.stringify(value));
    });
    await load(client, description, rights, params, (name, state) => {
      if (name === 'List Versions') part = state;
    });
    return { asked, part: part as Part };
  };
  expect((await versions([app(1)], { id: partner })).asked).toEqual([app(1).miniAppId]);
  const several = await versions([app(1), app(2)], { id: partner });
  expect(several.asked).toEqual([]);
  const choices = [{ miniAppId: app(1).miniAppId }, { miniAppId: app(2).miniAppId }];
  expect(several.part).toMatchObject({ state: 'empty', why: 'unnamed', choices });
  expect((await versions([app(1), app(2)], { id: partner, miniAppId: app(2).miniAppId })).asked).toEqual([
    app(2).miniAppId,
  ]);
  const none = await versions([], { id: partner });
  expect(none.part).toMatchObject({ why: 'unnamed', choices: [], typed: [{ name: 'miniAppId' }] });
});

// Verifies: PRT-012.
test('every part that a role sees gets a state, whatever the address names', async () => {
  const waiting: string[] = [];
  for (const [role, rights] of roles()) {
    const client = new Client(key, standIn(rights, 't'));
    for (const description of DESCRIPTIONS) {
      const arrived = new Set<string>();
      const params = { id: 'pty_01m8qedc00e008000000000001' };
      await load(client, description, rights, params, (name) => arrived.add(name));
      const card = cardOf(description.id);
      if (!card || !may(card, rights)) continue;
      const missing = visibleReads(description, rights).filter((read) => !arrived.has(read.part));
      waiting.push(...missing.map((read) => `${role} ${description.id} ${read.op}`));
    }
  }
  expect(waiting).toEqual([]);
});
