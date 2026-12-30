// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Partner: pages/biz-partner.md (§5.6). */
import { describe } from '@wallet/portal-kit/engine/describe';

export const PARTNER = [
  describe(
    'BP-64',
    'The figures of the partnership appear here.',
    'Partnership market.GetPartner;Service levels market.GetHealth;Mini apps market.ListVersions;Requests to delete data market.ListDataRequests',
    '',
    'Change the contacts market.PutContacts',
  ),
  describe('BP-65', 'Apply to become a partner.', 'The company business.GetAccount', '', 'Apply market.ApplyAsPartner'),
  describe(
    'BP-66',
    'Mini apps appear here once one is put up.',
    'Versions market.ListVersions;Partnership market.GetPartner',
    'miniAppId versionNumber state rolloutShare',
    'Save the mini app market.PutMiniApp;Stop market.StopMiniApp',
  ),
  describe(
    'BP-67',
    'The version stands here.',
    'Version market.GetVersion',
    '',
    'Hand in market.SubmitVersion;Begin the rollout or take the next step market.StartRollout;Stop this version market.StopMiniApp',
  ),
  describe(
    'BP-68',
    'Payments of the mini apps appear here.',
    'Payments market.ListPayments',
    'requestId amount state refunded customerNo',
    'End this mandate market.EndMandate',
  ),
  describe('BP-69', 'No request to delete data.', 'Requests market.ListDataRequests', 'customerNo askedAt dueAt', ''),
  describe('BP-70', 'The statement of a period appears here.', 'Statement market.GetStatement', '', ''),
  describe(
    'BP-71',
    'Keys and the test area appear here.',
    'Test area market.GetTestArea',
    '',
    'New key or end a key market.RotateKey;Put the test area back market.ResetTestArea',
  ),
];
