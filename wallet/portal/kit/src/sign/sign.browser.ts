// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, type Page, test } from '@playwright/test';
import { openSample, sampleChecks } from '../../sample/checks.ts';

sampleChecks('sign');

/** A security key of the browser's own test kind, with one registered credential. */
async function securityKey(page: Page) {
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('WebAuthn.enable');
  await cdp.send('WebAuthn.addVirtualAuthenticator', {
    options: {
      protocol: 'ctap2',
      transport: 'internal',
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  });
  await page.evaluate(async () => {
    await navigator.credentials.create({
      publicKey: {
        rp: { id: location.hostname, name: 'sample' },
        user: { id: new Uint8Array(16), name: 'person', displayName: 'person' },
        challenge: new Uint8Array(32),
        pubKeyCredParams: [{ type: 'public-key', alg: -7 }],
        authenticatorSelection: { residentKey: 'required', userVerification: 'required' },
      },
    });
  });
}

const button = (page: Page) => page.getByRole('button', { name: 'Sign with your key' });
const sent = async (page: Page) => (await page.locator('[data-sample="sent"]').textContent())?.split(' ') ?? [];

// Verifies: UIX-030, UIX-031, UIX-033.
test('sign: whole content from the signed text, no focus on the button, a held Enter signs nothing', async ({
  page,
}) => {
  await openSample(page, 'sign');
  await page.getByRole('button', { name: 'Review the change' }).focus();
  await page.keyboard.down('Enter');
  await expect(button(page)).toBeEnabled();
  for (let i = 0; i < 4; i += 1) await page.keyboard.down('Enter');
  await page.keyboard.up('Enter');
  await expect(button(page)).not.toBeFocused();
  await expect(page.locator('[data-row="per_payment"]')).toContainText('ETB 50,000.00');
  await expect(page.locator('[data-row="per_payment"]')).toContainText('ETB 5,000,000.00');
  await expect(page.locator('[data-part="fingerprint"]')).toHaveText('D13F MJW4 PJK2 5ZV7');
  await expect(page.getByText('Needs two people')).toBeVisible();
  await expect(page.getByText('Effect: loosens')).toBeVisible();
  expect((await sent(page)).join('')).toBe('');
});

// Verifies: UIX-032.
test('sign: a content that changes closes the sheet and says what changed', async ({ page }) => {
  await openSample(page, 'sign');
  await page.evaluate(() => {
    location.hash = 'change';
  });
  await page.getByRole('button', { name: 'Review the change' }).click();
  await expect(page.locator('[data-part="changed"]')).toContainText('new.per_payment');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect((await sent(page)).join('')).toBe('');
});

// Verifies: UIX-035, UIX-036.
test('sign: a double press and a lost answer give one key, and success only with the answer', async ({ page }) => {
  await openSample(page, 'sign');
  await securityKey(page);
  await page.evaluate(() => {
    location.hash = 'lost';
  });
  await page.getByRole('button', { name: 'Review the change' }).click();
  await button(page).dblclick();
  await expect(page.getByText('Not known yet')).toBeVisible();
  await expect(page.getByText('Signed.')).toHaveCount(0);
  await expect(page.getByText('Signed. 14:10')).toBeVisible();
  const keys = await sent(page);
  expect(keys).toHaveLength(2);
  expect(new Set(keys).size).toBe(1);
});
