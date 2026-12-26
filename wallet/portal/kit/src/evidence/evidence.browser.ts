// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('evidence');

// Verifies: UIX-016, UIX-044.
test('evidence: a figure opens its records, a document carries the watermark, stopping needs a reason', async ({
  page,
}) => {
  await openSample(page, 'evidence');
  const log = page.locator('[data-sample="log"]');
  await expect(page.locator('[data-part="watermark"]')).toContainText('S-1042 14:10');
  await page.getByRole('button', { name: 'ETB 10.00' }).click();
  await expect(page.getByText('All wallets.')).toBeVisible();
  await page.getByRole('button', { name: /Open the records/ }).click();
  await expect(log).toHaveText('open');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Stop', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Stop now' })).toBeDisabled();
  await page.getByRole('combobox').click();
  await page.getByRole('option', { name: 'Wrong payments' }).click();
  await page.getByRole('button', { name: 'Stop now' }).click();
  await expect(log).toHaveText('stop Wrong payments');
});
