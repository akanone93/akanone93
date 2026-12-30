// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('work');

// Verifies: UIX-040.
test('work: a revealed value leaves the page after its time', async ({ page }) => {
  await openSample(page, 'work');
  expect(await page.content()).not.toContain('91 000 4471');
  await page.getByRole('button', { name: 'Show Phone number' }).click();
  await page.getByRole('button', { name: 'Phone call' }).click();
  await expect(page.locator('[data-part="revealed"]')).toHaveText('+251 91 000 4471');
  await expect(page.locator('[data-part="revealed"]')).toHaveCount(0, { timeout: 4000 });
  expect(await page.content()).not.toContain('91 000 4471');
});

// Verifies: UIX-041, UIX-042, UIX-043, UIX-037.
test('work: a session that ends takes the case from every tab; texts stay texts', async ({ page, context }) => {
  await openSample(page, 'work');
  const other = await context.newPage();
  await openSample(other, 'work');
  const list = page.getByRole('list', { name: 'Changes waiting' });
  await expect(list).toContainText('<img src=x onerror=alert(1)> https://example.invalid');
  await expect(list.locator('img, a')).toHaveCount(0);
  await expect(list.getByRole('button')).toHaveText(['Open']);
  await page.getByRole('button', { name: 'Show Phone number' }).click();
  await page.getByRole('button', { name: 'Phone call' }).click();
  await page.getByRole('button', { name: 'End the session' }).click();
  for (const tab of [page, other]) {
    await expect(tab.locator('[data-part="ended"]')).toBeVisible({ timeout: 1000 });
    await expect(tab.locator('[data-sample="case"]')).toHaveCount(0);
  }
  expect(
    await page.evaluate(() => JSON.stringify([localStorage, sessionStorage, document.title, location.href])),
  ).not.toMatch(/4471|ETB/);
});

// Verifies: UIX-034, UIX-038, UIX-039, UIX-046.
test('work: dock only for one signature, refusals with reason, no amount given away, rows stay', async ({ page }) => {
  await openSample(page, 'work');
  await expect(page.locator('[data-sample="S1"] [data-row="per_payment"]')).toBeVisible();
  await expect(page.locator('[data-sample="S1"]').getByRole('button', { name: 'Sign with your key' })).toBeEnabled();
  await expect(page.locator('[data-sample="S2"]').getByRole('button')).toHaveText(['Look and sign']);
  await expect(page.getByRole('button', { name: 'Pay out at once' })).toBeDisabled();
  await expect(page.getByText('Safe mode: only payments inside.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Close the books' })).toHaveCount(0);
  await page.getByLabel(/Enter the amount again/).fill('1,200.00');
  await page.getByRole('button', { name: 'Compare' }).click();
  await expect(page.getByText('Not equal, one try left')).toBeVisible();
  expect(await page.content()).not.toContain('12,000.00');
  await page.getByRole('button', { name: 'Twelve arrive' }).click();
  await expect(page.getByRole('button', { name: '12 new' })).toBeVisible();
  await expect(page.locator('tbody tr').first()).toHaveAttribute('data-row', 'r3');
  await page.getByRole('button', { name: '12 new' }).click();
  await expect(page.locator('tbody tr').first()).toHaveAttribute('data-row', 'r15');
});
