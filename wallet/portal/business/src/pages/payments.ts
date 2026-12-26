// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Payments, files and suppliers: pages/biz-payments.md (§5.2). */
import { describe } from '@wallet/portal-kit/engine/describe';
import { LACKS } from './lacks';

export const PAYMENTS = [
  describe(
    'BP-14',
    'Prepare a payment here; the phone releases it.',
    'Accounts account.List;Suppliers business.ListSuppliers;Warning trust.GetWarning',
    '',
    'Continue business.PreparePayment;Hand in movement.Submit;Answer the warning trust.AnswerWarning',
  ),
  describe(
    'BP-15',
    'Payments appear here once they are prepared.',
    'Payments business.ListOrders',
    'orderId kind state urgent expiresAt amount creatorId',
    '',
  ),
  describe('BP-16', LACKS, '', '', ''),
  describe('BP-17', LACKS, '', '', ''),
  describe(
    'BP-18',
    'Send a file of payments; the server reads it.',
    '',
    '',
    'Send the file business.UploadFile;Check again business.CheckFile',
  ),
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
  describe('BP-23', LACKS, '', '', ''),
];
