// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, type Page, test } from '@playwright/test';
import { may, PORTAL_PAGES } from '../operations/src/guard';
import { PAGES } from '../operations/src/pages.gen';
import { roles, type World, world } from '../operations/test/standin';
import { signIn, standIn, URL, visit } from './operations';

const id = (prefix: string, n = 1) => `${prefix}_01m8qedc00e00800000000000${n}`;
const lead = () => roles().get('support_lead') ?? new Set<string>();
const all = () => [...roles().values()].flatMap((set) => [...set]);
const FILES = [
  'own-work.md',
  'people.md',
  'money.md',
  'risk.md',
  'service.md',
  'partners.md',
  'products.md',
  'control.md',
  'setup.md',
  'system.md',
  'access.md',
];
const BUILT = PAGES.filter((p) => FILES.includes(p.file) && p.id !== 'OP-01');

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
    test(`every described page opens at ${width} ${dir} without sticking out`, async ({ page }) => {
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
  state.answers.set('staff.ListChanges', { changes: [{ id: id('chg'), op: hostile }] });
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

// Verifies: PRT-040, PRT-044.
test('a double press and a lost answer make one intention, and the page says it is not known', async ({ page }) => {
  const state = world(lead());
  state.answers.set('ops.TakeNext', null);
  await enter(page, state);
  await visit(page, '/work');
  await page.getByRole('button', { name: 'Take the next one' }).click();
  await page.getByRole('button', { name: 'Send', exact: true }).dblclick();
  await expect(page.getByText('Not known yet.')).toBeVisible();
  state.answers.delete('ops.TakeNext');
  await expect(page.getByText(/^Done at/)).toBeVisible({ timeout: 10_000 });
  const keys = state.seen.filter((s) => s.op === 'ops.TakeNext').map((s) => s.key);
  expect(keys.length).toBeGreaterThan(1);
  expect(new Set(keys).size).toBe(1);
});

// Verifies: PRT-033.
test('a record that changes under an open action is marked and has to be looked at', async ({ page }) => {
  const state = world(lead());
  state.answers.set('ops.ListQueue', { items: [{ itemId: 'a', kind: 'complaints' }] });
  await enter(page, state);
  await visit(page, '/work');
  await page.getByRole('button', { name: 'Take the next one' }).click();
  state.answers.set('ops.ListQueue', { items: [{ itemId: 'b', kind: 'complaints' }] });
  await expect(page.getByText('The record has changed')).toBeVisible({ timeout: 10_000 });
  await expect(page.getByRole('button', { name: 'Send', exact: true })).toBeDisabled();
  await page.getByRole('button', { name: 'I have looked' }).click();
  await expect(page.getByRole('button', { name: 'Send', exact: true })).toBeEnabled();
});

// Verifies: PRT-040, PRT-045.
test('an action that needs a signature cannot be sent, and a typed form asks once before leaving', async ({ page }) => {
  const state = world(lead());
  await enter(page, state);
  await visit(page, '/work');
  await page.getByRole('button', { name: 'Decide' }).click();
  await expect(page.getByRole('list', { name: 'Steps' })).toContainText('Your signature');
  await expect(page.getByRole('button', { name: 'Send', exact: true })).toBeDisabled();
  await page.getByRole('textbox').first().fill('typed');
  await page.getByRole('link', { name: 'Changes' }).click();
  await page.getByRole('button', { name: 'Stay' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Work');
  expect(state.seen.some((s) => s.op === 'ops.DecideItem')).toBe(false);
});

// Verifies: PRT-031, PRT-032. Example: PRT-031/a.
test('each customer needs a view of its own, and no reason or value is kept in the browser', async ({ page }) => {
  const state = world(lead());
  const [a, b] = [id('pty', 1), id('pty', 2)];
  const view = { viewId: '00000000-0000-4000-8000-000000000001', partyId: a, openedAt: '2026-12-26T09:00:00.000Z' };
  state.answers.set('ops.OpenCustomer', { view: { ...view, expiresAt: '2030-01-01T00:00:00.000Z' } });
  state.answers.set('ops.GetCustomerSection', { entries: [{ label: 'phone', value: '+251 •• ••• 4471' }] });
  state.answers.set('ops.RevealValue', { value: '+251 91 000 4471' });
  await enter(page, state);
  await visit(page, `/customers/${a}`);
  await page.getByRole('combobox', { name: 'Reason of the view' }).selectOption('OPS_VIEW_REASON_CALL');
  await page.getByRole('button', { name: 'Open', exact: true }).click();
  await expect(page.getByText('The customer will see')).toBeVisible();
  await page.getByRole('button', { name: 'Show Phone' }).click();
  await page.getByRole('button', { name: 'Call', exact: true }).click();
  await expect(page.locator('[data-part="revealed"]')).toHaveText('+251 91 000 4471');
  expect(await kept(page)).not.toMatch(/4471|CALL/);
  await visit(page, `/customers/${b}`);
  await expect(page.getByText('needs a reason of its own')).toBeVisible();
  await expect(page.locator('main')).not.toContainText('4471');
});

// Verifies: PRT-004.
test('the page locks after idle life and the same person returns to the address, without its form', async ({
  page,
}) => {
  await page.clock.install();
  await enter(page, world(lead()));
  await visit(page, '/work');
  await page.getByRole('button', { name: 'Take the next one' }).click();
  await page.getByRole('textbox').first().fill('typed');
  await page.clock.fastForward('06:00');
  await expect(page.getByRole('alert')).toContainText('locked');
  await expect(page.locator('main')).not.toContainText('Take the next one');
  await page.getByRole('button', { name: 'Sign in with your key' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Work');
  await expect(page.locator('input')).toHaveCount(0);
});

// Verifies: PRT-030, PRT-043, PRT-060.
test('the navigation keeps its order, an ID opens its page, and a change says who can sign', async ({ page }) => {
  const state = world(all());
  state.answers.set('staff.ListChanges', { changes: [{ id: id('chg'), op: 'staff.AssignRole' }] });
  await enter(page, state);
  const links = page.getByRole('navigation', { name: 'Sections', exact: true }).getByRole('link');
  expect((await links.allTextContents()).map((t) => t.replace(/\d+$/, '')).slice(0, 5)).toEqual([
    'Today',
    'Work',
    'Changes',
    'Shift',
    'Customers',
  ]);
  await links.filter({ hasText: 'Changes' }).click();
  await page.getByRole('link', { name: 'staff.AssignRole' }).click();
  await expect(page).toHaveURL(`${URL}/changes/${id('chg')}`);
  await expect(page.getByText('Access administrator can sign this. One is signed in now.')).toBeVisible();
});

// Verifies: PRT-032.
test('the time left of a view is shown before its end', async ({ page }) => {
  const state = world(lead());
  const view = { viewId: '00000000-0000-4000-8000-000000000001', partyId: id('pty') };
  const expiresAt = new Date(Date.now() + 100_000).toISOString();
  state.answers.set('ops.OpenCustomer', { view: { ...view, openedAt: new Date().toISOString(), expiresAt } });
  await enter(page, state);
  await visit(page, `/customers/${id('pty')}`);
  await page.getByRole('combobox', { name: 'Reason of the view' }).selectOption('OPS_VIEW_REASON_CALL');
  await page.getByRole('button', { name: 'Open', exact: true }).click();
  await expect(page.getByText(/The view ends in \d+ s\./)).toBeVisible();
});

const change = async (content: string, changeClass = 'STAFF_CHANGE_CLASS_S2') => {
  const hash = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(content));
  return {
    change: {
      id: id('chg'),
      kind: 'STAFF_CHANGE_KIND_ACCESS',
      op: 'staff.AssignRole',
      ref: 'finance_operator:1',
      digest: Buffer.from(hash).toString('hex'),
      content: Buffer.from(content).toString('base64'),
      effect: 'STAFF_CHANGE_EFFECT_LOOSENS',
      changeClass,
      preparedAt: '2026-12-01T09:00:00.000Z',
      expiresAt: '2030-01-01T00:00:00.000Z',
      state: 'STAFF_CHANGE_STATE_WAITING',
      signerRoleCodes: ['access_administrator'],
      signerSignedIn: false,
    },
  };
};

async function openChange(page: Page, state: World) {
  await enter(page, state);
  await visit(page, `/changes/${id('chg')}`);
  await page.getByRole('button', { name: 'Sign', exact: true }).click();
  await expect(page.getByRole('dialog')).toContainText('level_1');
}

// Verifies: PRT-040, PRT-043.
test('a change is signed with the statement that the page builds, repeated with one key when lost', async ({
  page,
}) => {
  const state = world(all());
  state.answers.set('staff.GetChange', await change('{"subject":"level_1"}'));
  state.answers.set('staff.SignChange', null);
  await openChange(page, state);
  await page.getByRole('dialog').getByRole('button', { name: /sign/i }).last().click();
  await expect.poll(() => state.seen.filter((s) => s.op === 'staff.SignChange').length).toBeGreaterThan(1);
  const sent = state.seen.filter((s) => s.op === 'staff.SignChange');
  expect(new Set(sent.map((s) => s.key)).size).toBe(1);
  expect(new Set(sent.map((s) => s.body)).size).toBe(1);
  const { signature } = JSON.parse(sent[0]?.body ?? '{}');
  const client = JSON.parse(Buffer.from(signature.clientDataJson, 'base64').toString());
  expect(client.origin).toBe(URL);
  expect(Buffer.from(signature.nonce, 'base64')).toHaveLength(32);
});

test('content that changes while the sheet is open is said, and an objection carries no signature', async ({
  page,
}) => {
  const state = world(all());
  state.answers.set('staff.GetChange', await change('{"subject":"level_1"}', 'STAFF_CHANGE_CLASS_S4'));
  await openChange(page, state);
  state.answers.set('staff.GetChange', await change('{"subject":"level_2"}', 'STAFF_CHANGE_CLASS_S4'));
  await expect(page.locator('[data-part="changed"]')).toBeVisible({ timeout: 10_000 });
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Object' }).click();
  await expect
    .poll(() => state.seen.find((s) => s.op === 'staff.ObjectChange')?.body)
    .toBe(JSON.stringify({ changeId: id('chg') }));
});

const application = (n: number) => ({
  id: `app_01m8qedc00e00800000${String(n).padStart(7, '0')}`,
  maskedPhone: `••• ${String(n).padStart(4, '0')}`,
});
const block = (from: number, next?: string) => ({
  applications: Array.from({ length: 50 }, (_, i) => application(from + i)),
  ...(next ? { nextPageToken: next } : {}),
  asOf: '2026-12-01T09:00:00.000Z',
});

// Verifies: PRT-020, PRT-021, PRT-024.
test('a list reads blocks of 50 and offers the filters of the operation, never a file', async ({ page }) => {
  const state = world(lead());
  state.answers.set('onboarding.ListApplications', (asked: { pageToken?: string }) =>
    asked.pageToken ? block(50) : block(0, 'two'),
  );
  await enter(page, state);
  await visit(page, '/applications');
  await expect(page.getByText(application(0).maskedPhone).first()).toBeAttached();
  await page.mouse.wheel(0, 20_000);
  const more = page.getByRole('button', { name: /more/i });
  if (await more.count()) await more.click();
  await expect(page.getByText(application(99).maskedPhone).first()).toBeAttached();
  const asked = state.seen.filter((s) => s.op === 'onboarding.ListApplications').map((s) => JSON.parse(s.body));
  expect(asked.every((body) => body.pageSize === 50)).toBe(true);
  await page.getByRole('combobox', { name: 'State' }).selectOption({ index: 1 });
  await expect(page).toHaveURL(/\?state=ONBOARDING_STATE_/);
  await expect(page.getByRole('link', { name: 'Export' })).toBeVisible();
});

// Verifies: PRT-061.
test('a count stands at its entry only when every row was read', async ({ page }) => {
  const state = world(all());
  state.answers.set('onboarding.ListApplications', { applications: [application(1), application(2)] });
  state.answers.set('staff.ListChanges', { changes: [{ id: id('chg') }], nextPageToken: 'more' });
  await enter(page, state);
  const nav = page.getByRole('navigation', { name: 'Sections', exact: true });
  await expect(nav.getByRole('link', { name: /^Applications\s*2$/ })).toBeVisible();
  await expect(nav.getByRole('link', { name: 'Changes', exact: true })).toBeVisible();
});

// Verifies: PRT-015.
test('an older portal asks to load the new one and after 30 min changes nothing', async ({ page }) => {
  await page.clock.install();
  await page.route(`${URL}/version.json`, (route) => route.fulfill({ json: { version: '2' } }));
  await enter(page, world(lead()));
  await expect(page.getByRole('button', { name: 'Load the new version' })).toBeVisible();
  for (let minute = 0; minute < 32; minute += 4) {
    await page.keyboard.press('Shift');
    await page.clock.fastForward('04:00');
  }
  await expect(page.getByText('This one changes nothing any more.')).toBeVisible();
});

const item = (claimedBy: string | null) => ({
  item: {
    itemId: 'itm1',
    kind: 'complaints',
    subjectId: id('cmp'),
    state: claimedBy ? 'OPS_ITEM_STATE_CLAIMED' : 'OPS_ITEM_STATE_NEW',
    ...(claimedBy ? { claimedBy } : {}),
  },
});

test('the answers of a case are usable only by the person who has taken it', async ({ page }) => {
  const state = world(all());
  state.answers.set('ops.GetItem', item(id('stf', 2)));
  await enter(page, state);
  await visit(page, '/work/complaints/itm1');
  const answer = page.getByRole('button', { name: 'Answer, reject, compensate' });
  await expect(answer).toBeDisabled();
  state.answers.set('ops.GetItem', item(id('stf')));
  await expect(answer).toBeEnabled({ timeout: 10_000 });
  await answer.click();
  await expect(page.getByRole('list', { name: 'Steps' })).toContainText('Your signature');
  await visit(page, '/work/disputes/itm1');
  await expect(page.getByText('This item is not of this queue.')).toBeVisible();
});

// Verifies: PRT-010, PRT-011.
test('a late answer moves nothing, and no part waits for another', async ({ page }) => {
  let release = () => {};
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  await enter(page, world(all()));
  await page.route(`${URL}/wallet.v1.OpsService/GetQueueStats`, async (route) => {
    await held;
    await route.fallback();
  });
  await visit(page, '/changes');
  // The second visit counts only when the first has been drawn; else no part is read anew.
  await expect(page.getByRole('heading', { level: 1, name: 'Changes' })).toBeVisible();
  await visit(page, '/');
  const later = page.getByRole('region', { name: 'Changes' });
  await expect(page.getByRole('region', { name: 'Business day' }).locator('[data-state]')).not.toHaveAttribute(
    'data-state',
    'loading',
    { timeout: 1000 },
  );
  const slow = page.getByRole('region', { name: 'Queues' });
  await expect(slow.locator('[data-state="loading"]')).toHaveCount(1);
  const before = await later.boundingBox();
  release();
  await expect(slow.locator('[data-state="loading"]')).toHaveCount(0);
  expect(await later.boundingBox()).toEqual(before);
});

// Verifies: PRT-014.
test('a lost connection keeps the values with their time, stops actions and reads again', async ({ page, context }) => {
  const state = world(all());
  await enter(page, state);
  await visit(page, '/work');
  await expect(page.locator('[data-state="ready"]')).toHaveCount(1);
  await context.setOffline(true);
  await expect(page.locator('[data-state="stale"]')).toContainText(/Not known, last value \d\d:\d\d:\d\d/);
  await expect(page.getByRole('button', { name: 'Take the next one' })).toBeDisabled();
  const reads = state.seen.filter((s) => s.op === 'ops.ListQueue').length;
  await context.setOffline(false);
  await expect(page.locator('[data-state="ready"]')).toHaveCount(1);
  expect(state.seen.filter((s) => s.op === 'ops.ListQueue').length).toBeGreaterThan(reads);
});

// Verifies: PRT-046.
test('a field that does not fit its rule is not sent, and the answer of the server decides', async ({ page }) => {
  const state = world(all());
  await enter(page, state);
  await visit(page, '/work');
  await page.getByRole('button', { name: 'Comment' }).click();
  await page.getByRole('textbox', { name: 'Item id' }).fill('itm1');
  await page.getByRole('textbox', { name: 'Comment' }).fill('wrong');
  await page.getByRole('button', { name: 'Send', exact: true }).click();
  await expect(page.getByText('An ID that starts with nte_ is needed.')).toBeVisible();
  expect(state.seen.some((s) => s.op === 'ops.CommentItem')).toBe(false);
});

// Verifies: PRT-070.
for (const [role, rights] of roles()) {
  test(`${role}: every page of the portal opens or names its right, as the tables say`, async ({ page }) => {
    test.setTimeout(120_000);
    await enter(page, world(rights));
    const wrong: string[] = [];
    for (const card of PORTAL_PAGES.filter((c) => c.who !== 'nobody')) {
      await visit(page, (card.addresses[0] ?? '/').replace(':kind', 'complaints').replace(/:\w+/g, id('pty')));
      await page.waitForFunction(() => !document.querySelector('[data-state="loading"]'));
      const refused = (await page.getByText('This page needs the right').count()) > 0;
      if (refused === may(card, rights)) wrong.push(card.id);
    }
    expect(wrong).toEqual([]);
  });
}
