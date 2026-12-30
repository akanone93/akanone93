// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Reads the parts of a described page. A part without its right is left out; each part fails alone. */
import type { Client } from './client';
import type { Description, Read } from './describe';
import { may, type Rights } from './guard';
import type { Card, Operation } from './model';
import { type Part, partOf } from './parts';
import type { Record_, Wire } from './wire';

/** No page asks more than this when it opens (PRT-011); all parts are asked at once. */
export const MOST_REQUESTS = 12;

export type EngineTables = {
  operationOf: (op: string) => Operation | null;
  fieldsOf: Wire['fieldsOf'];
  blockOf: (op: string, chosen: Readonly<Record<string, string>>) => Record_;
  pages: readonly Card[];
  /** Operation to the rights that open it, one of which is enough. */
  openedBy: Readonly<Record<string, string>>;
  /** For an operation that no right names. */
  opensUnnamed: (op: string) => boolean;
};

export function engineOf(portal: EngineTables) {
  const cardOf = (id: string): Card | undefined => portal.pages.find((card) => card.id === id);

  /** The request of a read from the address: only members that the operation has. */
  function requestOf(op: string, params: Readonly<Record<string, string>>): Record_ {
    const fields = portal.fieldsOf(portal.operationOf(op)?.input ?? '') ?? new Map();
    const id = params.id;
    const out: Record_ = {};
    for (const [name, field] of fields) {
      const value =
        params[name] ?? (id && /^[a-z]{3}_$/.test(field.rule) && id.startsWith(field.rule) ? id : undefined);
      if (value !== undefined && field.type === 'string' && !field.repeated) out[name] = value;
    }
    return { ...portal.blockOf(op, params), ...out };
  }

  /** Whether a right of the person opens the operation, by the permission tables. */
  function opens(op: string, rights: Rights): boolean {
    const named = portal.openedBy[op];
    if (named !== undefined) return named.split(' ').some((right) => rights.has(right));
    return portal.opensUnnamed(op);
  }

  /** A part or action is shown only if a right of the person opens the operation behind it (PRT-002). */
  function visibleReads(description: Description, rights: Rights): Read[] {
    const open = description.reads.filter((read) => (!read.right || rights.has(read.right)) && opens(read.op, rights));
    return open.slice(0, MOST_REQUESTS);
  }

  /** Calls each visible part at once and reports each as it arrives. */
  async function load(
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

  return { cardOf, requestOf, opens, visibleReads, load };
}
