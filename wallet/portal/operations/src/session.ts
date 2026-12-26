// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The session of one tab: browser key, token and rights in memory only. Rights are taken anew with
 * each renewal; while none came, nothing that needs one is shown.
 */
import { Client, newSessionKey, type Transport } from './client';
import type { Record_ } from './wire';

/** Renewal often enough that an ended right leaves the page within 10 s (PRT-005). */
export const RENEW_EVERY = 8_000;
/** `staff.idleLife` cannot be read by the portal: the shortest value that it allows. */
export const IDLE_LIFE = 5 * 60_000;

export type Assertion = {
  credentialId: string;
  nonce: string;
  authenticatorData: string;
  clientDataJson: string;
  signature: string;
};
export type AskKey = (challenge: string) => Promise<Assertion | null>;
export type Signed = { client: Client; person: string; sessionId: string; rights: ReadonlySet<string> };

export const base64 = (bytes: Uint8Array): string => btoa(String.fromCharCode(...bytes));
export const fromBase64 = (text: string): Uint8Array<ArrayBuffer> =>
  Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0));

const rightsOf = (value: Record_): ReadonlySet<string> =>
  new Set(Array.isArray(value.rights) ? value.rights.filter((r): r is string => typeof r === 'string') : []);

export async function signIn(transport: Transport, ask: AskKey): Promise<Signed | { fault: string }> {
  const key = await newSessionKey();
  const client = new Client(key, transport);
  const browserKey = base64(new Uint8Array(await crypto.subtle.exportKey('raw', key.publicKey)));
  const begun = await client.call('staff.BeginSignIn', { browserKey });
  if (begun.kind !== 'ok') return { fault: faultOf(begun) };
  const { challenge, ceremonyId } = begun.value;
  if (typeof challenge !== 'string' || typeof ceremonyId !== 'string') return { fault: 'Sign-in is not possible.' };
  const signature = await ask(challenge).catch(() => null);
  if (!signature) return { fault: 'The key was not used.' };
  const done = await client.call('staff.FinishSignIn', { ceremonyId, signature });
  if (done.kind !== 'ok') return { fault: faultOf(done) };
  const { token, session } = done.value;
  const view = typeof session === 'object' && session !== null && !Array.isArray(session) ? session : {};
  if (typeof token !== 'string' || typeof view.id !== 'string' || typeof view.personId !== 'string') {
    return { fault: 'Sign-in is not possible.' };
  }
  client.signedIn(token);
  return { client, person: view.personId, sessionId: view.id, rights: rightsOf(done.value) };
}

const faultOf = (outcome: { kind: string; refusal?: { text: string; code: string } }): string =>
  outcome.refusal ? `${outcome.refusal.text} ${outcome.refusal.code}` : 'Sign-in is not possible at the moment.';

/** One renewal: the new rights, `ended` where the server refuses, or `unknown`. */
export async function renew(signed: Signed): Promise<ReadonlySet<string> | 'ended' | 'unknown'> {
  const found = await signed.client.call('staff.RenewToken', { sessionId: signed.sessionId });
  if (found.kind === 'refused') return 'ended';
  if (found.kind === 'unknown' || typeof found.value.token !== 'string') return 'unknown';
  signed.client.signedIn(found.value.token);
  return rightsOf(found.value);
}

export const same = (a: ReadonlySet<string>, b: ReadonlySet<string>): boolean =>
  a.size === b.size && [...a].every((right) => b.has(right));

export const securityKey: AskKey = async (challenge) => {
  const found = await navigator.credentials.get({
    publicKey: { challenge: fromBase64(challenge), rpId: location.hostname, userVerification: 'required' },
  });
  if (!(found instanceof PublicKeyCredential) || !(found.response instanceof AuthenticatorAssertionResponse))
    return null;
  const { response } = found;
  const text = (part: ArrayBuffer) => base64(new Uint8Array(part));
  return {
    credentialId: text(found.rawId),
    nonce: challenge,
    authenticatorData: text(response.authenticatorData),
    clientDataJson: text(response.clientDataJSON),
    signature: text(response.signature),
  };
};
