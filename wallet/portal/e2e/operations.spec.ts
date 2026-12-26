// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, type Page, test } from '@playwright/test';
import { PAGES } from '../operations/src/pages.gen';
import { roles, type World, world } from '../operations/test/standin';
import { signIn, standIn, URL, visit } from './operations';

const id = (prefix: string, n = 1) => `${prefix}_01m8qedc00e00800000000000${n}`;
const lead = () => roles().get('support_lead') ?? new Set<string>();
const all = () => [...roles().values()].flatMap((set) => [...set]);
const BUILT = PAGES.filter((p) => (p.file === 'own-work.md' || p.file === 'people.md') && p.id !== 'OP-01');

async function enter(page: Page, state: World) {
  await standIn(page, state);
  await page.goto(URL);
  await signIn(page);
}

const kept = (page: Page) =>
  page.evaluate(() => JSON.stringify([localStorage, sessionStorage, document.title, location.href, document.cookie]));

// Verifies: PRT-071.
test('OP-01: one button, no field, and nothing about a person', async ({ page }) => {
  await standIn(page, world([]));
  await page.goto(`${URL}/sign-in`);
  await expect(page.getByRole('button')).toHaveText(['Sign in with your key']);
  await expect(page.locator('input, textarea, select, form')).toHaveCount(0);
});

for (const width of [360, 1280]) {
  for (const dir of ['ltr', 'rtl']) {
    // Verifies: PRT-010, PRT-012, PRT-071.
    test(`every page of own work and people opens at ${width} ${dir} without sticking out`, async ({ page }) => {
      const faults: string[] = [];
      page.on('pageerror', (e) => faults.push(String(e)));
      await page.setViewportSize({ width, height: 800 });
      await enter(page, world(all()));
      await page.evaluate((d) => {
        document.documentElement.dir = d;
      }, dir);
      for (const card of BUILT) {
        const address = (card.addresses[0] ?? '/').replace(':kind', 'identity_review').replace(/:\w+/g, id('pty'));
        await visit(page, address);
        await expect(page.getByRole('heading', { level: 1 }), card.id).toBeVisible();
        await expect(page.locator('[data-state="loading"]'), card.id).toHaveCount(0);
        const wide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
        expect(wide, `${card.id} ${width} ${dir}`).toBeLessThanOrEqual(0);
      }
      expect(faults).toEqual([]);
    });
  }
}

// Verifies: PRT-002, PRT-003. Example: PRT-003/a.
test('an address without the right names the right and says nothing of the record', async ({ page }) => {
  const state = world(roles().get('card_operator') ?? []);
  await enter(page, state);
  const texts: string[] = [];
  for (const record of [1, 2]) {
    await visit(page, `/applications/${id('app', record)}`);
    await expect(page.getByText('This page needs the right wallet.onboarding.view')).toBeVisible();
    texts.push((await page.locator('main').textContent()) ?? '');
  }
  expect(texts[0]).toBe(texts[1]);
  expect(state.seen.some((s) => s.op.startsWith('onboarding.'))).toBe(true);
  await expect(page.getByRole('link', { name: 'Applications' })).toHaveCount(0);
});

// Verifies: PRT-005.
test('a right that ends while the page is open takes the page away within 10 s', async ({ page }) => {
  const state = world(lead());
  await enter(page, state);
  await visit(page, '/applications');
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Applications');
  state.rights.delete('wallet.onboarding.view');
  await expect(page.getByText('This page needs the right wallet.onboarding.view')).toBeVisible({ timeout: 10_000 });
  await expect(page.getByRole('status')).toHaveText('Your rights have changed.');
});

// Verifies: PRT-012, PRT-013, PRT-014.
test('text of a customer stays text, and an unknown field or state voids the answer', async ({ page }) => {
  const state = world(lead());
  const hostile = '<img src=x onerror=alert(1)>';
  state.answers.set('onboarding.ListApplications', { applications: [], surprise: hostile });
  await enter(page, state);
  await visit(page, '/applications');
  await expect(page.locator('[data-state="failed"]')).toContainText('WLT-0001');
  await expect(page.locator('main')).not.toContainText('onerror');
  state.answers.set('staff.ListChanges', { changes: [{ id: 'chg', state: 'STAFF_CHANGE_STATE_NEW' }] });
  await visit(page, '/changes');
  await expect(page.locator('[data-state="failed"]')).toBeVisible();
  state.answers.set('staff.ListChanges', { changes: [{ id: id('chg'), reason: hostile }] });
  await visit(page, '/shift');
  await visit(page, '/changes');
  await expect(page.locator('main')).toContainText(hostile);
  await expect(page.locator('main img')).toHaveCount(0);
});

// Verifies: PRT-004, PRT-022.
test('nothing of a session stays in storage, title or address after the page is loaded again', async ({ page }) => {
  const state = world(lead());
  await enter(page, state);
  await page.getByRole('button', { name: 'Find' }).click();
  await page.keyboard.type('+251 91 000 4471');
  await page.keyboard.press('Enter');
  expect(await kept(page)).not.toContain('4471');
  await page.reload();
  await expect(page.getByRole('button', { name: 'Sign in with your key' })).toBeVisible();
  expect(await kept(page)).not.toMatch(/4471|reason|viewId/);
});

test('a token without the session key of this tab is refused', async ({ page }) => {
  const state = world(lead());
  await enter(page, state);
  const found = await page.evaluate(async () => {
    const answer = await fetch('/wallet.v1.OpsService/GetDay', {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'wallet-pass': '{"op":"ops.GetDay","token":"t"}' },
      body: '{}',
    });
    return [answer.status, await answer.text()];
  });
  expect(found).toEqual([403, expect.stringContaining('WLT-0003')]);
});
