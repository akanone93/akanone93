// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('money');

// Verifies: UIX-010, UIX-011, UIX-014.
test('money: light only for proof, held money hatched, a short figure opens the exact one', async ({ page }) => {
  await openSample(page, 'money');
  await expect(page.locator('[data-sample="proven"] .flare')).toHaveCount(1);
  await expect(page.locator('[data-sample="broken"] .flare')).toHaveCount(0);
  await expect(page.locator('[data-sample="stale"] .flare')).toHaveCount(0);
  const hatched = page.locator('[data-sample="balance"] [data-part="hatched"]');
  await expect(hatched).toHaveCSS('background-image', /repeating-linear-gradient/);
  await page.getByRole('button', { name: 'ETB 1.87bn' }).click();
  await expect(page.getByText('ETB 1,870,441,200.55')).toBeVisible();
});
