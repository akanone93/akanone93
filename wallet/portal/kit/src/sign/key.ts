// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Asks for the security key through WebAuthn and gives the evidence of proofs §4. */
import { base64url, challengeOf, fromBase64url } from './digest';

/** What the acting module checks. Every member but `content` is base64url without padding. */
export type Evidence = {
  content: string;
  nonce: string;
  credential: string;
  authenticator_data: string;
  client_data_json: string;
  signature: string;
};

export type Touch =
  | { ok: true; evidence: Evidence }
  | { ok: false; why: 'stopped' | 'untouched' | 'unchecked' | 'impossible' };

export type KeyRequest = {
  /** The statement of the reading that the page shows, in its canonical form. */
  statement: string;
  /** IDs of the credentials that the person may sign with; empty lets the browser find them. */
  credentials: readonly string[];
  /** Domain for which the keys were registered. */
  domain: string;
  /** Milliseconds that the browser waits for the touch. */
  patience: number;
  signal: AbortSignal;
};

const PRESENT = 0x01;
const CHECKED = 0x04;

/** Whether the answer of the key is for this challenge and this page, with touch and check of the person. */
function fits(response: AuthenticatorAssertionResponse, challenge: string): boolean {
  const marks = new Uint8Array(response.authenticatorData)[32] ?? 0;
  if ((marks & PRESENT) === 0 || (marks & CHECKED) === 0) return false;
  const client: unknown = JSON.parse(new TextDecoder().decode(response.clientDataJSON));
  if (typeof client !== 'object' || client === null) return false;
  const { type, challenge: signed, origin } = client as Record<string, unknown>;
  return type === 'webauthn.get' && signed === challenge && origin === location.origin;
}

function whyNot(error: unknown): Touch {
  const name = error instanceof DOMException ? error.name : '';
  if (name === 'AbortError') return { ok: false, why: 'stopped' };
  return { ok: false, why: name === 'NotAllowedError' ? 'untouched' : 'impossible' };
}

/**
 * One signature: the key has to be touched and has to check its owner. An answer without these two
 * marks is refused here already; the acting module checks everything again.
 */
export async function touchKey(request: KeyRequest): Promise<Touch> {
  try {
    const nonce = crypto.getRandomValues(new Uint8Array(32));
    const challenge = await challengeOf(nonce, request.statement);
    const ids = request.credentials.map(fromBase64url);
    if (ids.includes(null)) return { ok: false, why: 'impossible' };
    const found = await navigator.credentials.get({
      signal: request.signal,
      publicKey: {
        challenge,
        rpId: request.domain,
        allowCredentials: ids.flatMap((id) => (id ? [{ type: 'public-key' as const, id }] : [])),
        userVerification: 'required',
        timeout: request.patience,
      },
    });
    if (request.signal.aborted) return { ok: false, why: 'stopped' };
    if (!(found instanceof PublicKeyCredential) || !(found.response instanceof AuthenticatorAssertionResponse)) {
      return { ok: false, why: 'impossible' };
    }
    const { response } = found;
    if (!fits(response, base64url(challenge))) return { ok: false, why: 'unchecked' };
    return {
      ok: true,
      evidence: {
        content: request.statement,
        nonce: base64url(nonce),
        credential: base64url(new Uint8Array(found.rawId)),
        authenticator_data: base64url(new Uint8Array(response.authenticatorData)),
        client_data_json: base64url(new Uint8Array(response.clientDataJSON)),
        signature: base64url(new Uint8Array(response.signature)),
      },
    };
  } catch (error) {
    return whyNot(error);
  }
}
