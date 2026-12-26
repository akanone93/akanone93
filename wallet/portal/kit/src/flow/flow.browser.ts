// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('flow');

// Verifies: UIX-003.
test('flow: held money is hatched and the day is told in words', async ({ page }) => {
  await openSample(page, 'flow');
  await expect(page.getByRole('list', { name: 'Road of the money' }).locator('.hatch')).toHaveCount(1);
  await expect(page.getByRole('img', { name: /08:00 Opening, done; 17:00 Cut-off, next. Now 14:30/ })).toBeVisible();
  await page.getByRole('button', { name: 'Let the network answer' }).click();
  await expect(page.getByText('Arrived')).toBeVisible();
});
