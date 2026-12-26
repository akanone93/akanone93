// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { cardFaults, generate, load } from '../tools/pages.ts';
import { callsOf, emptyProto, readCards, readProto } from '../tools/sources.ts';

const modules = new Set(['party', 'ops']);

// Verifies: PRT-001.
test('a card without addresses and a call that no description has are faults', () => {
  const bad = readCards('x.md', '### OP-99 Nothing\n\nno address line\n', modules);
  expect(bad.faults).toEqual(['x.md: OP-99 has no line of addresses']);
  const good = readCards(
    'x.md',
    '### OP-99 A\n\n`/a` · List · `wallet.ops.view`\n\n| Reads | `party.Nothing` |\n',
    modules,
  );
  expect(cardFaults(good.cards, emptyProto())).toEqual(['OP-99: party.Nothing is in no interface description']);
  expect(cardFaults([...good.cards, ...good.cards], emptyProto())).toContain('OP-99: two cards');
});

// Verifies: PRT-001, PRT-040.
test('a call keeps the higher of its classes, and a setting is no call', () => {
  const calls = callsOf('`ops.A` (`S1`) `ops.A` (`S3`) `ops.A` `ops.searchMax` `other.B`', modules);
  expect(calls).toEqual([{ op: 'ops.A', cls: 'S3' }]);
});

// Verifies: PRT-046.
test('rules of fields come from the comments of the interface description', () => {
  const proto = emptyProto();
  readProto(proto, 'message A {\n  // Value. Type: personal.\n  string value_of = 1;\n}\n');
  expect(proto.messages.get('A')?.get('valueOf')?.rule).toBe('personal');
});

// Verifies: PRT-001, PRT-080.
test('the register is made from the cards, without a page of the console', async () => {
  const { files, faults } = generate();
  expect(faults).toEqual([]);
  for (const [name, text] of Object.entries(files)) {
    expect(await Bun.file(`${import.meta.dir}/../../operations/src/${name}`).text()).toBe(text);
  }
  const { cards } = load();
  expect(cards.filter((card) => card.file === 'console.md')).toEqual([]);
  expect(cards.length).toBeGreaterThan(100);
});
