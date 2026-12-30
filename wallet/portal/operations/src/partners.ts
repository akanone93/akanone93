// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/partners.md. */
import { describe } from './describe';

export const PARTNERS = [
  describe(
    'OP-20',
    'The module creates what stands here.',
    'List Agents agent.ListAgents;List Outlets agent.ListOutlets',
    '',
    'Enter an application agent.Apply',
  ),
  describe(
    'OP-21',
    'The module creates what stands here.',
    'Get Agent agent.GetAgent;List Outlets agent.ListOutlets;List Visits agent.ListVisits;Get Float agent.GetFloat;Get Commission agent.GetCommission;Get Statement agent.GetStatement;List Cases risk.ListCases',
    '',
    'Suspend agent.SetAgentStatus;Lift the suspension agent.SetAgentStatus;Approve the contract agent.ApproveContract;End the agreement agent.Terminate;Add an outlet agent.AddOutlet',
  ),
  describe(
    'OP-22',
    'The module creates what stands here.',
    'Get Agent agent.GetAgent;List Outlets agent.ListOutlets;Get Cash Book agent.GetCashBook;Get Float agent.GetFloat;Get Hand Over agent.GetHandOver',
    '',
    'Open again agent.SetOutletStatus;Correct the record agent.UpdateOutlet;Move agent.RequestOutletMove;Bind a phone agent.BindDevice;New sticker agent.ReplaceOutletCode',
  ),
  describe(
    'OP-23',
    'The module creates what stands here.',
    'List Visits agent.ListVisits',
    '',
    'Record the visit agent.RecordVisit',
  ),
  describe(
    'OP-24',
    'Merchants appear here once somebody applies.',
    'Merchants merchant.ListMerchants',
    'publicName kind category categoryClass state nameState settlementTiming flagged',
    '',
  ),
  describe(
    'OP-25',
    'The merchant stands here.',
    'Merchant merchant.GetMerchant;Report merchant.GetReport;Disputes merchant.ListDisputes;Keys merchant.ListKeys;Notices merchant.ListWebhooks;Cases risk.ListCases',
    '',
    'Change the state merchant.SetStatus;Approve the contract merchant.ApproveContract;Decide on the name merchant.ApproveName;Close merchant.Close',
  ),
  describe('OP-26', 'The module creates what stands here.', 'List Accounts business.ListAccounts', '', ''),
  describe(
    'OP-27',
    'The module creates what stands here.',
    'Get Account business.GetAccount;List Users business.ListUsers;List Orders business.ListOrders;Get Order business.GetOrder;List Files business.ListFiles;Get File business.GetFile;Get Audit business.GetAudit',
    '',
    'Suspend business.SetAccountStatus;Restore business.SetAccountStatus;Name a new administrator business.ResetAdministrator',
  ),
  describe('OP-28', 'The module creates what stands here.', 'List Partners market.ListPartners', '', ''),
  describe(
    'OP-29',
    'The module creates what stands here.',
    'Get Partner market.GetPartner;List Versions market.ListVersions;Get Health market.GetHealth;List Payments market.ListPayments;List Data Requests market.ListDataRequests;Get Statement market.GetStatement;List Access market.ListAccess',
    '',
    'Stop now market.StopMiniApp;Start again market.ResumeMiniApp;End market.DecidePartner;Stop using this key market.RotateKey',
  ),
  describe(
    'OP-30',
    'The module creates what stands here.',
    'Get Version market.GetVersion;List Versions market.ListVersions;Get Partner market.GetPartner',
    '',
    '',
  ),
  describe(
    'OP-31',
    'The module creates what stands here.',
    'List All Offers market.ListAllOffers;Get Offer Report market.GetOfferReport',
    '',
    'Change market.PutOffer;Pause market.PauseOffer',
  ),
];
