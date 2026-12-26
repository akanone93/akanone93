// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('phone');

// Verifies: UIX-047, UIX-043.
test('phone: shows the written content as text, done only with the answer', async ({ page }) => {
  await openSample(page, 'phone');
  await page.getByRole('button', { name: 'Answer missing' }).click();
  await expect(page.getByRole('status')).toContainText('Not known yet');
  await expect(page.getByText('Done', { exact: true })).toHaveCount(0);
  await expect(page.locator('[data-part="written"]')).toContainText('<b>Sample</b> receiver ⟨hidden direction sign⟩');
  await expect(page.locator('[data-part="written"] b, [data-part="written"] a')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Answer there' }).click();
  await expect(page.getByRole('status')).toContainText('Done');
});

// Verifies: UIX-048, UIX-049.
test('phone: Esc on an open question withdraws it; the seconds are not announced', async ({ page }) => {
  await openSample(page, 'phone');
  await page.getByRole('button', { name: 'Hand in' }).click();
  await expect(page.locator('[data-part="left"]')).toHaveAttribute('aria-hidden', 'true');
  await expect(page.getByRole('status')).not.toContainText(/\d:\d\d/);
  await page.getByRole('button', { name: 'No message on the phone?' }).click();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(page.locator('[data-sample="cancelled"]')).toHaveText('1');
});
