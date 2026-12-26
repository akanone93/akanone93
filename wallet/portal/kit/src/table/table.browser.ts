// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('table');

// Verifies: UIX-003.
test('table: 10,000 rows draw only what is near the screen, and jumps leave no empty frame', async ({ page }) => {
  await openSample(page, 'table');
  const rows = page.locator('tbody tr:not([aria-hidden])');
  expect(await rows.count()).toBeLessThan(200);
  await expect(page.locator('table')).toHaveAttribute('aria-rowcount', '10001');
  for (let i = 1; i <= 5; i += 1) {
    await page.evaluate((part) => scrollTo(0, (document.documentElement.scrollHeight - innerHeight) * part), i / 5);
    await expect
      .poll(() =>
        page.evaluate(() => !document.elementFromPoint(innerWidth / 2, innerHeight / 2)?.closest('tr[aria-hidden]')),
      )
      .toBe(true);
  }
  await expect(rows.last()).toContainText('M109999');
  await page.getByRole('button', { name: 'Amount' }).click();
  await expect(page.locator('th[aria-sort="descending"]')).toHaveCount(1);
  await page.getByRole('button', { name: 'Close Assets' }).click();
  await expect(page.getByText('Banks')).toHaveCount(0);
});
