// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The pages without a sign-in in a browser, against answers that the test writes. */
import { expect, type Page, test } from '@playwright/test';

const URL = 'http://localhost:4613';
const POLICY = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self'",
  "img-src 'self'",
  "connect-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
  "require-trusted-types-for 'script'",
  "trusted-types 'none'",
].join('; ');

type Answers = Record<string, { status?: number; body: unknown }>;

/** Serves the program under the content policy and records every request to a service. */
async function serve(page: Page, answers: Answers = {}) {
  const calls: { op: string; body: string; headers: Record<string, string> }[] = [];
  const elsewhere: string[] = [];
  page.on('request', (r) => {
    if (!r.url().startsWith(URL)) elsewhere.push(r.url());
  });
  await page.route(`${URL}/**`, async (route) => {
    const request = route.request();
    const op = new globalThis.URL(request.url()).pathname.split('/wallet.v1.')[1];
    if (op) {
      calls.push({ op, body: request.postData() ?? '', headers: request.headers() });
      const answer = answers[op] ?? { status: 404, body: { code: 'not_found', message: 'WLT-0005' } };
      await route.fulfill({ status: answer.status ?? 200, json: answer.body });
      return;
    }
    const response = await route.fetch();
    await route.fulfill({ response, headers: { ...response.headers(), 'content-security-policy': POLICY } });
  });
  return { calls, elsewhere };
}

const main = (page: Page) => page.locator('main');

// Verifies: PRT-560, PRT-565.
test('public: every page stays on its origin, keeps nothing and transfers at most 150 KB', async ({ page }) => {
  const { elsewhere } = await serve(page);
  let bytes = 0;
  const sizes: Promise<void>[] = [];
  page.on('response', (r) => {
    sizes.push(
      r.body().then((b) => {
        bytes += b.length;
      }),
    );
  });
  for (const path of ['/verify', '/i/abcd1234', '/pay/abcd1234', '/open/request/abcd', '/stop', '/info']) {
    bytes = 0;
    await page.goto(`${URL}${path}`);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await page.waitForLoadState('networkidle');
    await Promise.all(sizes);
    expect(bytes).toBeGreaterThan(0);
    expect(bytes).toBeLessThan(150_000);
    await expect(page.locator('input[type=password]')).toHaveCount(0);
  }
  expect(elsewhere).toEqual([]);
  expect(await page.context().cookies()).toEqual([]);
  expect(await page.evaluate(() => localStorage.length + sessionStorage.length)).toBe(0);
  await expect(page.locator('meta[name=robots]')).toHaveAttribute('content', /noindex/);
  await expect(page.locator('meta[name=referrer]')).toHaveAttribute('content', 'no-referrer');
});

// Verifies: PRT-562.
test('public: unknown, ended, foreign and unreadable links say the same, each asked once', async ({ page }) => {
  const said: string[] = [];
  const answers = [
    { status: 404, body: { message: 'WLT-0005' } },
    { status: 403, body: { message: 'WLT-2150 the invoice of Sample Trading has ended' } },
    { status: 200, body: { invoice: { secret: 'x' } } },
  ];
  for (const answer of answers) {
    await page.unrouteAll();
    const { calls } = await serve(page, { 'BusinessService/OpenInvoice': answer });
    await page.goto(`${URL}/i/abcd1234`);
    await expect(page.getByText('cannot be shown any more')).toBeVisible();
    said.push((await main(page).textContent()) ?? '');
    expect(calls).toHaveLength(1);
    expect(calls[0]?.headers['wallet-pass']).toBeUndefined();
  }
  expect(new Set(said).size).toBe(1);
});

// Verifies: PRT-563, PRT-564.
test('public: an invoice draws a script as text and offers no payment once paid', async ({ page }) => {
  const money = { currencyCode: 'ETB', minorUnits: '250' };
  const invoice = {
    invoiceId: 'inv_1',
    lines: [{ descriptionRef: '<img src=https://evil.example/x onerror=alert(1)>', unitPrice: money }],
    net: money,
    tax: money,
    gross: money,
    paid: money,
    open: money,
    dueDate: '2026-12-31',
    state: 'BUSINESS_INVOICE_STATE_PAID',
  };
  const { elsewhere } = await serve(page, { 'BusinessService/OpenInvoice': { body: { invoice } } });
  await page.goto(`${URL}/i/abcd1234`);
  await expect(page.getByText('Paid. Do not pay it again.')).toBeVisible();
  await expect(page.getByText('<img src=')).toBeVisible();
  await expect(main(page).locator('img, a, button')).toHaveCount(0);
  expect(elsewhere).toEqual([]);
});

// Verifies: PRT-561.
test('public: the stop asks for no code, empties its fields and claims nothing it was not told', async ({ page }) => {
  const { calls } = await serve(page, { 'TrustService/SetEmergencyStop': { body: { received: true } } });
  await page.goto(`${URL}/stop`);
  await page.getByRole('button', { name: 'No, I do not' }).click();
  await expect(page.locator('input')).toHaveCount(3);
  await expect(page.getByText(/code|PIN|password/i)).toHaveCount(0);
  await page.getByLabel('Phone number').fill('+251911000000');
  await page.getByLabel('Date of birth').fill('1990-01-31');
  await page.getByLabel('Last four').fill('A123');
  await page.getByRole('button', { name: 'Stop all payments' }).click();
  await expect(page.getByRole('heading', { name: 'The request was received' })).toBeVisible();
  for (const input of await page.locator('input').all()) await expect(input).toHaveValue('');
  expect(calls).toHaveLength(1);
  expect(calls[0]?.headers['idempotency-key']).toBeTruthy();
  expect(page.url()).toBe(`${URL}/stop`);
});

// Verifies: PRT-563.
test('public: a document that was reversed says so above everything', async ({ page }) => {
  const body = { verdict: 'ACCOUNT_VERDICT_GENUINE', state: 'ACCOUNT_ENTRY_STATE_REVERSED' };
  const { calls } = await serve(page, { 'AccountService/VerifyDocument': { body } });
  await page.goto(`${URL}/verify`);
  await page.getByLabel('Short code').fill('AB12CD');
  await page.getByRole('button', { name: 'Check' }).click();
  await expect(page.locator('section[role=status] > *').first()).toContainText('Reversed');
  expect(calls.map((c) => c.op).sort()).toEqual(['AccountService/VerifyDocument', 'SavingsService/VerifyCertificate']);
  expect(page.url()).toBe(`${URL}/verify`);
});
