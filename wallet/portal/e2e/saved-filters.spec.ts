// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** A set of filters is saved and opened again without the mouse. */
import { expect, test } from '@playwright/test';
import { roles, world } from '../operations/test/standin';
import { signIn, standIn, URL, visit } from './operations';

// Verifies: OPS-110.
test('filters are saved under a name and opened from the find box by keyboard alone', async ({ page }) => {
  const state = world([...roles().values()].flatMap((set) => [...set]));
  const sent = () => state.seen.filter((call) => call.op === 'ops.PutFilter').map((call) => JSON.parse(call.body));
  const kept = { filterId: '0190a0a0-0000-7000-8000-000000000001', name: 'open-batches', page: 'OP-45' };
  state.answers.set('settlement.ListBatches', {});
  state.answers.set('ops.ListFilters', {});
  state.answers.set('ops.PutFilter', { filter: { ...kept, codes: ['state:SETTLEMENT_BATCH_STATE_OPEN'] } });
  await standIn(page, state);
  await page.goto(URL);
  await signIn(page);
  await visit(page, '/settlement/batches');
  const name = page.getByRole('textbox', { name: 'Name of these filters' });
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  // Without a filter there is nothing to save.
  await expect(name).toHaveCount(0);
  await visit(page, '/settlement/batches?state=SETTLEMENT_BATCH_STATE_OPEN');
  await name.focus();
  // A number that could be one of a person stays in the browser.
  await page.keyboard.type('call 0911 22');
  await page.keyboard.press('Enter');
  await expect(page.getByText('at most 3 figures in a row')).toBeVisible();
  expect(sent()).toEqual([]);
  await page.keyboard.press('Control+a');
  await page.keyboard.type('open batches');
  await page.keyboard.press('Enter');
  await expect(page.getByText('Saved. "Find" opens it.')).toBeVisible();
  expect(sent()).toEqual([{ name: 'open-batches', page: 'OP-45', codes: ['state:SETTLEMENT_BATCH_STATE_OPEN'] }]);
  await visit(page, '/');
  await page.keyboard.press('Control+k');
  await page.keyboard.type('open-batches');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(`${URL}/settlement/batches?state=SETTLEMENT_BATCH_STATE_OPEN`);
  // The queue itself has the same field.
  await visit(page, '/work?state=OPS_ITEM_STATE_NEW');
  await expect(name).toBeVisible();
});
