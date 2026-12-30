// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import { tamed } from '../../kit/src/public/dom';
import { answerOf, type Call } from '../src/call';
import { certificateOf, documentOf, invoiceOf } from '../src/documents';
import { match } from '../src/route';
import { personOf, sendStop } from '../src/stop';

const etb = (minorUnits: string) => ({ currencyCode: 'ETB', minorUnits });
const paper = { verdict: 'ACCOUNT_VERDICT_GENUINE', kind: 'ACCOUNT_DOCUMENT_KIND_RECEIPT', amount: etb('1200000') };
const bill = {
  invoiceId: 'inv_1',
  lines: [{ descriptionRef: 'Cement', quantityMilli: '2500', unitPrice: etb('100') }],
  net: etb('250'),
  tax: etb('0'),
  gross: etb('250'),
  paid: { currencyCode: 'ETB' },
  open: etb('250'),
  dueDate: '2026-12-31',
  state: 'BUSINESS_INVOICE_STATE_SENT',
};

// Verifies: PRT-563.
test('a document with a member, a state, a currency or a length that is not expected is not shown', () => {
  expect(documentOf(paper)?.rows).toContainEqual(['Amount', 'ETB 12,000.00']);
  for (const bad of [
    { ...paper, ownerName: 'A Person' },
    { ...paper, state: 'ACCOUNT_ENTRY_STATE_SPECIAL' },
    { ...paper, amount: { currencyCode: 'ZZZ', minorUnits: '1' } },
    { ...paper, amount: etb('1.5') },
    { ...paper, fee: { currencyCode: 'USD', minorUnits: '1' } },
    { ...paper, maskedParties: Array(10_000).fill('x') },
    { ...paper, movementReference: 'x'.repeat(100_000) },
    { verdict: 'ACCOUNT_VERDICT_UNKNOWN' },
    null,
  ]) {
    expect(documentOf(bad)).toBeNull();
  }
  expect(documentOf({ ...paper, state: 'ACCOUNT_ENTRY_STATE_REVERSED' })?.undone).toBe('Reversed');
  expect(certificateOf({ state: 'SAVINGS_DEPOSIT_STATE_FAILED' })).toBeNull();
});

// Verifies: PRT-563.
test('an invoice shows what stands on it, in one currency, and a draft not at all', () => {
  const found = invoiceOf({ invoice: { ...bill, customerRef: 'pty_secret', remindersSent: 3 } });
  expect(found?.lines).toEqual([{ what: 'Cement', count: '2.5', price: 'ETB 1.00' }]);
  expect(found?.rows).toContainEqual(['Paid', 'ETB 0.00']);
  expect(JSON.stringify(found)).not.toContain('pty_secret');
  for (const bad of [
    { ...bill, open: { currencyCode: 'USD', minorUnits: '250' } },
    { ...bill, state: 'BUSINESS_INVOICE_STATE_DRAFT' },
    { ...bill, iban: 'x' },
    { ...bill, lines: Array(10_000).fill(bill.lines[0]) },
  ]) {
    expect(invoiceOf({ invoice: bad })).toBeNull();
  }
});

// Verifies: PRT-563.
test('a text of another party cannot hide or turn what follows', () => {
  expect(tamed('a\u202eb\u0000c\nd')).toBe('a⟨hidden⟩b⟨hidden⟩c\nd');
});

// Verifies: PRT-561.
test('only the request that the server says it took is called received', async () => {
  const person = personOf('+251 911 000 000', '1990-01-31', 'A123');
  if (!person) throw new Error('refused');
  expect(personOf('call me', '1990-01-31', 'A123')).toBeNull();
  expect(personOf('+251911000000', '1990-01-31', 'A12345')).toBeNull();
  const sent: unknown[] = [];
  const says =
    (ok: boolean, body: string): Call =>
    async (...request) => {
      sent.push(request);
      return answerOf(ok, body);
    };
  expect(await sendStop(says(true, '{"received":true}'), person, 'k')).toBe(true);
  expect(await sendStop(says(false, '{"message":"WLT-2405"}'), person, 'k')).toBe(true);
  expect(await sendStop(says(false, '{"message":"WLT-0008"}'), person, 'k')).toBe(false);
  expect(await sendStop(says(true, '{}'), person, 'k')).toBe(false);
  expect(await sendStop(says(true, '<html>'), person, 'k')).toBe(false);
  expect(await sendStop(async () => ({ kind: 'none' }), person, 'k')).toBe(false);
  expect(sent[0]).toEqual(['TrustService/SetEmergencyStop', person, 'k']);
});

// Verifies: PRT-562.
test('a code of another shape is no code', () => {
  expect(match('/i/abcd-1234')?.code).toBe('abcd-1234');
  for (const path of ['/i/..%2f..', `/i/${'a'.repeat(200)}`, '/i/%3Cscript%3E']) expect(match(path)?.code).toBe('');
  expect(match('/sign-in')).toBeNull();
});
