// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { DESCRIPTIONS, OWN_SCREENS } from '../src/pages/all';
import { LACKS } from '../src/pages/lacks';
import { PAGES } from '../src/pages.gen';
import { guard, operationOf, wire } from '../src/tables';
import { UNBUILT } from './unbuilt';

// Verifies: PRT-001.
test('every card of the business portal has its page, and the tables hold no other portal', () => {
  const built = [...DESCRIPTIONS.map((d) => d.id), ...OWN_SCREENS];
  expect([...built, ...UNBUILT].sort()).toEqual(PAGES.map((p) => p.id).sort());
  expect(UNBUILT).toEqual([]);
  expect(PAGES.every((p) => p.id.startsWith('BP-') && !p.id.startsWith('BP-9'))).toBe(true);
});

// Verifies: PRT-001, PRT-511.
test('a page calls only what its card names, with columns that the answer has', () => {
  const faults: string[] = [];
  for (const description of DESCRIPTIONS) {
    const card = PAGES.find((p) => p.id === description.id);
    const named = new Set(card?.calls.map((c) => c.op));
    for (const { op } of [...description.reads, ...description.acts]) {
      if (!named.has(op) || !operationOf(op)) faults.push(`${description.id}: ${op}`);
    }
    const first = description.reads[0]?.op;
    if (description.columns.length === 0 || !first) continue;
    // The rows are one of the messages that the answer holds; it has every column.
    const held = [...(wire.fieldsOf(operationOf(first)?.output ?? '') ?? [])].map(([, f]) => wire.fieldsOf(f.type));
    const rows = held.find((fields) => description.columns.every((column) => fields?.has(column)));
    if (!rows) faults.push(`${description.id}: ${description.columns.join(' ')}`);
  }
  expect(faults).toEqual([]);
});

// Verifies: PRT-001.
test('a page that says it cannot be shown calls nothing', () => {
  for (const d of DESCRIPTIONS.filter((page) => page.creates === LACKS)) expect([...d.reads, ...d.acts]).toEqual([]);
});

// Verifies: PRT-062.
test('every page without a part to choose is reached from the overview', () => {
  const entries = guard.navigation(new Set(PAGES.flatMap((p) => p.rights)));
  const inNavigation = new Set(entries.flatMap((e) => [e.page, ...e.tabs.map(([id]) => id)]));
  const open = PAGES.filter((p) => p.addresses.some((a) => !a.includes(':')));
  // The others are commands of the find box, which lists every page that opens without a choice.
  expect([...inNavigation].filter((id) => !open.some((p) => p.id === id))).toEqual([]);
});
