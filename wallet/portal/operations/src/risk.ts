// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/risk.md. */
import { describe } from './describe';

export const RISK = [
  describe(
    'OP-84',
    'The module creates what stands here.',
    'List Cases risk.ListCases;Get Rule Quality risk.GetRuleQuality;Get Warning Report trust.GetWarningReport+wallet.trust.view;Get Health connector.GetHealth+wallet.connector.view',
    '',
    '',
  ),
  describe(
    'OP-85',
    'The module creates what stands here.',
    'List Cases risk.ListCases',
    '',
    'Assign risk.AssignCase;Open a case risk.OpenCase',
  ),
  describe(
    'OP-86',
    'The module creates what stands here.',
    'Get Case risk.GetCase;Get Decision risk.GetDecision;Get Party Rating risk.GetPartyRating;Find List Entries risk.FindListEntries;Get Report trust.GetReport+wallet.trust.view;Get movement.Get+wallet.movement.view',
    '',
    'Ask the customer risk.RequestInformation;Stop asking risk.CloseInformationRequest;Add evidence risk.AddEvidence;Link risk.LinkCases;Give back risk.ReturnCase;Keep the amount longer risk.KeepAmount;Return it to the payer risk.ReleaseAmount',
  ),
  describe(
    'OP-87',
    'The module creates what stands here.',
    'Get Party Rating risk.GetPartyRating;List Cases risk.ListCases;Get Decision risk.GetDecision;Find List Entries risk.FindListEntries;Get Protection trust.GetProtection+wallet.trust.view',
    '',
    'Raise the rating risk.SetRating;Accept or lower risk.SetRating;Screen again risk.Screen',
  ),
  describe(
    'OP-88',
    'The module creates what stands here.',
    'Get Version config.GetVersion;List Versions config.ListVersions;Get Rule Quality risk.GetRuleQuality',
    '',
    'Try on the last 30 days risk.TrialRules;Run silently risk.StartSilentRun;Save as draft config.PutDraft;Send for release config.Submit;Return to the version before config.Rollback',
  ),
  describe(
    'OP-89',
    'The module creates what stands here.',
    'Find List Entries risk.FindListEntries',
    '',
    'Enter risk.PutListEntry;Confirm risk.ConfirmListEntry;End risk.EndListEntry',
  ),
  describe(
    'OP-90',
    'The module creates what stands here.',
    'List Cases risk.ListCases;Get Health connector.GetHealth+wallet.connector.view',
    '',
    '',
  ),
  describe(
    'OP-91',
    'The module creates what stands here.',
    'List Suspicion Reports risk.ListSuspicionReports;Get Suspicion Report risk.GetSuspicionReport;Get Submission report.GetSubmission+wallet.report.suspicious',
    '',
    'Prepare for sending report.PrepareSuspiciousReport;Approve risk.ApproveSuspicionReport',
  ),
  describe(
    'OP-92',
    'The module creates what stands here.',
    'List Staff Links risk.ListStaffLinks;List Cases risk.ListCases',
    '',
    'End risk.PutStaffLink',
  ),
  describe(
    'OP-93',
    'The module creates what stands here.',
    'List Reports trust.ListReports;Get Report trust.GetReport;Get Warning Report trust.GetWarningReport',
    '',
    'Publish a notice trust.PublishFraudNotice;Over trust.EndFraudNotice;Report for a caller trust.ReportFor',
  ),
];
