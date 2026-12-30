// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { renderToStaticMarkup } from 'react-dom/server';
import { Client, newSessionKey, operationOf } from '../src/client';
import { cardOf, DESCRIPTIONS, load, MOST_REQUESTS } from '../src/engine';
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
