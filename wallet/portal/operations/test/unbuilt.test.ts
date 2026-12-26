// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { DESCRIPTIONS } from '../src/engine';
import { PAGES } from '../src/pages.gen';
import { UNBUILT } from './unbuilt';

/** Lowered with the list; never raised. */
const MOST = 147;

// Verifies: PRT-001.
test('every card has a page or stands in the list of those not built, which only gets shorter', () => {
  const built = DESCRIPTIONS.map((d) => d.id);
  expect([...built, ...UNBUILT].sort()).toEqual(PAGES.map((p) => p.id).sort());
  expect(UNBUILT.length).toBeLessThanOrEqual(MOST);
});
