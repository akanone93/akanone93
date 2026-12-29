// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { describe, expect, test } from 'bun:test';
import { type Answer, Once, type Send } from './once';

const DONE: Answer = { ok: true, text: 'Done' };
const quick = { patience: 20, pauses: [1] };

function server(answers: (Answer | Error | 'never')[]) {
  const calls: { body: string; key: string }[] = [];
  const send: Send<string> = (body, key) => {
    const answer = answers[calls.length] ?? DONE;
    calls.push({ body, key });
    if (answer === 'never') return new Promise(() => {});
    return answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer);
  };
  return { calls, send };
}

function watched(once: Once<string>): string[] {
  const steps: string[] = [];
  once.subscribe(() => steps.push(once.now().step));
  return steps;
}

describe('one intention', () => {
  // Verifies: UIX-035.
  // Example: UIX-035/a.
  test('three presses send one request', async () => {
    const { calls, send } = server([]);
    const once = new Once(() => send, quick);
    const answers = await Promise.all([once.start('give back'), once.start('give back'), once.start('give back')]);
    expect(calls).toHaveLength(1);
    expect(answers).toEqual([DONE, null, null]);
    expect(once.now()).toEqual({ step: 'answered', answer: DONE });
  });

  // Verifies: UIX-035, UIX-036.
  test.each([
    ['a broken connection', new Error('gone')],
    ['no answer in time', 'never' as const],
  ])('%s is not known, and the same request is repeated with the same key', async (_, fault) => {
    const { calls, send } = server([fault, fault]);
    const once = new Once(() => send, quick);
    const steps = watched(once);
    expect(await once.start('x')).toEqual(DONE);
    expect(steps).toEqual(['sending', 'unknown', 'answered']);
    expect(calls).toHaveLength(3);
    expect(new Set(calls.map((c) => `${c.body} ${c.key}`)).size).toBe(1);
    expect(calls[0]?.key).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  });

  // Verifies: UIX-035.
  test('nothing else is sent and nothing is forgotten while the answer is not known', async () => {
    const { calls, send } = server([new Error('gone')]);
    const once = new Once(() => send, { patience: 20, pauses: [60_000] });
    const first = once.start('x');
    await Bun.sleep(1);
    expect(once.now().step).toBe('unknown');
    expect(await once.start('y')).toBeNull();
    once.clear();
    expect(once.now().step).toBe('unknown');
    once.hurry();
    expect(await first).toEqual(DONE);
    expect(calls.map((c) => c.body)).toEqual(['x', 'x']);
  });

  // Verifies: UIX-035.
  test('a refusal is an answer; the next intention has a key of its own', async () => {
    const no: Answer = { ok: false, text: 'No' };
    const { calls, send } = server([no]);
    const once = new Once(() => send, quick);
    expect(await once.start('x')).toEqual(no);
    expect(await once.start('x')).toEqual(DONE);
    expect(calls[0]?.key).not.toBe(calls[1]?.key);
  });
});
