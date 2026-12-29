// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('proof');

// Verifies: UIX-003, UIX-012.
test('proof: every state has its word, only what can be opened is pressable', async ({ page }) => {
  await openSample(page, 'proof');
  const strip = page.getByRole('region', { name: 'Proofs of this movement' });
  await expect(strip).toContainText('Proven');
  await expect(strip).toContainText('Expected');
  await expect(strip.getByRole('button', { name: /Network/ })).toBeDisabled();
  await strip.getByRole('button', { name: /Customer/ }).click();
  await expect(page.locator('[data-sample="opened"]')).toHaveText('a');
  await expect(page.getByRole('img', { name: /Everything fits until 11:00/ })).toBeVisible();
});
