// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The session of one tab (business-portal.md §2.2): passkey, the organisation with the rights of the
 * relation alone, renewal and end. Key, token and rights live in memory only.
 */
import { newSessionKey, type Transport } from '@wallet/portal-kit/engine/client';
import type { Record_, Value } from '@wallet/portal-kit/engine/wire';
import { Client } from './tables';

/** `business.sessionIdle` cannot be read by the portal: the shortest value that it allows. */
export const IDLE_LIFE = 5 * 60_000;
/** The time left is shown from here on (PRT-514). */
export const WARN = 2 * 60_000;
export const RENEW_EVERY = 8_000;

export type Organisation = { id: string; role: string; name: string; rights: ReadonlySet<string> };
export type Person = { client: Client; partyId: string; choices: readonly { role: string; actingFor: string }[] };
/** `merchantId` is the merchant of the organisation, where it is one. */
export type Signed = Person & { organisation: Organisation; sessionId: string; merchantId: string | null };

export type Passkey = (challenge: string) => Promise<{
  credentialId: string;
  authenticatorData: string;
  clientData: string;
  signature: string;
} | null>;

const record = (value: Value | undefined): Record_ =>
  typeof value === 'object' && value !== null && !Array.isArray(value) ? value : {};
const records = (value: Value | undefined): Record_[] => (Array.isArray(value) ? value.map(record) : []);
const text = (value: Value | undefined): string => (typeof value === 'string' ? value : '');

const FAILED = 'Sign-in is not possible at the moment. The app can approve payments meanwhile.';

export const base64 = (bytes: ArrayBuffer): string => btoa(String.fromCharCode(...new Uint8Array(bytes)));

export async function signIn(transport: Transport, passkey: Passkey): Promise<Person | { fault: string }> {
  const key = await newSessionKey();
  const client = new Client(key, transport);
  const publicKey = base64(await crypto.subtle.exportKey('raw', key.publicKey));
  const begun = await client.call('identity.StartSignIn', { start: { browser: { publicKey } } });
  const sessionId = begun.kind === 'ok' ? text(begun.value.sessionId) : '';
  if (!sessionId) return { fault: FAILED };
  const kind = 'IDENTITY_CHALLENGE_KIND_PASSKEY';
  const challenge = await client.call('identity.GetChallenge', { kind, sessionId });
  if (challenge.kind !== 'ok') return { fault: FAILED };
  const answer = await passkey(text(challenge.value.number)).catch(() => null);
  if (!answer) return { fault: 'The passkey was not used.' };
  const done = await client.call('identity.CompleteSignIn', { sessionId, passkey: answer });
  if (done.kind !== 'ok') return { fault: 'The sign-in was stopped. Load the page again.' };
  const token = text(record(done.value.token).token);
  const partyId = text(record(done.value.session).partyId);
  if (!token || !partyId) return { fault: FAILED };
  client.signedIn(token);
  const choices = records(done.value.roles)
    .map((r) => ({ role: text(r.role), actingFor: text(r.actingFor) }))
    .filter((r) => r.actingFor && /_(BUSINESS|MERCHANT|PARTNER)$/.test(r.role));
  return { client, partyId, choices };
}

const OWNERS = /_(OWNER_OF|DIRECTOR_OF)$/;

/** The rights in one organisation, from the active relations of this person to it and nothing else. */
export function rightsIn(relations: readonly Record_[], partyId: string, organisation: string): Set<string> {
  const rights = new Set<string>();
  for (const relation of relations) {
    const { fromRef, toRef, state, kind } = relation;
    if (fromRef !== partyId || toRef !== organisation || state !== 'PARTY_RELATION_STATE_ACTIVE') continue;
    rights.add('company.user');
    if (OWNERS.test(text(kind))) rights.add('company.owner').add('shop.owner');
    for (const right of Array.isArray(relation.rights) ? relation.rights : []) rights.add(text(right));
  }
  return rights;
}

export async function nameOf(client: Client, partyId: string): Promise<string> {
  const found = await client.call('party.GetMasked', { partyId });
  return found.kind === 'ok' ? text(record(found.value.party).displayName) : '';
}

/** The merchant that this organisation is, asked only with a right in a shop. */
async function merchantOf(client: Client, rights: ReadonlySet<string>): Promise<string | null> {
  if (![...rights].some((right) => right.startsWith('shop.'))) return null;
  const found = await client.call('merchant.GetOwnMerchant', {});
  return (found.kind === 'ok' && text(found.value.merchantId)) || null;
}

/** Opens a session for one organisation alone (IDN-060). Without its name nothing is opened (PRT-510). */
export async function choose(person: Person, role: string, actingFor: string): Promise<Signed | { fault: string }> {
  const { client, partyId } = person;
  const switched = await client.call('identity.SwitchRole', { role, actingFor }, crypto.randomUUID());
  if (switched.kind !== 'ok') return { fault: 'The company could not be chosen.' };
  const token = text(record(switched.value.token).token);
  const sessionId = text(record(switched.value.session).id);
  if (!token || !sessionId) return { fault: 'The company could not be chosen.' };
  client.signedIn(token);
  const request = { entityRef: partyId, state: 'PARTY_RELATION_STATE_ACTIVE', pageSize: 100 };
  const relations = await client.call('party.ListRelations', request);
  const name = await nameOf(client, actingFor);
  if (relations.kind !== 'ok' || !name) return { fault: 'The rights in this company are not known.' };
  const rights = rightsIn(records(relations.value.relations), partyId, actingFor);
  const merchantId = await merchantOf(client, rights);
  return { ...person, sessionId, merchantId, organisation: { id: actingFor, role, name, rights } };
}

/** `ended` where the server refuses, `unknown` where no answer came. */
export async function renew(signed: Signed): Promise<'renewed' | 'ended' | 'unknown'> {
  const found = await signed.client.call('identity.RenewToken', {}, crypto.randomUUID());
  if (found.kind === 'refused') return 'ended';
  const token = found.kind === 'ok' ? text(record(found.value.token).token) : '';
  if (!token) return 'unknown';
  signed.client.signedIn(token);
  return 'renewed';
}

/** What the clock says of a session that was last used at `used`. */
export function timeOf(used: number, now: number): { ended: boolean; left: number | null } {
  const left = IDLE_LIFE - (now - used);
  return { ended: left <= 0, left: left > 0 && left <= WARN ? Math.ceil(left / 1000) : null };
}

export const securityKey: Passkey = async (challenge) => {
  const found = await navigator.credentials.get({
    publicKey: {
      challenge: Uint8Array.from(challenge, (c) => c.charCodeAt(0)),
      rpId: location.hostname,
      userVerification: 'required',
    },
  });
  if (!(found instanceof PublicKeyCredential) || !(found.response instanceof AuthenticatorAssertionResponse))
    return null;
  const { response } = found;
  return {
    credentialId: base64(found.rawId),
    authenticatorData: base64(response.authenticatorData),
    clientData: base64(response.clientDataJSON),
    signature: base64(response.signature),
  };
};
