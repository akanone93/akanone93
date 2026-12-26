// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('frame');

// Verifies: UIX-052.
test('frame: the box offers only what the person may do, and acts only on Enter', async ({ page }) => {
  const sent: string[] = [];
  await openSample(page, 'frame');
  page.on('request', (r) => sent.push(r.url()));
  const log = page.locator('[data-sample="log"]');
  await page.keyboard.press('Control+k');
  const box = page.getByRole('combobox', { name: 'Find or do' });
  await expect(page.getByRole('option')).toHaveText([/Today/]);
  await box.fill('+2519');
  await box.press('Enter');
  await expect(log).toHaveText('');
  await box.fill('+251910004471');
  await expect(log).toHaveText('');
  await box.press('Enter');
  await expect(log).toHaveText('find Phone number');
  expect(sent).toEqual([]);
});
