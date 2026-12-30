// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The described pages of the operations portal. */
import { engineOf } from '@wallet/portal-kit/engine/engine';
import { ACCESS } from './access-pages';
import { operationOf } from './client';
import { CONTROL } from './control';
import type { Description } from './describe';
import { PORTAL_PAGES } from './guard';
import { blockOf } from './lists';
import { MONEY } from './money';
import { OWN_WORK } from './own-work';
import { PARTNERS } from './partners';
import { PEOPLE } from './people';
import { PRODUCTS } from './products';
import { OPENED_BY } from './rights.gen';
import { RISK } from './risk';
import { SERVICE } from './service';
import { SETUP } from './setup';
import { SYSTEM } from './system';
import { fieldsOf, statesOf } from './wire';

export { MOST_REQUESTS } from '@wallet/portal-kit/engine/engine';
export const DESCRIPTIONS: readonly Description[] = [
  ...OWN_WORK,
  ...PEOPLE,
  ...MONEY,
  ...RISK,
  ...SERVICE,
  ...PARTNERS,
  ...PRODUCTS,
  ...CONTROL,
  ...SETUP,
  ...SYSTEM,
  ...ACCESS,
];
export const { cardOf, pagesOf, requestOf, askable, opens, visibleReads, load } = engineOf({
  operationOf,
  fieldsOf,
  statesOf,
  blockOf,
  pages: PORTAL_PAGES,
  openedBy: OPENED_BY,
  // Only the own reads of staff that no permission names are for every signed-in person.
  opensUnnamed: (op) => op.startsWith('staff.') && operationOf(op)?.rights.length === 0,
});
