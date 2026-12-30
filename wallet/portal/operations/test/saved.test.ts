// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { PORTAL_PAGES } from '../src/guard';
import { addressOfSaved, codesOf, nameOf } from '../src/saved';

const ALL = new Set(PORTAL_PAGES.flatMap((page) => page.rights));
const NONE = new Set<string>();

test('a name that could be a number of a person is not taken', () => {
  expect(nameOf(' My open  cases ')).toBe('My-open-cases');
  expect(nameOf('team-123')).toBe('team-123');
  for (const bad of ['', '1234', 'a1234', 'a12-34', 'A1B2C3D4', 'me@example', 'größe', `a${'b'.repeat(64)}`])
    expect(nameOf(bad), bad).toBeNull();
});

test('only codes that the list offers are saved and opened again', () => {
  const op = 'settlement.ListBatches';
  const codes = codesOf(op, { state: 'SETTLEMENT_BATCH_STATE_OPEN', note: 'Abebe', kind: 'free text' });
  expect(codes).toEqual(['state:SETTLEMENT_BATCH_STATE_OPEN']);
  const filter = { filterId: 'f', name: 'new', page: 'OP-45', codes: [...codes, 'state', 'partyId:pty_1'] };
  expect(addressOfSaved(filter, ALL)).toBe('/settlement/batches?state=SETTLEMENT_BATCH_STATE_OPEN');
  // A right that is gone, a page that is gone and codes that are gone lead nowhere.
  expect(addressOfSaved(filter, NONE)).toBeNull();
  expect(addressOfSaved({ ...filter, page: 'OP-00' }, ALL)).toBeNull();
  expect(addressOfSaved({ ...filter, codes: ['state:GONE'] }, ALL)).toBeNull();
});
