// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The business portal in a browser, with a virtual passkey and answers that the test writes. */
import { expect, test } from '@playwright/test';
import { PAGES } from '../business/src/pages.gen';
import { ALL, enter, open, URL, visit } from './business';

// Verifies: PRT-001, PRT-510.
test('business: every page of a company opens with its name in the header', async ({ page }) => {
  test.setTimeout(120_000);
  const faults: string[] = [];
  page.on('pageerror', (e) => faults.push(e.message));
  await open(page, ALL);
  await enter(page);
  for (const card of PAGES.filter((p) => p.id !== 'BP-01' && p.id !== 'BP-02')) {
    await visit(page, (card.addresses[0] ?? '/').replace(/:\w+/g, 'x'));
    await expect(page.getByRole('banner')).toContainText('Sample Trading PLC');
    await expect(page.getByRole('heading', { level: 1, name: card.title })).toBeVisible();
  }
  expect(faults).toEqual([]);
});

// Verifies: PRT-511.
// Example: PRT-511/a.
test('business: an address without the right says the right and reads nothing of the record', async ({ page }) => {
  const world = await open(page, ['company.invoices.create']);
  await enter(page);
  await visit(page, '/suppliers');
  await expect(page.getByText('An administrator of the company gives it')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Suppliers' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Stop' })).toHaveCount(0);
  expect(world.calls.filter((c) => c.op.includes('ListSuppliers'))).toEqual([]);
});

// Verifies: PRT-512.
// Example: PRT-512/a.
test('business: a change of company in another tab empties this one, open form and all', async ({ context }) => {
  const first = await context.newPage();
  const world = await open(first, ALL);
  await enter(first);
  await visit(first, '/suppliers');
  await first.getByRole('button', { name: 'New supplier' }).click();
  const second = await context.newPage();
  await open(second, ALL);
  await enter(second, 'Other Works PLC');
  await expect(first.getByText('This browser now acts for Other Works PLC')).toBeVisible({ timeout: 2_000 });
  await expect(first.locator('input, button')).toHaveCount(0);
  expect(world.calls.filter((c) => c.op.includes('AddSupplier'))).toEqual([]);
});

// Verifies: PRT-520.
test('business: an action with a mark asks no code and sends nothing', async ({ page }) => {
  const world = await open(page, ALL);
  await enter(page);
  await visit(page, '/suppliers');
  await page.getByRole('button', { name: 'New supplier' }).click();
  await expect(page.locator('input[type=password]')).toHaveCount(0);
  await expect(page.getByText(/This needs values|Confirm on the phone/).first()).toBeVisible();
  expect(world.calls.filter((c) => /AddSupplier|PrepareApproval/.test(c.op))).toEqual([]);
});

// Verifies: PRT-540, PRT-550.
test('business: a private key in a file does not leave the browser', async ({ page }) => {
  const world = await open(page, ALL);
  await enter(page);
  await visit(page, '/files/new');
  // Put together here: the text is a header without a key, and no file should look as if it held one.
  const MARK = ['PRIVATE', 'KEY'].join(' ');
  const pem = `-----BEGIN ${MARK}-----\nAAAA\n-----END ${MARK}-----\n`;
  await page
    .getByLabel('File', { exact: true })
    .setInputFiles({ name: 'a.csv', mimeType: 'text/csv', buffer: Buffer.from(pem) });
  await page.getByLabel('Kind').selectOption('BUSINESS_FILE_KIND_SUPPLIERS');
  await page.getByLabel('Form').selectOption('BUSINESS_FILE_FORMAT_TEMPLATE_CSV');
  await page.getByLabel('From account').fill('wal_1');
  await page.getByRole('button', { name: 'Send the file' }).click();
  await expect(page.getByText('Replace this key')).toBeVisible();
  expect(world.calls.filter((c) => c.op.includes('UploadFile'))).toEqual([]);
});

// Verifies: PRT-515.
test('business: the stop is two steps from any page, also while every part fails', async ({ page }) => {
  const world = await open(page, ['company.manage'], {
    'TrustService/GetEmergencyStop': { nonsense: true },
    'BusinessService/GetAccount': { nonsense: true },
  });
  await enter(page);
  await page.getByRole('button', { name: 'Stop', exact: true }).press('Enter');
  await page.getByRole('button', { name: 'Stop all payments of the company' }).press('Enter');
  await page.getByRole('button', { name: 'Press again to stop everything' }).press('Enter');
  await expect(page.getByText('are stopped')).toBeVisible();
  const stops = world.calls.filter((c) => c.op.includes('SetEmergencyStop'));
  expect(stops.map((c) => JSON.parse(c.body))).toEqual([{ partyId: 'biz_1' }]);
});

// Verifies: PRT-522.
test('business: hostile texts of the server are drawn as text', async ({ page }) => {
  const elsewhere: string[] = [];
  page.on('request', (r) => {
    if (!r.url().startsWith(URL)) elsewhere.push(r.url());
  });
  const supplier = {
    supplierId: 'sup_1',
    masked: '<img src=https://evil.example/x onerror=alert(1)>\u202e\u0007',
    state: 'BUSINESS_SUPPLIER_STATE_ACTIVE',
  };
  await open(page, ALL, { 'BusinessService/ListSuppliers': { suppliers: Array(10_000).fill(supplier) } });
  await enter(page);
  await visit(page, '/suppliers');
  await expect(page.getByText('<img src=').first()).toBeVisible();
  await expect(page.locator('main img')).toHaveCount(0);
  expect(elsewhere).toEqual([]);
});
