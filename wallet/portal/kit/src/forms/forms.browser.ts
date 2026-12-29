// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('forms');

// Verifies: UIX-014, UIX-003.
test('forms: an amount becomes exact minor units or nothing; long text is counted; a file is checked', async ({
  page,
}) => {
  await openSample(page, 'forms');
  const amount = page.getByLabel('Amount');
  const minor = page.locator('[data-sample="minor"]');
  await amount.fill('12,000.05');
  await expect(minor).toHaveText('1200005');
  await amount.fill('1.001');
  await expect(minor).toHaveText('null');
  await expect(page.getByText('An amount in ETB has digits and at most 2 decimals.')).toBeVisible();
  await page.getByLabel('Reason').fill('far too long text');
  await expect(page.getByText('7 too many')).toBeVisible();
  await page
    .locator('input[type="file"]')
    .setInputFiles({ name: 'a.csv', mimeType: 'text/csv', buffer: Buffer.from('a') });
  await expect(page.getByText('3 lines: 1 with errors')).toBeVisible();
});
