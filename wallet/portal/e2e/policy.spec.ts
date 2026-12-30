// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The content policy of the portals and the size of a first page. */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';
import { expect, type Page, test } from '@playwright/test';

const POLICY = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self'",
  "font-src 'self'",
  "img-src 'self'",
  "connect-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
  "require-trusted-types-for 'script'",
  "trusted-types 'none'",
].join('; ');

const PORTALS = { operations: 'http://localhost:4611', business: 'http://localhost:4612' };

async function underPolicy(page: Page, url: string) {
  await page.route(`${url}/**`, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, headers: { ...response.headers(), 'content-security-policy': POLICY } });
  });
  await page.addInitScript(() => {
    const seen: string[] = [];
    Object.assign(window, { refused: seen });
    addEventListener('securitypolicyviolation', (e) =>
      seen.push((e as SecurityPolicyViolationEvent).effectiveDirective),
    );
  });
  await page.goto(url);
  await page.getByRole('heading', { level: 1 }).waitFor();
}

const refused = (page: Page) => page.evaluate(() => (window as unknown as { refused: string[] }).refused);

for (const [app, url] of Object.entries(PORTALS)) {
  // Verifies: UIX-064.
  test(`${app}: no refusal under the content policy, and planted ones are found`, async ({ page }) => {
    await underPolicy(page, url);
    expect(await refused(page)).toEqual([]);
    await page.evaluate(() => {
      const style = document.createElement('style');
      style.textContent = 'body{color:red}';
      document.head.append(style);
      try {
        const script = document.createElement('script');
        script.textContent = 'window.planted=1';
        document.head.append(script);
      } catch {}
      try {
        document.createElement('div').innerHTML = '<b>x</b>';
      } catch {}
    });
    await expect.poll(async () => (await refused(page)).length).toBe(3);
    expect(await refused(page)).toContain('style-src-elem');
    expect(await page.evaluate(() => 'planted' in window)).toBe(false);
  });

  // Verifies: UIX-065.
  test(`${app}: the first page stays small`, () => {
    const folder = join(import.meta.dirname, '..', app, 'dist', 'assets');
    const size = (ending: string) =>
      readdirSync(folder)
        .filter((name) => name.endsWith(ending))
        .reduce((sum, name) => sum + gzipSync(readFileSync(join(folder, name))).length, 0);
    expect(size('.js')).toBeGreaterThan(0);
    expect(size('.js')).toBeLessThan(300 * 1024);
    expect(size('.css')).toBeLessThan(60 * 1024);
  });
}
