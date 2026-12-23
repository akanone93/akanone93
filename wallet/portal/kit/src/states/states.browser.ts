// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('states');

// Verifies: UIX-013.
test('states: an unknown state reaches the application', async ({ page }) => {
  await openSample(page, 'states');
  await expect(page.locator('[data-sample="reports"]')).toHaveText('movement.parked');
});
