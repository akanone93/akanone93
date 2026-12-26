// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('case');

// Verifies: UIX-053, UIX-012.
test('case: the queue moves by key, and every sign has its word', async ({ page }) => {
  await openSample(page, 'case');
  const chosen = page.locator('[role="option"][aria-selected="true"]');
  await expect(chosen).toContainText('First case');
  await page.keyboard.press('j');
  await expect(chosen).toContainText('Second case');
  await page.keyboard.press('Control+k');
  await expect(chosen).toContainText('Second case');
  await expect(page.getByText('1 more person needed')).toBeVisible();
  await expect(page.getByText('Stopped here')).toBeVisible();
  await expect(page.getByText('3 values did not change')).toBeVisible();
});
