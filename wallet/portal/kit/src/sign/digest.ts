// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The digest of a content, its short form for people, and the challenge that a security key signs. */

const utf8 = new TextEncoder();
const CROCKFORD = '0123456789ABCDEFGHJKMNPQRSTVWXYZ';
const PURPOSE = utf8.encode('wallet staff 1\0');

export type Bytes = Uint8Array<ArrayBuffer>;

/** Bytes as base64url without padding. */
export function base64url(bytes: Uint8Array): string {
  return btoa(String.fromCharCode(...bytes))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', '');
}

/** Bytes of a base64url text; null for padding, another alphabet or bits that nobody can have written. */
export function fromBase64url(text: string): Bytes | null {
  if (!/^[A-Za-z0-9_-]*$/.test(text) || text.length % 4 === 1) return null;
  const bytes = Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0));
  return base64url(bytes) === text ? bytes : null;
}

/** SHA-256 of a content exactly as it is written. The page shows and signs this text and no other. */
export async function digestOf(content: string): Promise<string> {
  return base64url(new Uint8Array(await crypto.subtle.digest('SHA-256', utf8.encode(content))));
}

/** The first 80 bits of a digest as four groups of four characters; null if it is no digest. */
export function fingerprint(digest: string): string[] | null {
  const bytes = fromBase64url(digest);
  if (bytes?.length !== 32) return null;
  const bits = [...bytes.subarray(0, 10)].map((byte) => byte.toString(2).padStart(8, '0')).join('');
  const letters = (bits.match(/.{5}/g) ?? []).map((five) => CROCKFORD.charAt(Number.parseInt(five, 2))).join('');
  return letters.match(/.{4}/g);
}

/** What the security key signs: purpose, a nonce of 32 bytes and the statement, bound in one hash. */
export async function challengeOf(nonce: Uint8Array, statement: string): Promise<Bytes> {
  if (nonce.length !== 32) throw new RangeError('a nonce has 32 bytes');
  const content = utf8.encode(statement);
  const all = new Uint8Array(PURPOSE.length + nonce.length + content.length);
  all.set(PURPOSE);
  all.set(nonce, PURPOSE.length);
  all.set(content, PURPOSE.length + nonce.length);
  return new Uint8Array(await crypto.subtle.digest('SHA-256', all));
}
