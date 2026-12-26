// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The Connect protocol as JSON over fetch. Each request carries a pass signed by the browser key
 * (contracts/proofs.md §2.4). The key cannot be exported; key and token live in memory only.
 */
import { OPERATIONS } from './client.gen';
import { ERRORS } from './errors.gen';
import type { Card, Operation } from './model';
import { fits, type Record_ } from './wire';

export type Refusal = { code: string; text: string; operation: string; at: string; reference: string };
export type Outcome =
  | { kind: 'ok'; value: Record_; at: string }
  | { kind: 'refused'; refusal: Refusal }
  /** Nobody knows what happened; only the same request with the same key may follow. */
  | { kind: 'unknown'; at: string };

export type Transport = (path: string, init: { headers: Record<string, string>; body: string }) => Promise<Response>;

const utf8 = new TextEncoder();
const UNSURE = new Set(['unavailable', 'deadline_exceeded', 'internal', 'unknown', 'canceled', 'data_loss']);
const SIGN_IN = new Set(['staff.BeginSignIn', 'staff.FinishSignIn', 'staff.RenewToken']);
export const PATIENCE = 10_000;

export function base64url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', '');
}

export function operationOf(name: string): Operation | null {
  const row = OPERATIONS[name];
  if (row === undefined) return null;
  const [input = '', output = '', service = '', approval = '', effect = '', ...rights] = row.split(' ');
  return { input, output, service, approval, effect, rights };
}

export const newSessionKey = (): Promise<CryptoKeyPair> =>
  crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, false, ['sign', 'verify']);

/** The pass of one request: canonical text with the members sorted by name. */
export async function passOf(key: CryptoKeyPair, token: string, op: string, body: string): Promise<string> {
  const bh = base64url(new Uint8Array(await crypto.subtle.digest('SHA-256', utf8.encode(body))));
  const iat = new Date().toISOString();
  const nonce = base64url(crypto.getRandomValues(new Uint8Array(16)));
  const signed: Record<string, string> = token ? { bh, iat, nonce, op, token } : { bh, iat, nonce, op };
  const bytes = utf8.encode(`wallet pass 1\0${JSON.stringify(signed)}`);
  const sig = await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, key.privateKey, bytes);
  const shown = base64url(new Uint8Array(await crypto.subtle.exportKey('raw', key.publicKey)));
  const all = { ...signed, key: shown, sig: base64url(new Uint8Array(sig)) };
  return JSON.stringify(Object.fromEntries(Object.entries(all).sort(([a], [b]) => (a < b ? -1 : 1))));
}

function refusal(operation: string, code: string, reference: string): Outcome {
  const [, text] = ERRORS[code] ?? ['', 'The request was refused.'];
  return { kind: 'refused', refusal: { code, text, operation, at: new Date().toISOString(), reference } };
}

/** What a refusal of the server means. Its own words are never shown: only the code is taken. */
function failed(operation: string, acts: boolean, body: unknown, reference: string): Outcome {
  const { code, message } = (typeof body === 'object' && body !== null ? body : {}) as Record<string, unknown>;
  const wallet = typeof message === 'string' ? message.match(/WLT-\d{4}/)?.[0] : undefined;
  const unsure = typeof code !== 'string' || UNSURE.has(code) || wallet === 'WLT-0008';
  if (acts && unsure) return { kind: 'unknown', at: new Date().toISOString() };
  return refusal(operation, wallet ?? '', reference);
}

export class Client {
  private token = '';
  /** Set when the portal is too old to change anything. */
  frozen = false;

  constructor(
    private readonly key: CryptoKeyPair,
    private readonly transport: Transport,
  ) {}

  signedIn(token: string): void {
    this.token = token;
  }

  /** The session has ended: nothing of it stays. */
  forget(): void {
    this.token = '';
  }

  /** Calls for one page. An operation that its card does not name does not leave the browser. */
  forPage(card: Card) {
    return (op: string, request: Record_, idempotency?: string): Promise<Outcome> => {
      const named = card.calls.some((call) => call.op === op) || SIGN_IN.has(op);
      return named ? this.call(op, request, idempotency) : Promise.resolve(refusal(op, 'WLT-0005', ''));
    };
  }

  async call(op: string, request: Record_, idempotency?: string, signatures?: string): Promise<Outcome> {
    const found = operationOf(op);
    if (!found || !fits(found.input, request)) return refusal(op, 'WLT-0002', '');
    const acts = found.effect !== 'READS';
    // One key for one intention: a change without one is a fault of the page and is not sent.
    if (acts && !SIGN_IN.has(op) && !idempotency) return refusal(op, 'WLT-0002', '');
    if (this.frozen && acts && !SIGN_IN.has(op)) return refusal(op, 'WLT-0005', '');
    const body = JSON.stringify(request);
    // A sign-in is one intention each time it is made.
    const once = idempotency ?? (acts ? crypto.randomUUID() : undefined);
    const reference = once ?? crypto.randomUUID();
    const headers: Record<string, string> = {
      'content-type': 'application/json',
      'connect-protocol-version': '1',
      'wallet-pass': await passOf(this.key, this.token, op, body),
    };
    if (once) headers['idempotency-key'] = once;
    if (signatures) headers['wallet-signatures'] = signatures;
    try {
      const answer = await this.transport(`/${found.service}/${op.split('.')[1]}`, { headers, body });
      const value: unknown = await answer.json();
      if (!answer.ok) return failed(op, acts, value, reference);
      if (fits(found.output, value)) return { kind: 'ok', value, at: new Date().toISOString() };
    } catch {
      // No answer, or one that cannot be read.
    }
    return acts ? { kind: 'unknown', at: new Date().toISOString() } : refusal(op, 'WLT-0001', reference);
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
