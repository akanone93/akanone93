// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Invoices, collections and requests: pages/biz-income.md (§5.3). */
import { describe } from '@wallet/portal-kit/engine/describe';

export const INCOME = [
  describe(
    'BP-26',
    'Invoices appear here once one is written.',
    'Invoices business.ListInvoices;Payments without an invoice business.ListUnmatched',
    'number customerRef gross open dueDate state remindersSent',
    '',
  ),
  describe(
    'BP-27',
    'The invoice stands here.',
    'Invoice business.GetInvoice',
    '',
    'Send business.SendInvoice;Credit note business.CreateCreditNote;Cancel business.CancelInvoice',
  ),
  describe(
    'BP-28',
    'Write an invoice here.',
    'Invoice business.GetInvoice',
    '',
    'Save business.CreateInvoice;Save the changes business.ChangeInvoice;Send business.SendInvoice',
  ),
  describe(
    'BP-29',
    'Every payment belongs to an invoice.',
    'Payments without an invoice business.ListUnmatched',
    'amount reference receivedAt',
    'Belongs to this invoice business.MatchPayment',
  ),
  describe(
    'BP-30',
    'Collections appear here once one is started.',
    'Collections business.ListCollections',
    'titleRef paidCount paidSum openSum overdueCount dueDate state',
    'New collection business.CreateCollection',
  ),
  describe(
    'BP-31',
    'The payers of the collection appear here.',
    'Collection business.GetCollection',
    'payerRef amount paid reference',
    'Change the collection business.ChangeCollection;Close business.CloseCollection',
  ),
  describe(
    'BP-32',
    'Requests for money appear here.',
    'Requests transfer.ListRequests',
    'amount dueDate state unknownRequester note expiresAt',
    'Ask for money transfer.CreateRequest;Remind transfer.RemindRequest;Take back transfer.CancelRequest;Decline transfer.AnswerRequest',
  ),
  describe(
    'BP-33',
    'Mandates appear here once a signed one is uploaded.',
    'Mandates business.ListMandates;Mandate business.GetMandate',
    'externalRef masked largest signedOn state',
    'Upload a mandate business.AddMandate;Confirm business.ConfirmMandate;End business.EndMandate',
  ),
];
