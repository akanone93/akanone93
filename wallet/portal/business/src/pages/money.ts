// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Accounts, statements and loans: pages/biz-money.md (§5.4). */
import { describe } from '@wallet/portal-kit/engine/describe';

export const MONEY_PAGES = [
  describe(
    'BP-36',
    'The accounts of the company appear here.',
    'Accounts account.List',
    'nickname maskedNumber currency status position',
    '',
  ),
  describe(
    'BP-37',
    'Entries appear here once money moves.',
    'Entries account.ListEntries;Account account.Get',
    'bookedAt counterpartyName category amount state',
    'Search account.Search',
  ),
  describe(
    'BP-38',
    'The entry stands here.',
    'Entry account.GetEntry;Order business.GetOrder+company.payments.view',
    '',
    'Receipt account.GetReceipt',
  ),
  describe(
    'BP-39',
    'The position of the next 90 days appears here.',
    'Position business.GetPosition',
    '',
    'Set the floor business.SetAlertFloor',
  ),
  describe(
    'BP-40',
    'Ask for a statement of an account.',
    'Accounts account.List;Documents account.ListDocuments+company.statements.view;Export business.GetExport+company.statements.export',
    '',
    'Statement account.RequestStatement;Load the statement account.GetStatement;Letter of the institution account.PrepareDocument;For the accounting business.RequestExport',
  ),
  describe(
    'BP-41',
    'Targets of the delivery appear here.',
    'Deliveries business.ListDeliveries',
    'target format daily lastResult lastAt',
    'Set up, change or end business.SetDelivery',
  ),
  describe(
    'BP-42',
    'Loans appear here once one runs.',
    'Loans lending.ListLoans;Products lending.ListProducts',
    'productCode principal outstanding interestDue daysLate state',
    'What would be possible? lending.CheckEligibility',
  ),
  describe(
    'BP-43',
    'An application stands here.',
    'Application lending.GetApplication',
    '',
    'Begin lending.StartApplication;Save lending.SaveStep;Hand in lending.SubmitApplication;Withdraw lending.WithdrawApplication;Read the offer lending.OpenOffer;Have a person look at it lending.RequestReview;Accept lending.AcceptOffer',
  ),
  describe(
    'BP-44',
    'The loan and its plan stand here.',
    'Loan lending.GetLoan',
    '',
    'Pay lending.PrepareRepayment;Payment will be difficult lending.RequestHardship;Repay automatically lending.SetAutoRepayment;Cancel the loan lending.CancelLoan;Accept the new plan lending.AcceptHardshipOption',
  ),
];
