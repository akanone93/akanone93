// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * Compares every page with its approved picture (VER-102). An approved picture is kept as the digest
 * of its pixels, so any difference stops, not only one above 0.1%. The run writes what it saw to
 * `test-results/pictures`; `bun run pictures:approve` keeps it as approved after a person has looked.
 */
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { expect, type Page, test } from '@playwright/test';
import { addressOf, CARDS, enter, type Mode, type Portal, settled, visit } from './every-page';

const APPROVED = new URL('./pictures.json', import.meta.url).pathname;
const SEEN = new URL('../test-results/pictures', import.meta.url).pathname;
const approve = process.env.PICTURES === 'approve';
type Approved = { browser: string; pictures: Record<string, string> };
const approved: Approved = existsSync(APPROVED)
  ? JSON.parse(readFileSync(APPROVED, 'utf8'))
  : { browser: '', pictures: {} };

/** The page once it stands still: a new width or direction is drawn over several frames. */
async function still(page: Page): Promise<Buffer> {
  const take = () => page.screenshot({ fullPage: true, animations: 'disabled' });
  let before = await take();
  for (let i = 0; i < 10; i++) {
    await page.waitForTimeout(40);
    const now = await take();
    if (now.equals(before)) return now;
    before = now;
  }
  throw new Error('The page does not stand still.');
}

for (const portal of ['operations', 'business'] as Portal[]) {
  for (const mode of ['full', 'empty'] as Mode[]) {
    test(`${portal}: every page looks as approved with ${mode} answers`, async ({ page, browser }) => {
      test.setTimeout(900_000);
      if (approve) approved.browser = browser.version();
      // Another browser draws letters in another way: its pictures say nothing about the page.
      expect(browser.version()).toBe(approved.browser);
      await page.clock.setFixedTime(new Date('2026-12-01T10:00:00Z'));
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await enter(page, portal, mode);
      await page.addStyleTag({ content: '* { caret-color: transparent !important }' });
      await page.evaluate(() => document.fonts.ready);
      mkdirSync(SEEN, { recursive: true });
      const differs: string[] = [];
      for (const card of CARDS[portal]) {
        await visit(page, portal, addressOf(portal, card));
        await settled(page);
        for (const width of [360, 768, 1280]) {
          await page.setViewportSize({ width, height: 800 });
          for (const dir of ['ltr', 'rtl']) {
            await page.evaluate((d) => {
              document.documentElement.dir = d;
            }, dir);
            const name = `${card.id}-${mode}-${width}-${dir}`;
            const picture = await still(page);
            const digest = createHash('sha256').update(picture).digest('hex').slice(0, 32);
            if (approve) approved.pictures[name] = digest;
            if (approved.pictures[name] === digest) continue;
            differs.push(name);
            writeFileSync(`${SEEN}/${name}.png`, picture);
          }
        }
      }
      if (approve) writeFileSync(APPROVED, `${JSON.stringify(approved, null, 1)}\n`);
      expect(differs).toEqual([]);
    });
  }
}
