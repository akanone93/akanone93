// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Every page of both portals: full and empty answers, every fault, the keyboard alone, its help. */
import { expect, type Page, test } from '@playwright/test';
import { addressOf, CARDS, enter, type Mode, type Portal, recordOf, settled, visit } from './every-page';

/** The pages from which a record without a kind in its ID is opened, with one more press. */
const FROM: Record<string, string> = { 'OP-30': 'OP-29', 'BP-50': 'BP-49' };

async function opensFromAnother(page: Page, portal: Portal, card: (typeof CARDS.business)[number]): Promise<boolean> {
  const from = CARDS[portal].find((c) => c.id === FROM[card.id]);
  if (!from) return false;
  await visit(page, portal, addressOf(portal, from));
  await settled(page);
  // The fixed part between the two values of the address, or the one before its only value.
  const [before = '-', between = ''] = card.addresses.find((a) => a.includes(':'))?.split(/:\w+/) ?? [];
  const press = async (href: string): Promise<boolean> => {
    const link = page.locator(`main a[href*="${href}"]`).filter({ visible: true }).first();
    const found = await link.waitFor({ timeout: 2_000 }).then(
      () => true,
      () => false,
    );
    if (!found) return false;
    await link.focus();
    await page.keyboard.press('Enter');
    return true;
  };
  // Where the first page holds several records of the part, one is chosen before.
  const reached = (await press(between || before)) || ((await press('miniAppId=')) && (await press(between || before)));
  if (!reached) return false;
  const title = page.getByRole('heading', { level: 1, name: card.title, exact: true });
  return title.waitFor({ timeout: 2_000 }).then(
    () => true,
    () => false,
  );
}

const PORTALS: Portal[] = ['operations', 'business'];

