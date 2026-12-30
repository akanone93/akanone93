// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Shops: pages/biz-shops.md (§5.5). */
import { describe } from '@wallet/portal-kit/engine/describe';

const PAYMENT = 'reference method amount tip fee net state startedAt';

export const SHOPS = [
  describe(
    'BP-48',
    'Sales appear here once a payment is received.',
    'Sales merchant.GetReport;Latest payments merchant.ListPayments;Payouts merchant.GetSettlement;Disputes merchant.ListDisputes',
    'key payments gross fees taxes net refunds',
    '',
  ),
  describe(
    'BP-49',
    'Payments appear here once somebody pays.',
    'Payments merchant.ListPayments',
    PAYMENT,
    'Check a receipt merchant.CheckReceipt',
  ),
  describe(
    'BP-50',
    'The payment stands here.',
    'Payment merchant.GetPayment',
    '',
    'Give money back merchant.PrepareRefund',
  ),
  describe(
    'BP-51',
    'Show a code here and see the payment arrive.',
    'Shops and tills merchant.GetMerchant;Price list merchant.GetPriceList+shop.manage',
    '',
    'Show the code merchant.CreateDynamicCode;Begin the shift merchant.OpenShift;End the shift merchant.CloseShift',
  ),
  describe(
    'BP-52',
    'Shops appear here once the first one is entered.',
    'Shops merchant.GetMerchant',
    '',
    'New shop merchant.AddShop',
  ),
  describe(
    'BP-53',
    'The shop stands here.',
    'Shop and tills merchant.GetMerchant;Payments merchant.ListPayments',
    '',
    'Change merchant.UpdateShop;New till merchant.AddTill;Change the till merchant.UpdateTill;New code merchant.ReplaceCode',
  ),
  describe(
    'BP-54',
    'Persons appear here once somebody works in a shop.',
    'Persons merchant.GetMerchant',
    '',
    'Add a person merchant.AddCashier;Change merchant.UpdateAccess;End the access merchant.RemoveAccess',
  ),
  describe(
    'BP-55',
    'Links appear here once one is made.',
    'Links merchant.ListLinks',
    'kind usedCount paidTotal amount minAmount maxAmount expiresAt state',
    'New link merchant.CreateLink;End the link merchant.CancelLink',
  ),
  describe(
    'BP-56',
    'The price list is empty. Enter the first item.',
    'Price list merchant.GetPriceList',
    '',
    'Save merchant.PutPriceList',
  ),
  describe(
    'BP-57',
    'Payouts appear here once money is settled.',
    'Payouts settlement.ListBatches;Payout settlement.GetBatch;Settlement merchant.GetSettlement',
    'businessDate gross fees refunds payout state',
    'File for the accounting settlement.ExportBatch;Pay out now settlement.PreparePayOutNow;End the payout account merchant.EndPayoutAccount',
  ),
  describe(
    'BP-58',
    'A dispute of a customer stands here.',
    'Disputes merchant.ListDisputes;Dispute support.GetDispute',
    'reasonCode amount deadlineAt state reserveEffect',
    'Send evidence merchant.SubmitEvidence;Accept merchant.AcceptDispute;Answer support.AnswerDispute',
  ),
  describe(
    'BP-59',
    'Only the signed notice proves a payment, not the return of the browser.',
    'Keys merchant.ListKeys;Notices merchant.ListWebhooks;Payments merchant.ListPayments+shop.report',
    '',
    'New key merchant.CreateKey;End the key merchant.RevokeKey;Change the web address merchant.PutWebhook;Send again merchant.RepeatNotices',
  ),
  describe(
    'BP-60',
    'The merchant stands here once the application is accepted.',
    'Merchant merchant.GetMerchant',
    '',
    'Change the name merchant.ChangeName;Change the category merchant.ChangeCategory;Move to a larger kind merchant.Upgrade;Close merchant.Close',
  ),
  describe(
    'BP-61',
    'Apply here to take payments in a shop or online.',
    'Application merchant.GetMerchant',
    '',
    'Apply merchant.Apply;Accept the contract merchant.AcceptContract',
  ),
];
