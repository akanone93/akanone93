// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The emergency stop of the company (BP-11): one call of its own that needs no other part. */
import type { Client } from './tables';

/** Asks until the server has said something, with one key; a refusal is not repeated. */
export async function stopAll(
  client: Pick<Client, 'call'>,
  partyId: string,
  key: string,
  unsure: () => void,
  tries = 30,
): Promise<'stopped' | string> {
  for (let i = 0; i < tries; i += 1) {
    const answer = await client.call('trust.SetEmergencyStop', { partyId }, key);
    if (answer.kind === 'ok' && answer.value.received === true) return 'stopped';
    if (answer.kind === 'refused') return `${answer.refusal.text} · ${answer.refusal.code}`;
    unsure();
    await new Promise((done) => setTimeout(done, i === 0 ? 0 : 2_000));
  }
  return 'Not known whether the stop holds. Call the help line.';
}
