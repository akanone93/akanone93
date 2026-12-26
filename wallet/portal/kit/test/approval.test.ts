// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { Desk, GAP, type Ports, type Sent } from '../src/phone/approval';
import type { PhoneState } from '../src/phone/PhoneSheet';

function setup(answers: Sent[] = [{ kind: 'done', words: 'Paid' }]) {
  const world = { state: 'open' as PhoneState, digest: 'd1', current: true, now: 1_000, asked: 0, keys: 0 };
  const sent: string[] = [];
  const cancelled: string[] = [];
  const ports: Ports = {
    prepare: async () => {
      const id = `apr_${++world.asked}`;
      return { id, digest: 'd1', amount: 'ETB 12,000.00', receiver: 'R', account: '1234', until: 100_000 };
    },
    look: async () => ({ state: world.state, digest: world.digest }),
    cancel: async (id) => void cancelled.push(id),
    send: async (_id, key) => {
      sent.push(key);
      return answers.shift() ?? { kind: 'unknown' };
    },
    current: () => world.current,
    newKey: () => `key${++world.keys}`,
    now: () => world.now,
  };
  return { world, sent, cancelled, ports, desk: new Desk(() => undefined) };
}

// Verifies: PRT-520, PRT-526.
// Example: PRT-524/a.
test('a yes sends once, however often it is seen, and only the answer of the module says what happened', async () => {
  const { world, sent, ports, desk } = setup();
  await desk.ask(ports);
  world.state = 'granted';
  await Promise.all([desk.poll(), desk.poll()]);
  await desk.poll();
  await desk.again();
  expect(sent).toEqual(['key1']);
  expect(desk.view).toMatchObject({ state: 'used', answer: 'Paid' });
});

// Verifies: PRT-526.
// Example: PRT-526/a.
test('a lost answer stays unknown and is asked again with the same key', async () => {
  const { world, sent, ports, desk } = setup([{ kind: 'unknown' }, { kind: 'done', words: 'Approved' }]);
  await desk.ask(ports);
  world.state = 'granted';
  await desk.poll();
  expect(desk.view).toMatchObject({ state: 'used', answer: null });
  await desk.ask(ports);
  expect(desk.view.note).toBe('busy');
  await desk.again();
  expect(sent).toEqual(['key1', 'key1']);
  expect(desk.view.answer).toBe('Approved');
});

// Verifies: PRT-525.
// Example: PRT-525/a.
test('a yes that is seen after a gap or after the end of the question sends nothing', async () => {
  for (const later of [GAP + 1, 200_000]) {
    const { world, sent, ports, desk } = setup();
    await desk.ask(ports);
    world.state = 'granted';
    world.now += later;
    await desk.poll();
    expect(sent).toEqual([]);
    expect(desk.view.note).toBe('not-sent');
  }
});

// Verifies: PRT-521.
test('content that changes withdraws the question, and a second one is never open', async () => {
  const { world, sent, cancelled, ports, desk } = setup();
  await desk.ask(ports);
  await desk.ask(ports);
  expect(desk.view.note).toBe('busy');
  expect(world.asked).toBe(1);
  world.state = 'granted';
  world.digest = 'd2';
  await desk.poll();
  expect(desk.view).toMatchObject({ state: 'cancelled', note: 'changed' });
  expect(cancelled).toEqual(['apr_1']);
  expect(sent).toEqual([]);
});

// Verifies: PRT-512.
// Example: PRT-512/a.
test('after a change of organisation or the end of the session a yes sends nothing', async () => {
  for (const end of ['other', 'ended'] as const) {
    const { world, sent, cancelled, ports, desk } = setup();
    await desk.ask(ports);
    world.state = 'granted';
    if (end === 'other') world.current = false;
    else await desk.drop();
    await desk.poll();
    await desk.again();
    expect(sent).toEqual([]);
    expect(cancelled).toEqual(['apr_1']);
  }
});

// Verifies: PRT-523.
// Example: PRT-523/a.
test('no new question comes by itself, and after three expired ones the help is offered', async () => {
  const { world, ports, desk } = setup();
  for (let i = 0; i < 3; i += 1) {
    await desk.ask(ports);
    world.state = 'expired';
    await desk.poll();
    await desk.poll();
  }
  expect(world.asked).toBe(3);
  await desk.ask(ports);
  expect(world.asked).toBe(3);
  expect(desk.view.note).toBe('help');
});

// Verifies: PRT-521.
test('a question that arrives after the sheet was closed is withdrawn', async () => {
  const { cancelled, ports, desk } = setup();
  const asking = desk.ask(ports);
  await desk.cancel();
  await asking;
  expect(cancelled).toEqual(['apr_1']);
  expect(desk.view.state).toBe('cancelled');
});
