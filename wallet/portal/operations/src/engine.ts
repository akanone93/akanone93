// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Reads the parts of a described page. A part without its right is left out; each part fails alone. */
import { ACCESS } from './access-pages';
import { type Client, operationOf } from './client';
import { CONTROL } from './control';
import type { Description, Read } from './describe';
import { may, PORTAL_PAGES, type Rights } from './guard';
import { blockOf } from './lists';
import type { Card } from './model';
import { MONEY } from './money';
import { OWN_WORK } from './own-work';
import { PARTNERS } from './partners';
import { type Part, partOf } from './parts';
import { PEOPLE } from './people';
import { PRODUCTS } from './products';
import { OPENED_BY } from './rights.gen';
import { RISK } from './risk';
import { SERVICE } from './service';
import { SETUP } from './setup';
import { SYSTEM } from './system';
import { fieldsOf, type Record_ } from './wire';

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
/** No page asks more than this when it opens (PRT-011); all parts are asked at once. */
export const MOST_REQUESTS = 12;

export const cardOf = (id: string): Card | undefined => PORTAL_PAGES.find((card) => card.id === id);

/** The request of a read from the address: only members that the operation has. */
export function requestOf(op: string, params: Readonly<Record<string, string>>): Record_ {
  const fields = fieldsOf(operationOf(op)?.input ?? '') ?? new Map();
  const id = params.id;
  const out: Record_ = {};
  for (const [name, field] of fields) {
    const value = params[name] ?? (id && /^[a-z]{3}_$/.test(field.rule) && id.startsWith(field.rule) ? id : undefined);
    if (value !== undefined && field.type === 'string' && !field.repeated) out[name] = value;
  }
  return { ...blockOf(op, params), ...out };
}

/** Whether a right of the person opens the operation, by the permission tables. */
export function opens(op: string, rights: Rights): boolean {
  const named = OPENED_BY[op];
  if (named !== undefined) return named.split(' ').some((right) => rights.has(right));
  // Only the own reads of staff that no permission names are for every signed-in person.
  return op.startsWith('staff.') && operationOf(op)?.rights.length === 0;
}

/** A part or action is shown only if a right of the person opens the operation behind it (PRT-002). */
export function visibleReads(description: Description, rights: Rights): Read[] {
  const open = description.reads.filter((read) => (!read.right || rights.has(read.right)) && opens(read.op, rights));
  return open.slice(0, MOST_REQUESTS);
}

/** Calls each visible part at once and reports each as it arrives. */
export async function load(
  client: Client,
  description: Description,
  rights: Rights,
  params: Readonly<Record<string, string>>,
  arrived: (part: string, state: Part) => void,
): Promise<void> {
  const card = cardOf(description.id);
  if (!card || !may(card, rights)) return;
  const call = client.forPage(card);
  await Promise.all(
    visibleReads(description, rights).map(async (read) => {
      const outcome = await call(read.op, requestOf(read.op, params));
      arrived(read.part, partOf({ state: 'loading' }, outcome, { filtered: false }));
    }),
  );
}
