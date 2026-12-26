// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The content that staff sign (proofs §4), built by the page from the change that it shows. No text of
 * the server is ever signed as it comes: the digest is computed here from the complete content.
 */
import { write } from '@wallet/portal-kit/canonical';
import type { Record_, Value } from './wire';

export const LIFE_OF_A_DIRECT = 5 * 60_000;

const utf8 = new TextEncoder();
const url = (bytes: Uint8Array): string =>
  btoa(String.fromCharCode(...bytes))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', '');

export async function sha256(text: string): Promise<Uint8Array> {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', utf8.encode(text)));
}

export type Members = {
  kind: string;
  op: string;
  ref: string;
  effect: string;
  notBefore: string;
  expires: string;
  amount?: string;
  currency?: string;
  to?: string;
};

/** The canonical statement over this complete content. */
export async function statementOf(members: Members, content: string): Promise<string> {
  const { notBefore, expires, ...rest } = members;
  const all = { ...rest, not_before: notBefore, expires, digest: url(await sha256(content)) };
  return write(new Map(Object.entries(all).filter((entry): entry is [string, string] => !!entry[1])));
}

const text = (value: Value | undefined): string => (typeof value === 'string' ? value : '');
const code = (value: Value | undefined, prefix: string): string => text(value).replace(prefix, '').toLowerCase();

export type Offer = { statement: string; content: string };

/** The offer of a change; null where something is missing or the digest is not that of the content. */
export async function offerOf(change: Record_): Promise<Offer | null> {
  let content: string;
  try {
    const bytes = Uint8Array.from(atob(text(change.content)), (c) => c.charCodeAt(0));
    content = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  } catch {
    return null;
  }
  // The answer names the digest in hexadecimal; it has to be that of the content shown.
  const hex = [...(await sha256(content))].map((b) => b.toString(16).padStart(2, '0')).join('');
  const money = typeof change.amount === 'object' && !Array.isArray(change.amount) ? change.amount : null;
  const members: Members = {
    kind: code(change.kind, 'STAFF_CHANGE_KIND_'),
    op: text(change.op),
    ref: text(change.ref),
    effect: code(change.effect, 'STAFF_CHANGE_EFFECT_'),
    notBefore: text(change.preparedAt),
    expires: text(change.expiresAt),
    amount: text(money?.minorUnits),
    currency: text(money?.currencyCode),
    to: text(change.to),
  };
  const needed = [members.kind, members.op, members.ref, members.effect, members.notBefore, members.expires];
  if (hex !== change.digest || needed.includes('')) return null;
  return { statement: await statementOf(members, content), content };
}

/** The kind of a signature that goes beside a call. An operation without a known kind is not signed. */
const KINDS: readonly [RegExp, string][] = [
  [/^config\./, 'config'],
  [/^pricing\.|^risk\.(Activate|Publish)/, 'policy'],
  [/^ledger\.\w*Adjustment/, 'adjustment'],
  [/^settlement\.\w*Batch/, 'batch'],
  [/^movement\.Resolve$/, 'resolution'],
  [/\.Reverse\w*$/, 'reversal'],
  [/^(staff\.|identity\.UnblockAccess$)/, 'access'],
  [/^trust\.Lift/, 'stop_lift'],
];
export const kindOf = (op: string): string | null => KINDS.find(([rule]) => rule.test(op))?.[1] ?? null;

/**
 * The offer of an action that signs directly: the complete content is the request itself. What it does
 * to the protections cannot be known here, so the strictest is said.
 */
export async function directOffer(op: string, request: Record_, now: number): Promise<Offer | null> {
  const kind = kindOf(op);
  const members = Object.entries(request);
  const reference = members.find(([name]) => /(Id|^ref)$/.test(name) && name !== 'viewId')?.[1];
  if (!kind || typeof reference !== 'string' || !members.every(([, v]) => typeof v === 'string' && v !== ''))
    return null;
  const content = write(new Map(members as [string, string][]));
  const version = typeof request.etag === 'string' ? `${reference}:${request.etag}` : reference;
  const times = { notBefore: new Date(now).toISOString(), expires: new Date(now + LIFE_OF_A_DIRECT).toISOString() };
  return { statement: await statementOf({ kind, op, ref: version, effect: 'loosens', ...times }, content), content };
}

export type Signed = {
  content: string;
  nonce: string;
  credential: string;
  authenticator_data: string;
  client_data_json: string;
  signature: string;
};

/** The header `wallet-signatures`: six parts in base64url for each signature. */
export const signatureHeader = (signed: Signed): string =>
  [
    url(utf8.encode(signed.content)),
    signed.nonce,
    signed.credential,
    signed.authenticator_data,
    signed.client_data_json,
    signed.signature,
  ].join(';');

const padded = (value: string): string => {
  const standard = value.replaceAll('-', '+').replaceAll('_', '/');
  return standard.padEnd(Math.ceil(standard.length / 4) * 4, '=');
};

/** The member `signature` of `staff.SignChange`. */
export const signatureOf = (signed: Signed): Record_ => ({
  credentialId: padded(signed.credential),
  nonce: padded(signed.nonce),
  authenticatorData: padded(signed.authenticator_data),
  clientDataJson: padded(signed.client_data_json),
  signature: padded(signed.signature),
});
