// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Shops: pages/biz-shops.md (§5.5). No interface description of the merchant module exists. */
import { describe } from '@wallet/portal-kit/engine/describe';
import { LACKS } from './lacks';

export const SHOPS = [
  describe('BP-48', LACKS, '', '', ''),
  describe('BP-49', LACKS, '', '', ''),
  describe('BP-50', LACKS, '', '', ''),
  describe('BP-51', LACKS, '', '', ''),
  describe('BP-52', LACKS, '', '', ''),
  describe('BP-53', LACKS, '', '', ''),
  describe('BP-54', LACKS, '', '', ''),
  describe('BP-55', LACKS, '', '', ''),
  describe('BP-56', LACKS, '', '', ''),
  describe(
    'BP-57',
    'Payouts appear here once money is settled.',
    'Payouts settlement.ListBatches;Payout settlement.GetBatch',
    'businessDate gross fees refunds payout state',
    'File for the accounting settlement.ExportBatch;Pay out now settlement.PreparePayOutNow',
  ),
  describe(
    'BP-58',
    'A dispute of a customer stands here.',
    'Dispute support.GetDispute',
    '',
    'Answer support.AnswerDispute',
  ),
  describe('BP-59', LACKS, '', '', ''),
  describe('BP-60', LACKS, '', '', ''),
  describe('BP-61', LACKS, '', '', ''),
];
