// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/products.md. */
import { describe } from './describe';

export const PRODUCTS = [
  describe(
    'OP-60',
    'The module creates what stands here.',
    'Get Health connector.GetHealth+wallet.connector.view;Get Figures report.GetFigures+wallet.report.figures;List Cases support.ListCases',
    '',
    '',
  ),
  describe(
    'OP-61',
    'The module creates what stands here.',
    'Get card.Get;List Authorisations card.ListAuthorisations;List Tokens card.ListTokens;List Calls connector.ListCalls+wallet.connector.view',
    '',
    'Block card.Block;Unblock card.Unblock;Replace card.Replace;Cancel card.Cancel;Remove from the phone wallet card.RemoveToken;Allow activation again card.ReleaseActivation',
  ),
  describe('OP-62', 'The module creates what stands here.', 'List Applications lending.ListApplications', '', ''),
  describe(
    'OP-63',
    'The module creates what stands here.',
    'Get Application lending.GetApplication',
    '',
    'Ask for documents lending.DecideApplication',
  ),
  describe(
    'OP-64',
    'The module creates what stands here.',
    'Get Loan lending.GetLoan;List Cases support.ListCases',
    '',
    'Stop penalties lending.StopPenalty;Record a contact lending.RecordContact;Offer other terms lending.DecideHardship;Write off lending.WriteOff;This loan was a fraud lending.ConfirmFraud;Decide the objection to the bureau entry lending.DecideDispute',
  ),
  describe(
    'OP-65',
    'The module creates what stands here.',
    'List Loans lending.ListLoans;Get Allowance lending.GetAllowance;Get Figures report.GetFigures+wallet.report.figures',
    '',
    'Book the allowance lending.ReleaseAllowance',
  ),
  describe(
    'OP-66',
    'The module creates what stands here.',
    'List Deposit Terms savings.ListDepositTerms;List Insurance Products savings.ListInsuranceProducts;Quote Policy savings.QuotePolicy;Get Figures report.GetFigures+wallet.report.figures',
    '',
    '',
  ),
  describe(
    'OP-67',
    'The module creates what stands here.',
    'Get Goal savings.GetGoal;List Goals savings.ListGoals;Get Interest Statement savings.GetInterestStatement;Get Deposit savings.GetDeposit;List Deposits savings.ListDeposits;List Policies savings.ListPolicies;Get Claim savings.GetClaim',
    '',
    '',
  ),
  describe(
    'OP-68',
    'The module creates what stands here.',
    'List Groups savings.ListGroups;Get Group savings.GetGroup;List Group Entries savings.ListGroupEntries',
    '',
    'Stop payouts savings.FreezeGroup;Allow again savings.UnfreezeGroup;Pay the share of a deceased member savings.ReleaseDeceasedShare',
  ),
  describe('OP-69', 'The module creates what stands here.', '', '', ''),
  describe('OP-70', 'The module creates what stands here.', '', '', ''),
  describe(
    'OP-71',
    'The module creates what stands here.',
    'Get Health connector.GetHealth+wallet.connector.view',
    '',
    '',
  ),
];
