// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Payments, files and suppliers: pages/biz-payments.md (§5.2). */
import { describe } from '@wallet/portal-kit/engine/describe';

export const PAYMENTS = [
  describe(
    'BP-14',
    'Prepare a payment here; the phone releases it.',
    'Accounts account.List;Suppliers business.ListSuppliers;Saved receivers transfer.ListPayees;Saved billers payment.ListSavedBillers;Warning trust.GetWarning',
    '',
    'Continue business.PreparePayment;Check a receiver transfer.CheckPayee;Pay a person or account transfer.Prepare;Read a bill payment.GetBill;Pay a bill payment.PrepareBill;Buy airtime payment.PrepareAirtime;Pay a shop payment.PrepareMerchant;Hand in movement.Submit;Answer the warning trust.AnswerWarning',
  ),
  describe(
    'BP-15',
    'Payments appear here once they are prepared.',
    'Payments business.ListOrders',
    'orderId kind state urgent expiresAt amount creatorId',
    '',
  ),
  describe(
    'BP-16',
    'Standing orders and direct debits appear here once one is made.',
    'Standing orders transfer.ListSchedules;Direct debits payment.ListDebits+company.debits;Bills paid by themselves payment.ListSavedBillers',
    'amount frequency nextDate state pauseReason',
    'New standing order transfer.CreateSchedule;Change transfer.ChangeSchedule;Pause transfer.PauseSchedule;Go on transfer.ResumeSchedule;End transfer.CancelSchedule;Answer a direct debit payment.AnswerDebitMandate;Block debits payment.BlockDebits;Allow debits payment.AllowDebits;Take a debit back payment.ReclaimDebit',
  ),
  describe(
    'BP-17',
    'A request to give money back appears here. The receiver decides about it.',
    'Requests transfer.ListRecalls',
    'movementId state answerDueAt certain',
    'Ask for the money back transfer.RequestRecall;Take it further transfer.EscalateRecall;Answer transfer.AnswerRecall',
  ),
  describe('BP-18', 'Send a file of payments; the server reads it.', '', '', 'Check again business.CheckFile'),
  describe(
    'BP-19',
    'The lines of a file appear here.',
    'File business.GetFile',
    '',
    'Correct a line business.CorrectLine;Hand in business.SubmitFile;Pay the failed ones again business.RepeatFailedLines;Stop business.StopFile',
  ),
  describe(
    'BP-20',
    'Files appear here once they are sent.',
    'Files business.ListFiles',
    'kind executeOn number total state faulty',
    '',
  ),
  describe(
    'BP-21',
    'Suppliers appear here once they are entered.',
    'Suppliers business.ListSuppliers',
    'masked nameCheck state usableFrom detailsSince',
    'New supplier business.AddSupplier',
  ),
  describe(
    'BP-22',
    'The supplier stands here.',
    'Supplier business.ListSuppliers',
    'masked nameCheck state proposedBy confirmedBy usableFrom',
    'Change business.ChangeSupplier;Remove business.RemoveSupplier;Confirm business.ConfirmSupplier',
  ),
  describe(
    'BP-23',
    'Saved receivers appear here. They help with typing and stay new to the approval rules.',
    'Receivers transfer.ListPayees;Billers and numbers payment.ListSavedBillers',
    'nickname masked kind lastResult lastPaidAt paymentCount',
    'Add transfer.AddPayee;Add a biller payment.SaveBiller;Add a number payment.SaveFavourite;Remove transfer.RemovePayee;Remove a biller payment.RemoveBiller;Remove a number payment.RemoveFavourite',
  ),
];
