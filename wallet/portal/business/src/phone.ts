// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * The calls behind the approval sheet (§2.3). No interface says how a confirmed request carries its
 * approval ID, so `CARRY` is null and no question is put to a phone that could never be used.
 */
import type { Ports, Sent } from '@wallet/portal-kit/approval';
import type { Record_ } from '@wallet/portal-kit/engine/wire';
import type { PhoneState } from '@wallet/portal-kit/phone';
import type { Client } from './tables';

/** Repeats the request with its approval. It is the one way a marked operation can leave the browser. */
export type Carry = (op: string, request: Record_, approvalId: string, key: string) => Promise<Sent>;
export const CARRY: Carry | null = null;

const STATES: readonly PhoneState[] = [
  'open',
  'review',
  'partial',
  'granted',
  'used',
  'refused',
  'cancelled',
  'expired',
];

export const base64Text = (text: string): string => btoa(String.fromCharCode(...new TextEncoder().encode(text)));
const decoded = (text: string): string =>
  new TextDecoder().decode(Uint8Array.from(atob(text), (c) => c.charCodeAt(0))).slice(0, 2000);

export type Asked = {
  client: Pick<Client, 'call'>;
  op: string;
  request: Record_;
  carry: Carry;
  /** What the page shows of the record now; a difference withdraws the question (PRT-521). */
  record: () => string;
  current: () => boolean;
};

export function portsFor({ client, op, request, carry, record, current }: Asked): Ports {
  const seen = record();
  return {
    prepare: async () => {
      const change = { operation: op, request: base64Text(JSON.stringify(request)) };
      const found = await client.call('identity.PrepareApproval', { planned: { change } }, crypto.randomUUID());
      if (found.kind !== 'ok') return null;
      const { approvalId: id, content, expiresAt } = found.value;
      const until = Date.parse(String(expiresAt ?? ''));
      if (typeof id !== 'string' || typeof content !== 'string' || Number.isNaN(until)) return null;
      // The content as the module wrote it, never the fields of the form (PRT-522).
      return { id, digest: seen, amount: '', receiver: decoded(content), account: '', until };
    },
    look: async (approvalId) => {
      const found = await client.call('identity.GetApproval', { approvalId });
      if (found.kind !== 'ok') return null;
      const name = String(found.value.state).replace('IDENTITY_APPROVAL_STATE_', '').toLowerCase();
      const state = STATES.find((s) => s === name);
      return state ? { state, digest: record() } : null;
    },
    // No interface withdraws a question; it ends by its own time, and this page sends nothing for it.
    cancel: async () => undefined,
    send: (approvalId, key) => carry(op, request, approvalId, key),
    current,
    newKey: () => crypto.randomUUID(),
    now: () => Date.now(),
  };
}
