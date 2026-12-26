// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { operationIn, PATIENCE, Client as PortalClient, type Transport } from '@wallet/portal-kit/engine/client';
import { OPERATIONS } from './client.gen';
import { ERRORS } from './errors.gen';
import { fits } from './wire';

export type { Outcome, Refusal, Transport } from '@wallet/portal-kit/engine/client';
export { base64url, newSessionKey, PATIENCE, passOf } from '@wallet/portal-kit/engine/client';

export const operationOf = (name: string) => operationIn(OPERATIONS, name);

const TABLES = {
  operationOf,
  fits,
  errors: ERRORS,
  signIn: new Set(['staff.BeginSignIn', 'staff.FinishSignIn', 'staff.RenewToken']),
};

export class Client extends PortalClient {
  constructor(key: CryptoKeyPair, transport: Transport) {
    super(key, transport, TABLES);
  }
}

export const browserTransport: Transport = (path, init) =>
  fetch(path, {
    method: 'POST',
    headers: init.headers,
    body: init.body,
    cache: 'no-store',
    credentials: 'omit',
    referrerPolicy: 'no-referrer',
    signal: AbortSignal.timeout(PATIENCE),
  });
