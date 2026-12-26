// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('charts');

// Verifies: UIX-066, UIX-017.
test('charts: each says its values in a table, and money in and out differ by shape', async ({ page }) => {
  await openSample(page, 'charts');
  for (const name of ['The day', 'Payments per minute', 'Payments per day', 'Came and went']) {
    await expect(page.getByRole('table', { name })).toHaveCount(1);
  }
  await expect(page.getByRole('table', { name: 'The day' })).toContainText('minus ETB 2.00');
  await expect(page.getByRole('img', { name: /1 points outside the normal range, highest 12/ })).toBeVisible();
  await expect(page.getByText('Customer money grew by ETB 3.00')).toBeVisible();
});
