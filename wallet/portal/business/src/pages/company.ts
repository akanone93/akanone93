// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Team, rules and company: pages/biz-company.md (§5.7). */
import { describe } from '@wallet/portal-kit/engine/describe';

export const COMPANY = [
  describe('BP-74', 'Users appear here.', 'Users business.ListUsers', 'partyId rights group state lastReviewAt', ''),
  describe(
    'BP-75',
    'The user stands here.',
    'Sign-ins business.ListSignIns;What this user did business.GetAudit',
    '',
    'Suspend now business.SuspendUser;Change the rights business.ChangeUser;Remove business.RemoveUser;Name a substitute business.SetSubstitute',
  ),
  describe(
    'BP-76',
    'Invite a person to the company.',
    '',
    '',
    'Try the rights business.TryRules;Invite business.AddUser',
  ),
  describe(
    'BP-77',
    'No review is due.',
    'Users business.ListUsers',
    'partyId rights state lastReviewAt',
    'Still right business.ConfirmUsers;Suspend business.SuspendUser',
  ),
  describe(
    'BP-78',
    'The rules of the company appear here.',
    'The company business.GetAccount',
    '',
    'Try business.TryRules;Propose business.SetRules',
  ),
  describe(
    'BP-79',
    'No change waits.',
    'Changes business.ListChanges',
    'kind state proposerId askedAt effectiveAt',
    'Confirm or refuse business.DecideChange;Take back business.WithdrawChange',
  ),
  describe(
    'BP-80',
    'Programs of the company appear here.',
    'Programs business.ListTechnicalUsers',
    'technicalUserId keyFingerprint rights state lastUsedAt',
    'New program business.CreateTechnicalUser;End now business.RevokeTechnicalUser',
  ),
  describe(
    'BP-81',
    'What users and programs do appears here.',
    'Actions business.GetAudit;Export business.GetExport+company.statements.export',
    'at actor action subject',
    'Export business.RequestExport',
  ),
  describe(
    'BP-82',
    'The company stands here.',
    'The company business.GetAccount',
    '',
    'Change the own values business.SetOptions',
  ),
  describe(
    'BP-83',
    'Closing needs the owner of the company.',
    'The company business.GetAccount',
    '',
    'Close business.RequestClosure',
  ),
  describe(
    'BP-84',
    'An application for a company account stands here.',
    'Requirements onboarding.GetRequirements;Application onboarding.GetApplication',
    '',
    'Begin onboarding.Start;Save onboarding.SubmitStep;Go on onboarding.Resume;Give up onboarding.CancelApplication',
  ),
];
