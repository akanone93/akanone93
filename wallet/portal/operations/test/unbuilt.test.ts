// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { PUBLIC_PAGES } from '../../public/src/route';
import { DESCRIPTIONS } from '../src/engine';
import { PAGES } from '../src/pages.gen';
import { UNBUILT } from './unbuilt';

/** Lowered with the list; never raised. */
const MOST = 72;

// Verifies: PRT-001.
test('every card has a page or stands in the list of those not built, which only gets shorter', () => {
  const built = [...DESCRIPTIONS.map((d) => d.id), ...PUBLIC_PAGES];
  expect([...built, ...UNBUILT].sort()).toEqual(PAGES.map((p) => p.id).sort());
  expect(UNBUILT.length).toBeLessThanOrEqual(MOST);
});
