// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/control.md. */
import { describe } from './describe';

export const CONTROL = [
  describe('OP-94', 'The module creates what stands here.', 'Get Figures report.GetFigures', '', ''),
  describe(
    'OP-95',
    'The module creates what stands here.',
    'List Privacy Requests consent.ListPrivacyRequests;Get Privacy Request consent.GetPrivacyRequest;List Holds consent.ListHolds',
    '',
    'Correct consent.DecidePrivacyRequest',
  ),
  describe(
    'OP-96',
    'The module creates what stands here.',
    'List Holds consent.ListHolds',
    '',
    'Place consent.PlaceHold;Lift consent.LiftHold',
  ),
  describe('OP-97', 'The module creates what stands here.', 'Get Retention Report consent.GetRetentionReport', '', ''),
  describe('OP-98', 'The module creates what stands here.', 'Get Register consent.GetRegister', '', ''),
  describe(
    'OP-99',
    'The module creates what stands here.',
    'List Incidents consent.ListIncidents;List Affected consent.ListAffected',
    '',
    'Record consent.RecordIncident;Continue consent.UpdateIncident',
  ),
  describe(
    'OP-100',
    'The module creates what stands here.',
    'List Reports report.ListReports',
    '',
    'Run now report.RequestReport',
  ),
  describe(
    'OP-101',
    'The module creates what stands here.',
    'Get Report report.GetReport',
    '',
    'Download report.DownloadReport;Stop report.CancelReport;Run again report.RequestReport',
  ),
  describe('OP-102', 'The module creates what stands here.', 'List Obligations report.ListObligations', '', ''),
  describe(
    'OP-103',
    'The module creates what stands here.',
    'Get Submission report.GetSubmission;Get Report report.GetReport',
    '',
    'Prepare report.PrepareSubmission;Approve report.ApproveSubmission;Record the hand-over report.SubmitReport',
  ),
  describe(
    'OP-104',
    'The module creates what stands here.',
    'List Deliveries report.ListDeliveries',
    '',
    'Deliver again report.RepeatDelivery',
  ),
  describe(
    'OP-105',
    'The module creates what stands here.',
    'List Bulk ops.ListBulk;Get Bulk ops.GetBulk',
    '',
    'Send for signatures ops.PrepareBulk;Sign ops.ApproveBulk',
  ),
  describe(
    'OP-106',
    'The module creates what stands here.',
    'List Exports ops.ListExports;Get Export ops.GetExport',
    '',
    'Ask for an export ops.RequestExport;Download ops.DownloadExport',
  ),
  describe(
    'OP-107',
    'The module creates what stands here.',
    'List Audit ops.ListAudit;Verify Audit ops.VerifyAudit',
    '',
    'Check this period ops.VerifyAudit',
  ),
  describe(
    'OP-108',
    'The module creates what stands here.',
    'Get Day ops.GetDay',
    '',
    'Announce ops.PublishAnnouncement',
  ),
];
