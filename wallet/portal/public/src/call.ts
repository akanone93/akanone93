// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** One request without a session: no pass, no cookie, no store, the own origin only, never repeated. */

export type Answer =
  | { kind: 'ok'; value: unknown }
  /** The server answered and did not say yes; only the code of the register is taken. */
  | { kind: 'refused'; code: string }
  /** No answer: nobody knows what happened. */
  | { kind: 'none' };

export type Call = (operation: string, request: Record<string, unknown>, key?: string) => Promise<Answer>;

const MOST = 500_000;
const PATIENCE = 10_000;

/** What the text of an answer means. */
export function answerOf(ok: boolean, text: string): Answer {
  let value: unknown;
  try {
    value = text.length > MOST ? undefined : JSON.parse(text);
  } catch {
    value = undefined;
  }
  if (ok && value !== undefined) return { kind: 'ok', value };
  const message = typeof value === 'object' && value !== null && 'message' in value ? value.message : '';
  const code = typeof message === 'string' ? (/WLT-\d{4}/.exec(message)?.[0] ?? '') : '';
  return { kind: 'refused', code };
}

export const browserCall: Call = async (operation, request, key) => {
  const headers: Record<string, string> = { 'content-type': 'application/json', 'connect-protocol-version': '1' };
  if (key) headers['idempotency-key'] = key;
  try {
    const answer = await fetch(`/wallet.v1.${operation}`, {
      method: 'POST',
      headers,
      body: JSON.stringify(request),
      cache: 'no-store',
      credentials: 'omit',
      redirect: 'error',
      referrerPolicy: 'no-referrer',
      signal: AbortSignal.timeout(PATIENCE),
    });
    return answerOf(answer.ok, await answer.text());
  } catch {
    return { kind: 'none' };
  }
};
