// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The Connect protocol as JSON over fetch. Each request carries a pass signed by the browser key
 * (contracts/proofs.md §2.4). The key cannot be exported; key and token live in memory only.
 */
import type { Card, Operation } from './model';
import type { Record_, Wire } from './wire';

export type Refusal = { code: string; text: string; operation: string; at: string; reference: string };
export type Outcome =
  | { kind: 'ok'; value: Record_; at: string }
  | { kind: 'refused'; refusal: Refusal }
  /** Nobody knows what happened; only the same request with the same key may follow. */
  | { kind: 'unknown'; at: string };

export type Transport = (path: string, init: { headers: Record<string, string>; body: string }) => Promise<Response>;

const utf8 = new TextEncoder();
const UNSURE = new Set(['unavailable', 'deadline_exceeded', 'internal', 'unknown', 'canceled', 'data_loss']);
export const PATIENCE = 10_000;

export function base64url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', '');
}

/** Whether a text holds a private key: by the header of a PEM or OpenSSH file, or a private JWK member. */
export function holdsPrivateKey(value: unknown): boolean {
  if (typeof value === 'string') {
    return /PRIVATE KEY(-| BLOCK)|"d"\s*:\s*"[\w-]{40,}|^PuTTY-User-Key-File/m.test(value) || encodedKey(value);
  }
  return typeof value === 'object' && value !== null && Object.values(value).some(holdsPrivateKey);
}

/** The same header where a field holds bytes in base64. */
function encodedKey(text: string): boolean {
  if (text.length < 24 || text.length % 4 !== 0 || !/^[A-Za-z0-9+/]+={0,2}$/.test(text)) return false;
  return /-----BEGIN [A-Z ]*PRIVATE KEY/.test(atob(text));
}

export const REPLACE_KEY = 'This is a private key. It was not sent. Replace this key, because it was copied.';

/** The row of an operation in a generated table. */
export function operationIn(table: Readonly<Record<string, string>>, name: string): Operation | null {
  const row = table[name];
  if (row === undefined) return null;
  const [input = '', output = '', service = '', approval = '', effect = '', ...rights] = row.split(' ');
  return { input, output, service, approval, effect, rights };
}

/** What a client knows of its portal. `signIn` are the calls that need no card and no key of the caller. */
export type ClientTables = {
  operationOf: (name: string) => Operation | null;
  fits: Wire['fits'];
  errors: Readonly<Record<string, readonly [string, string]>>;
  signIn: ReadonlySet<string>;
};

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

type Errors = ClientTables['errors'];

function refusal(errors: Errors, operation: string, code: string, reference: string): Outcome {
  const [, text] = errors[code] ?? ['', 'The request was refused.'];
  return { kind: 'refused', refusal: { code, text, operation, at: new Date().toISOString(), reference } };
}

/** What a refusal of the server means. Its own words are never shown: only the code is taken. */
function failed(errors: Errors, operation: string, acts: boolean, body: unknown, reference: string): Outcome {
  const { code, message } = (typeof body === 'object' && body !== null ? body : {}) as Record<string, unknown>;
  const wallet = typeof message === 'string' ? message.match(/WLT-\d{4}/)?.[0] : undefined;
  const unsure = typeof code !== 'string' || UNSURE.has(code) || wallet === 'WLT-0008';
  if (acts && unsure) return { kind: 'unknown', at: new Date().toISOString() };
  return refusal(errors, operation, wallet ?? '', reference);
}

export type Beside = { signatures?: string; reason?: string };

export class Client {
  private token = '';
  /** Set when the portal is too old to change anything. */
  frozen = false;

  constructor(
    private readonly key: CryptoKeyPair,
    private readonly transport: Transport,
    private readonly tables: ClientTables,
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
      const named = card.calls.some((call) => call.op === op) || this.tables.signIn.has(op);
      return named
        ? this.call(op, request, idempotency)
        : Promise.resolve(refusal(this.tables.errors, op, 'WLT-0005', ''));
    };
  }

  /** `beside` goes with the call and not in it: the signatures of staff and the reason as a code. */
  async call(op: string, request: Record_, idempotency?: string, beside: Beside = {}): Promise<Outcome> {
    const { operationOf, fits, errors } = this.tables;
    const found = operationOf(op);
    if (!found || !fits(found.input, request)) return refusal(errors, op, 'WLT-0002', '');
    if (holdsPrivateKey(request)) {
      const refused = { code: '', text: REPLACE_KEY, operation: op, at: new Date().toISOString(), reference: '' };
      return { kind: 'refused', refusal: refused };
    }
    const acts = found.effect !== 'READS';
    // One key for one intention: a change without one is a fault of the page and is not sent.
    if (acts && !this.tables.signIn.has(op) && !idempotency) return refusal(errors, op, 'WLT-0002', '');
    if (this.frozen && acts && !this.tables.signIn.has(op)) return refusal(errors, op, 'WLT-0005', '');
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
    if (beside.signatures) headers['wallet-signatures'] = beside.signatures;
    if (beside.reason) headers['wallet-reason'] = beside.reason;
    try {
      const answer = await this.transport(`/${found.service}/${op.split('.')[1]}`, { headers, body });
      const value: unknown = await answer.json();
      if (!answer.ok) return failed(errors, op, acts, value, reference);
      if (fits(found.output, value)) return { kind: 'ok', value, at: new Date().toISOString() };
    } catch {
      // No answer, or one that cannot be read.
    }
    return acts ? { kind: 'unknown', at: new Date().toISOString() } : refusal(errors, op, 'WLT-0001', reference);
  }
}
