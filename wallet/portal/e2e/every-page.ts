// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Both portals as one list of pages, with answers made from the tables of their interfaces. */
import type { Page } from '@playwright/test';
import { PAGES as BUSINESS } from '../business/src/pages.gen';
import {
  operationOf as businessOperation,
  wire as businessWire,
  guard as company_,
  engine,
} from '../business/src/tables';
import { maker } from '../kit/test/made';
import { operationOf as staffOperation } from '../operations/src/client';
import { pagesOf as staffPages } from '../operations/src/engine';
import * as staff from '../operations/src/guard';
import { fieldsOf, fits, statesOf } from '../operations/src/wire';
import { Refuse, roles, world } from '../operations/test/standin';
import * as company from './business';
import { URL as STAFF_URL, signIn, visit as staffVisit, standIn } from './operations';

export type Mode = 'full' | 'empty' | 'refused' | 'lost' | 'void';
export type Portal = 'operations' | 'business';
type Card = (typeof BUSINESS)[number];

const RECORD = '01m8qedc00e008000000000001';
const UUID = '00000000-0000-4000-8000-000000000001';
const made = {
  business: maker(businessWire),
  operations: maker({ fieldsOf, statesOf, fits }),
};
const all = {
  business: new Set(company.ALL),
  operations: new Set([...roles().values()].flatMap((set) => [...set])),
};

export const CARDS: Record<Portal, readonly Card[]> = {
  // The sign-in and the choice of a company are left before any page opens.
  business: BUSINESS.filter((card) => !['BP-01', 'BP-02'].includes(card.id)),
  operations: staff.PORTAL_PAGES.filter((card) => card.who !== 'nobody'),
};
const operationOf = (portal: Portal) => (portal === 'business' ? businessOperation : staffOperation);

/** The kind of record that a page is about, from the reads of its card. */
export function recordOf(portal: Portal, card: Card): string {
  const find = portal === 'business' ? engine.pagesOf : staffPages;
  const guard = portal === 'business' ? company_ : staff;
  const ids = [...PREFIXES.map((prefix) => `${prefix}_${RECORD}`), UUID];
  const opened = (id: string) => guard.open(guard.addressOf(id, all[portal]) ?? '-', all[portal]);
  const own = ids.find((id) => find(id, all[portal]).some((p) => p.page === card.id));
  const named = ids.find((id) => {
    const found = opened(id);
    return found.kind === 'page' && found.match.card.id === card.id;
  });
  return own ?? named ?? `pty_${RECORD}`;
}
const PREFIXES = (
  'pty wal crd lon sav inv ord sup col fil cmp dsp frp mov lac jnl biz agt mna ptn cas chg stb rpt ' +
  'cnv cfg mig stf app nte bil est sto apr blk msg qte ver exc ntc rec'
).split(' ');

export const addressOf = (portal: Portal, card: Card): string =>
  (card.addresses[0] ?? '/').replace(':kind', 'identity_review').replace(/:\w+/g, recordOf(portal, card));

/** What every read of the cards answers in one mode. */
function answers(portal: Portal, mode: Mode): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  const signIn = /^(identity|staff)\.(\w*SignIn|GetChallenge|RenewToken|SwitchRole|SignOut)$/;
  for (const card of CARDS[portal]) {
    for (const { op } of card.calls) {
      const operation = operationOf(portal)(op);
      if (!operation || signIn.test(op) || operation.effect !== 'READS') continue;
      if (portal === 'business' && ['party.ListRelations', 'party.GetMasked'].includes(op)) continue;
      const name = portal === 'business' ? `${operation.service.split('.').at(-1)}/${op.split('.')[1]}` : op;
      if (mode === 'full') out[name] = made[portal](operation.output);
      if (mode === 'empty') out[name] = {};
      if (mode === 'refused') out[name] = new Refuse('WLT-0010');
      if (mode === 'lost') out[name] = null;
      if (mode === 'void') out[name] = { neverHeardOf: true };
    }
  }
  return out;
}

export async function enter(page: Page, portal: Portal, mode: Mode) {
  if (portal === 'business') {
    await company.open(page, [...all.business], answers(portal, mode));
    return company.enter(page);
  }
  const state = world(all.operations);
  for (const [op, answer] of Object.entries(answers(portal, mode))) state.answers.set(op, answer);
  await standIn(page, state);
  await page.goto(STAFF_URL);
  await signIn(page);
}

export async function visit(page: Page, portal: Portal, path: string) {
  await (portal === 'business' ? company.visit(page, path) : staffVisit(page, path));
  // Until the page is drawn anew, everything that is read belongs to the one before.
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
}

/** The open page has read everything that it reads. */
export const settled = (page: Page) =>
  page.waitForFunction(() => document.querySelector('h1') && !document.querySelector('main [data-state="loading"]'));
