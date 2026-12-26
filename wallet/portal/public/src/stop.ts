// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/**
 * BP-94: stops payments without a sign-in. The way with a stop code is not offered: no page without a
 * sign-in asks for a code (PRT-561).
 */
import { button, el, type Field, field, form, region } from '@wallet/portal-kit/public';
import type { Call } from './call';
import { object, optional, taken } from './read';
import type { View } from './route';

const RECEIVED = 'The request was received';
/** The refusal of the register that carries the same words as a request that was taken (TRS-015). */
const HELPER_REFUSED = 'WLT-2405';

export type Person = { phoneNumber: string; dateOfBirth: string; documentSuffix: string };

/** The entries as they are sent, or null where one cannot be what it should be. */
export function personOf(phone: string, born: string, suffix: string): Person | null {
  const phoneNumber = phone.replace(/[\s()-]/g, '');
  const documentSuffix = suffix.trim();
  const good =
    /^\+?\d{6,15}$/.test(phoneNumber) && /^\d{4}-\d{2}-\d{2}$/.test(born) && /^[\p{L}\d]{4}$/u.test(documentSuffix);
  return good ? { phoneNumber, dateOfBirth: born, documentSuffix } : null;
}

/** Whether the server has said that it took the request; anything else is not known. */
export async function sendStop(call: Call, person: Person, key: string): Promise<boolean> {
  const answer = await call('TrustService/SetEmergencyStop', person, key);
  if (answer.kind === 'refused') return answer.code === HELPER_REFUSED;
  if (answer.kind !== 'ok') return false;
  return taken(object({ received: (v) => v === true, stop: optional((v) => v) }), answer.value)?.received === true;
}

function asking(call: Call, done: ReturnType<typeof region>): HTMLFormElement {
  const fields: [Field, Field, Field] = [
    field('Phone number of the account', 'tel', 20),
    field('Date of birth', 'date', 10),
    field('Last four characters of the identity document', 'text', 4),
  ];
  let busy = false;
  const send = async () => {
    if (busy) return;
    const [phone, born, suffix] = fields.map((f) => f.input.value);
    const person = personOf(phone ?? '', born ?? '', suffix ?? '');
    if (!person) {
      done.show(el('p', 'Fill in all three fields.'));
      return;
    }
    busy = true;
    // Emptied before the answer: nothing of the person stays on the page (PRT-561).
    for (const each of fields) each.input.value = '';
    done.show(el('p', 'Sending'));
    const received = await sendStop(call, person, crypto.randomUUID());
    busy = false;
    if (received) {
      done.show(el('h2', RECEIVED), el('p', 'If the entries are right, payments stop. Call the help line now.'));
    } else {
      done.show(el('h2', 'Not known whether the request arrived'), el('p', 'Enter it again, or call the help line.'));
    }
  };
  return form('Stop all payments', send, ...fields);
}

export const stop: View = (root, call) => {
  const step = region();
  const done = region();
  const without = () => step.show(asking(call, done));
  const withPhone = () =>
    step.show(el('p', 'Stop it in the app or by USSD. Both work at once and need nothing from this page.'));
  root.replaceChildren(
    el('h1', 'Stop an account'),
    el('p', 'Do you still have your phone?'),
    button('Yes, I have it', withPhone),
    button('No, I do not', without),
    step.node,
    done.node,
  );
};

/** `trust.KeepStop` takes no code, so the link of a message cannot keep a stop from here. */
export const keep: View = (root) => {
  root.replaceChildren(
    el('h1', 'Keep the stop'),
    el('p', 'This cannot be done on this page at the moment. Nothing has changed.'),
    el('p', 'Keep the stop in the app, or call the help line now.'),
  );
};
