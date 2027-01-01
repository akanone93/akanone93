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

/** The kind of the content of each operation. The module `operations` names it by the same rules. */
const KINDS: readonly [RegExp, string][] = [
  [/^config\./, 'config'],
  [/^pricing\./, 'policy'],
  [/^migration\./, 'rebuild'],
  [/^settlement\.(?!ResolveException$)/, 'batch'],
  [/\.Reverse/, 'reversal'],
  [/\.(Lift|Unblock|Resume)/, 'stop_lift'],
];
export const kindOf = (op: string): string => KINDS.find(([rule]) => rule.test(op))?.[1] ?? 'resolution';

/** How deep members stand inside each other. */
const DEEPEST = 8;
const plain = (value: Value): string | null =>
  value === null || typeof value === 'object' || value === '' ? null : String(value);

function add(form: Map<string, string | string[]>, path: string, value: Value, depth: number): boolean {
  if (depth === 0) return false;
  const isObject = (one: Value): one is Record_ => typeof one === 'object' && one !== null && !Array.isArray(one);
  if (isObject(value)) {
    const members = Object.entries(value);
    return (
      (members.length > 0 || path === '') &&
      members.every(([n, v]) => n !== '' && !n.includes('.') && add(form, path ? `${path}.${n}` : n, v, depth - 1))
    );
  }
  if (Array.isArray(value)) {
    if (value.length === 0) return false;
    if (value.every(isObject)) return value.every((one, at) => add(form, `${path}.${at}`, one, depth - 1));
    const texts = value.map(plain);
    if (texts.includes(null)) return false;
    form.set(path, texts as string[]);
    return true;
  }
  const text = plain(value);
  if (text === null) return false;
  form.set(path, text);
  return true;
}

/**
 * The complete content of an operation: its request, with a member inside another one named by its path.
 * Null for a request with an empty member. Every door makes the same form of the call that it gets.
 */
export function formOf(request: Record_): string | null {
  const form = new Map<string, string | string[]>();
  return add(form, '', request, DEEPEST) ? write(form) : null;
}

/**
 * The offer of an action that signs directly: the complete content is the request itself. What it does
 * to the protections cannot be known here, so the strictest is said.
 */
export async function directOffer(op: string, request: Record_, now: number): Promise<Offer | null> {
  const content = formOf(request);
  if (content === null) return null;
  const found = Object.entries(request).find(([name]) => /(Id|^ref)$/.test(name) && name !== 'viewId')?.[1];
  const reference = typeof found === 'string' ? found : op;
  const version = typeof request.etag === 'string' ? `${reference}:${request.etag}` : reference;
  const times = { notBefore: new Date(now).toISOString(), expires: new Date(now + LIFE_OF_A_DIRECT).toISOString() };
  const members = { kind: kindOf(op), op, ref: version, effect: 'loosens', ...times };
  return { statement: await statementOf(members, content), content };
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

/** Base64 of the server as base64url. */
const unpadded = (value: Value | undefined): string =>
  text(value).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');

/**
 * The header of a call that carries out a signed change: that of the person who has prepared it, then one
 * that approves it, from the safety console where there is one. Null while a signature is missing.
 */
export async function signaturesOf(change: Record_): Promise<string | null> {
  const offer = await offerOf(change);
  const all = (Array.isArray(change.signatures) ? change.signatures : []) as Record_[];
  const first = all.find((one) => one.personId === change.preparedBy);
  const others = all.filter((one) => one.personId !== change.preparedBy);
  const second = others.find((one) => one.origin === 'STAFF_SIGNATURE_ORIGIN_CONSOLE') ?? others[0];
  if (!offer || !first || !second) return null;
  const header = [first, second].map((one) => {
    const evidence = one.evidence as Record_;
    return signatureHeader({
      content: offer.statement,
      nonce: unpadded(evidence.nonce),
      credential: unpadded(evidence.credentialId),
      authenticator_data: unpadded(evidence.authenticatorData),
      client_data_json: unpadded(evidence.clientDataJson),
      signature: unpadded(evidence.signature),
    });
  });
  return header.join(',');
}

/** The member `signature` of `staff.SignChange`. */
export const signatureOf = (signed: Signed): Record_ => ({
  credentialId: padded(signed.credential),
  nonce: padded(signed.nonce),
  authenticatorData: padded(signed.authenticator_data),
  clientDataJson: padded(signed.client_data_json),
  signature: padded(signed.signature),
});
