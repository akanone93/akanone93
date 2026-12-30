// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { createRequire } from 'node:module';
import { expect, type Page, test } from '@playwright/test';
import { en } from '../kit/src/messages/en';
import { roles, world } from '../operations/test/standin';
import { ALL, enter as enterBusiness, open as openBusiness } from './business';
import { signIn, standIn } from './operations';

const axe = createRequire(import.meta.url).resolve('axe-core/axe.min.js');
const WIDTHS = [320, 360, 390, 768, 1024, 1280, 1536, 1800];
const shots = process.env.PORTAL_SHOTS;

const PORTALS = [
  {
    app: 'operations',
    url: 'http://localhost:4611',
    name: en.operations.name,
    header: en.operations.name,
    page: en.operations.today,
  },
  {
    app: 'business',
    url: 'http://localhost:4612',
    name: en.business.name,
    header: 'Sample Trading PLC',
    page: en.business.overview,
  },
];

/** Opens a portal and records every error and every request that leaves its own origin. */
async function open(page: Page, url: string) {
  const faults: string[] = [];
  page.on('pageerror', (e) => faults.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && faults.push(m.text()));
  page.on('request', (r) => !r.url().startsWith(url) && faults.push(`request to ${r.url()}`));
  // A portal shows its frame only to a signed-in person.
  const operations = url === PORTALS[0]?.url;
  if (operations) await standIn(page, world(roles().get('support_lead') ?? []));
  if (operations) {
    await page.goto(url);
    await signIn(page);
  } else {
    await openBusiness(page, ALL);
    await enterBusiness(page);
  }
  await page.getByRole('heading', { level: 1 }).waitFor();
  await page.evaluate(() => document.fonts.ready);
  return faults;
}

const overflow = (page: Page) =>
  page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

for (const portal of PORTALS) {
  // Verifies: UIX-001.
  test(`${portal.app}: header, navigation, page and theme from its own origin`, async ({ page }) => {
    const faults = await open(page, portal.url);
    await expect(page.locator('header')).toContainText(portal.header);
    await expect(page.getByRole('heading', { level: 1 })).toHaveText(portal.page.title);
    await expect(page.locator('a[aria-current="page"]:visible').last()).toHaveText(portal.page.nav);
    const look = await page.evaluate(() => {
      const s = getComputedStyle(document.documentElement);
      return { ground: s.backgroundColor, font: s.fontFamily, scheme: s.colorScheme };
    });
    expect(look.ground).toBe('rgb(22, 22, 22)');
    expect(look.font).toContain('IBM Plex Sans');
    expect(look.scheme).toBe('dark');
    expect(await page.evaluate(() => document.fonts.check('400 28px "IBM Plex Sans"'))).toBe(true);
    await expect(page).toHaveTitle(`${portal.page.title} · ${portal.name}`);
    expect(faults, faults.join(' | ')).toEqual([]);
  });

  test(`${portal.app}: nothing sticks out, in both directions`, async ({ page }) => {
    const faults = await open(page, portal.url);
    for (const dir of ['ltr', 'rtl']) {
      await page.evaluate((d) => {
        document.documentElement.dir = d;
      }, dir);
      for (const width of WIDTHS) {
        await page.setViewportSize({ width, height: 800 });
        expect(await overflow(page), `${dir} ${width}`).toBe(0);
        if (shots && [360, 768, 1280].includes(width)) {
          await page.screenshot({ path: `${shots}/${portal.app}-${width}-${dir}.png` });
        }
      }
    }
    await page.setViewportSize({ width: 360, height: 800 });
    const strip = await page.locator('nav:visible').boundingBox();
    const title = await page.getByRole('heading', { level: 1 }).boundingBox();
    expect((title?.y ?? 0) - ((strip?.y ?? 0) + (strip?.height ?? 0))).toBeLessThan(40);
    await page.setViewportSize({ width: 1280, height: 800 });
    const nav = await page.locator('aside').boundingBox();
    expect(nav?.x).toBe(1280 - 264);
    expect(faults).toEqual([]);
  });

  test(`${portal.app}: print is black on white`, async ({ page }) => {
    await open(page, portal.url);
    await page.emulateMedia({ media: 'print' });
    await expect(page.locator('header')).toBeHidden();
    await expect(page.getByRole('heading', { level: 1 })).toHaveCSS('color', 'rgb(0, 0, 0)');
    if (shots) await page.screenshot({ path: `${shots}/${portal.app}-print.png` });
  });

  // Verifies: VER-100.
  test(`${portal.app}: accessibility rules hold on a computer and a phone`, async ({ page }) => {
    await open(page, portal.url);
    await page.addScriptTag({ path: axe });
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 800 });
      const found = await page.evaluate(async () => {
        const run = (
          window as unknown as { axe: { run: (c: Document, o: object) => Promise<{ violations: { id: string }[] }> } }
        ).axe.run;
        const result = await run(document, { runOnly: ['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'] });
        return result.violations.map((v) => v.id);
      });
      expect(found, `${width}`).toEqual([]);
    }
  });
}
