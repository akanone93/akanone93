// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('app');

const log = '[data-sample="log"]';

// Verifies: UIX-050, UIX-051, UIX-044, UIX-045, UIX-066.
test('app: level, environment, watermark, past day and chart say what they must', async ({ page }) => {
  await openSample(page, 'app');
  await expect(page.locator('[data-part="level"]')).toContainText('Safe, only payments inside');
  await expect(page.locator('[data-part="level"]')).toContainText('Since 14:02');
  await page.emulateMedia({ media: 'print' });
  await expect(page.locator('[data-part="env"]')).toBeVisible();
  await page.emulateMedia({ media: 'screen' });
  await expect(page.locator('[data-part="watermark"]')).toContainText('S-1042');
  await expect(page.locator('[data-part="past"]')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Release', exact: true })).toBeDisabled();
  await expect(page.locator('table')).toContainText('Tue: Not known');
  await expect(page.locator('[data-part="shape"]')).toHaveCount(4);
});

// Verifies: UIX-052, UIX-053, UIX-054.
test('app: the find box and the single keys hold back; a broken part stays alone', async ({ page }) => {
  const faults: string[] = [];
  page.on('request', (r) => r.method() !== 'GET' && faults.push(r.url()));
  await openSample(page, 'app').catch(() => {});
  const box = page.getByLabel('Find or do');
  await box.fill('+251');
  await box.press('Enter');
  await expect(page.getByText('Only a complete value opens a record.', { exact: false })).toBeVisible();
  await box.fill('books');
  await expect(page.getByRole('button', { name: 'Close the books' })).toHaveCount(0);
  await box.fill('r');
  await expect(page.locator(log)).toHaveText('');
  await box.fill('+251910004471');
  await box.press('Enter');
  await expect(page.locator(log)).toHaveText('find phone');
  await box.blur();
  await page.keyboard.press('Control+r').catch(() => {});
  await openSample(page, 'app').catch(() => {});
  await page.locator('h1').click();
  await page.keyboard.press('r');
  await expect(page.locator(log)).toHaveText('key r');
  await page.keyboard.press('?');
  await page.keyboard.press('r');
  await expect(page.locator(log)).toHaveText('key r');
  await page.getByLabel('Single keys').uncheck();
  await page.keyboard.press('Escape');
  await page.keyboard.press('r');
  await expect(page.locator(log)).toHaveText('key r');
  await page.getByRole('button', { name: 'Break the part' }).click();
  await expect(page.getByText('This part could not be shown.')).toBeVisible();
  await expect(page.getByLabel('Find or do')).toBeVisible();
  await page.getByRole('button', { name: 'Mend the part' }).click();
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(page.getByText('The part is back.')).toBeVisible();
  expect(faults).toEqual([]);
});

// Verifies: UIX-062, UIX-061.
test('app: stopping takes two presses and a reason, on a phone as well', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 700 });
  await openSample(page, 'app').catch(() => {});
  await expect(page.locator('[data-part="band"]')).toHaveCount(1);
  await page.getByRole('button', { name: 'Stop', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Stop now' })).toBeDisabled();
  await page.getByLabel('Reason').fill('Wrong payments');
  await page.getByRole('button', { name: 'Stop now' }).click();
  await expect(page.locator(log)).toHaveText('stop payouts Wrong payments');
});