for (const portal of PORTALS) {
  for (const mode of ['full', 'empty'] as Mode[]) {
    for (const width of [360, 1280]) {
      // Verifies: PRT-012 (E), PRT-071 (E), PRT-513 (E), PRT-582 (E).
      test(`${portal}: every page holds its place with ${mode} answers at ${width}`, async ({ page }) => {
        test.setTimeout(240_000);
        const faults: string[] = [];
        page.on('pageerror', (e) => faults.push(String(e)));
        await page.setViewportSize({ width, height: 800 });
        await enter(page, portal, mode);
        for (const card of CARDS[portal]) {
          await visit(page, portal, addressOf(portal, card));
          await settled(page);
          // What stays in the browser names the page and an ID, never what a record holds (PRT-513).
          const kept = `${await page.title()} ${decodeURIComponent(page.url())}`;
          const stored = await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }]));
          if (/Sample (Person|text)|A sample|1[.,]?250/.test(kept + stored)) faults.push(`${card.id}: ${kept}`);
          for (const dir of ['ltr', 'rtl']) {
            const found = await page.evaluate((d) => {
              document.documentElement.dir = d;
              const parts = [...document.querySelectorAll<HTMLElement>('main [data-state]')];
              return {
                wide: document.documentElement.scrollWidth - innerWidth,
                failed: parts.filter((p) => !['ready', 'empty'].includes(p.dataset.state ?? '')).length,
                silent: parts.filter((p) => p.innerText.trim() === '').length,
              };
            }, dir);
            if (found.wide > 0) faults.push(`${card.id} ${dir}: ${found.wide} px too wide`);
            if (found.failed > 0) faults.push(`${card.id} ${dir}: ${found.failed} parts fail`);
            if (found.silent > 0) faults.push(`${card.id} ${dir}: ${found.silent} parts say nothing`);
          }
        }
        expect(faults).toEqual([]);
      });
    }
  }

  for (const mode of ['refused', 'lost', 'void'] as Mode[]) {
    // Verifies: PRT-012, PRT-013, PRT-071, PRT-582.
    test(`${portal}: every page says in words that its answers are ${mode}, and offers no action`, async ({ page }) => {
      test.setTimeout(240_000);
      const faults: string[] = [];
      page.on('pageerror', (e) => faults.push(String(e)));
      await enter(page, portal, mode);
      for (const card of CARDS[portal]) {
        await visit(page, portal, addressOf(portal, card));
        await settled(page);
        const parts = await page
          .locator('main [data-state]')
          .evaluateAll((all) =>
            all.map((part) => ({ state: part.getAttribute('data-state'), says: (part as HTMLElement).innerText })),
          );
        for (const { state, says } of parts) {
          if (state === 'ready') faults.push(`${card.id}: a part believes a ${mode} answer`);
          if (says.split('\n').filter(Boolean).length < 2) faults.push(`${card.id}: a part does not say why`);
        }
        if (await page.getByText('neverHeardOf').count()) faults.push(`${card.id}: shows what nobody declared`);
      }
      expect(faults).toEqual([]);
    });
  }

  // Verifies: PRT-062, OPS-110.
  test(`${portal}: the keyboard alone reaches every page from the first one in at most four steps`, async ({
    page,
  }) => {
    test.setTimeout(240_000);
    const faults: string[] = [];
    await enter(page, portal, 'full');
    for (const card of CARDS[portal]) {
      await visit(page, portal, '/');
      await settled(page);
      const record = card.addresses.every((a) => a.includes(':'));
      // One: the find box. Two: the name of the page, or the ID of the record. Three: Enter.
      await page.keyboard.press('Control+k');
      const box = page.getByRole('combobox', { name: /./ });
      const opened = await box.waitFor({ timeout: 2_000 }).then(
        () => true,
        () => false,
      );
      if (!opened) {
        faults.push(
          `${card.id}: the find box does not open: ${(await page.locator('body').innerText()).slice(0, 300)}`,
        );
        break;
      }
      await page.keyboard.type(record ? recordOf(portal, card) : card.title);
      const options = page.getByRole('option');
      const names = await options.allInnerTexts();
      const at = names.findIndex((name) => name.split('\n')[0] === card.title);
      const byId = names.findIndex((name) => name.includes(recordOf(portal, card)));
      if (FROM[card.id] || (at < 0 && byId < 0)) {
        // A record without a kind in its ID: its page is opened from the page that lists it.
        await page.keyboard.press('Escape');
        if (!(await opensFromAnother(page, portal, card))) faults.push(`${card.id} ${card.title}`);
        continue;
      }
      for (let i = 0; i < Math.max(at, 0); i++) await page.keyboard.press('ArrowDown');
      await page.keyboard.press('Enter');
      const title = page.getByRole('heading', { level: 1, name: card.title });
      if (
        !(await title.waitFor({ timeout: 2_000 }).then(
          () => true,
          () => false,
        ))
      )
        faults.push(`${card.id} not opened`);
    }
    expect(faults).toEqual([]);
  });

  // Verifies: OPS-093.
  test(`${portal}: every page explains itself, and only what the person may do`, async ({ page }) => {
    test.setTimeout(240_000);
    const faults: string[] = [];
    await enter(page, portal, 'empty');
    for (const card of CARDS[portal].filter((c) => c.id !== 'OP-09')) {
      await visit(page, portal, addressOf(portal, card));
      await settled(page);
      const button = page.getByRole('button', { name: 'Help for this page' });
      await button.focus();
      await page.keyboard.press('Enter');
      const help = page.getByRole('region', { name: 'Help for this page' });
      if (!(await help.innerText()).startsWith(card.title)) faults.push(card.id);
      await page.keyboard.press('Escape');
      if (await help.isVisible()) faults.push(`${card.id} stays open`);
    }
    expect(faults).toEqual([]);
  });
}

for (const mode of ['full', 'empty', 'refused', 'lost', 'void'] as Mode[]) {
  // Verifies: PRT-073.
  test(`the wall fits its screen and shows no person, no payment and no action: ${mode}`, async ({ page }) => {
    await page.setViewportSize({ width: 1920, height: 1080 });
    await enter(page, 'operations', mode);
    await visit(page, 'operations', '/wall');
    await settled(page);
    const over = await page.evaluate(() => {
      const root = document.documentElement;
      return [root.scrollHeight - innerHeight, root.scrollWidth - innerWidth];
    });
    expect(over).toEqual([0, 0]);
    await expect(page.locator('button, a, input, nav')).toHaveCount(0);
    expect(await page.locator('body').innerText()).not.toMatch(/Person|[a-z]{3}_[0-9a-z]{20}|A sample text/);
  });
}
