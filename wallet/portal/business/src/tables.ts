// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The business portal's client, addresses and reader of parts, from its own generated tables. A marked
 * operation cannot leave through the client of a page: only the approval sheet may carry one (PRT-520).
 */
import { type Outcome, operationIn, Client as PortalClient, type Transport } from '@wallet/portal-kit/engine/client';
import { engineOf } from '@wallet/portal-kit/engine/engine';
import { guardOf } from '@wallet/portal-kit/engine/guard';
import { inputsFor } from '@wallet/portal-kit/engine/inputs';
import { listsOf } from '@wallet/portal-kit/engine/lists';
import { type Record_, wireOf } from '@wallet/portal-kit/engine/wire';
import { ENUMS, MESSAGES, OPERATIONS } from './client.gen';
import { ERRORS } from './errors.gen';
import { NAVIGATION, OPENS, OPENS_RECORD } from './navigation';
import { PAGES } from './pages.gen';
import { OPENED_BY } from './rights.gen';

export const wire = wireOf({ messages: MESSAGES, enums: ENUMS });
export const operationOf = (name: string) => operationIn(OPERATIONS, name);

/** The sign-in and the session: no card names them, and no phone is asked. */
const SIGN_IN: ReadonlySet<string> = new Set(
  ['StartSignIn', 'GetChallenge', 'CompleteSignIn', 'RenewToken', 'SwitchRole', 'SignOut'].map((n) => `identity.${n}`),
);

/** Whether the person has to confirm it on the phone: by its declaration, or by a mark of a card. */
export function marked(op: string): boolean {
  if (SIGN_IN.has(op)) return false;
  const declared = operationOf(op)?.approval;
  return declared !== 'NONE' || PAGES.some((c) => c.calls.some((x) => x.op === op && x.cls?.startsWith('phone')));
}

/** "The rights of this user" is not the question here: without evidence nothing is approved. */
const NEEDS_PHONE = 'WLT-0012';

export class Client extends PortalClient {
  constructor(key: CryptoKeyPair, transport: Transport) {
    super(key, transport, { operationOf, fits: wire.fits, errors: ERRORS, signIn: SIGN_IN });
  }

  override call(op: string, request: Record_, idempotency?: string): Promise<Outcome> {
    // A stop and keeping a stop need the session only (BUS-003), and are declared so.
    if (!marked(op)) return super.call(op, request, idempotency);
    const [, text] = ERRORS[NEEDS_PHONE] ?? ['', 'This needs your phone.'];
    const refusal = { code: NEEDS_PHONE, text, operation: op, at: new Date().toISOString(), reference: '' };
    return Promise.resolve({ kind: 'refused', refusal });
  }
}

export const guard = guardOf({ pages: PAGES, navigation: NAVIGATION, opensId: OPENS, opensRecord: OPENS_RECORD });
export const lists = listsOf(operationOf, wire);
export const inputsOf = inputsFor(operationOf, wire);
export const engine = engineOf({
  operationOf,
  fieldsOf: wire.fieldsOf,
  statesOf: wire.statesOf,
  blockOf: lists.blockOf,
  pages: PAGES,
  openedBy: OPENED_BY,
  ownRule: 'mer_',
  kinds: { 'BP-53': 'sto', 'BP-59': 'sto' },
  // The own sessions and phones belong to every signed-in person; every other unnamed call to nobody.
  opensUnnamed: (op) => op.startsWith('identity.'),
});
