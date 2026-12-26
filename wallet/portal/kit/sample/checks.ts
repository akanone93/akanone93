// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** What every sample page is held to: states, a phone, right-to-left, reduced motion and the access rules. */
import { createRequire } from 'node:module';
import { expect, type Page, test } from '@playwright/test';

const axe = createRequire(import.meta.url).resolve('axe-core/axe.min.js');
const shots = process.env.PORTAL_SHOTS;

export async function openSample(page: Page, name: string, dir = 'ltr') {
  const faults: string[] = [];
  page.on('pageerror', (e) => faults.push(String(e)));
  page.on('console', (m) => m.type() === 'error' && faults.push(m.text()));
  await page.goto(`/?page=${name}&dir=${dir}`);
  await page.getByRole('heading', { level: 1 }).first().waitFor();
  await page.evaluate(() => document.fonts.ready);
  return faults;
}

/** The checks that are the same for every part. */
export function sampleChecks(name: string) {
  // Verifies: UIX-003, UIX-063.
  test(`${name}: nothing sticks out on any width, in both directions`, async ({ page }) => {
    for (const dir of ['ltr', 'rtl']) {
      const faults = await openSample(page, name, dir);
      for (const width of [320, 360, 390, 768, 1024, 1280, 1536, 1800]) {
        await page.setViewportSize({ width, height: 800 });
        const out = await page.evaluate(
          () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
        );
        expect(out, `${dir} ${width}`).toBe(0);
        if (shots && [360, 1280].includes(width))
          await page.screenshot({ path: `${shots}/${name}-${width}-${dir}.png`, fullPage: true });
      }
      expect(faults).toEqual([]);
    }
  });

  test(`${name}: reduced motion ends every animation`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openSample(page, name);
    const moving = await page.evaluate(
      () =>
        document
          .getAnimations()
          .filter((a) => a.playState === 'running' && Number(a.effect?.getComputedTiming().duration) > 1).length,
    );
    expect(moving).toBe(0);
  });

  test(`${name}: accessibility rules hold`, async ({ page }) => {
    await openSample(page, name);
    await page.addScriptTag({ path: axe });
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 800 });
      const found = await page.evaluate(async () => {
        type Violation = { id: string; nodes: { target: string[] }[] };
        const run = (
          window as unknown as { axe: { run: (c: Document, o: object) => Promise<{ violations: Violation[] }> } }
        ).axe.run;
        const result = await run(document, { runOnly: ['wcag2a', 'wcag2aa', 'wcag21aa', 'wcag22aa'] });
        return result.violations.map(
          (v) => `${v.id} ${v.nodes[0]?.target.join(' ')} ${(v.nodes[0] as { html?: string }).html}`,
        );
      });
      expect(found, `${width}`).toEqual([]);
    }
  });
}
