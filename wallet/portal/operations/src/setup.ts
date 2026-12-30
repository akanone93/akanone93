// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/setup.md. */
import { describe } from './describe';

export const SETUP = [
  describe(
    'OP-109',
    'The module creates what stands here.',
    'List Versions config.ListVersions;Get Version config.GetVersion;Get Effective config.GetEffective;Compare Files config.CompareFiles',
    '',
    'Save as draft config.PutDraft;Check config.Validate;Give up config.Withdraw;Import config.Import;Export config.Export',
  ),
  describe(
    'OP-110',
    'The module creates what stands here.',
    'List Versions config.ListVersions;Get Version config.GetVersion;Get Change staff.GetChange',
    '',
    'Ask for signatures config.Submit;Set the time config.Activate;Make the package for live config.Export;Take in a tested release config.Promote;Return to the version before config.Rollback',
  ),
  describe('OP-111', 'The module creates what stands here.', 'Get Effective config.GetEffective', '', ''),
  describe(
    'OP-112',
    'The module creates what stands here.',
    'Get Version config.GetVersion;List Versions config.ListVersions;Get Institution config.GetInstitution',
    '',
    '',
  ),
  describe(
    'OP-113',
    'The module creates what stands here.',
    'Get Version config.GetVersion;List Versions config.ListVersions',
    '',
    'Save as draft config.PutDraft',
  ),
  describe(
    'OP-114',
    'The module creates what stands here.',
    'Get Institution config.GetInstitution;Get Effective config.GetEffective;Get Health connector.GetHealth+wallet.connector.view',
    '',
    'Switch off config.SetFeature;Raise the share config.SetFeature;Announce maintenance config.AnnounceMaintenance;End it config.EndMaintenance',
  ),
  describe(
    'OP-115',
    'The module creates what stands here.',
    'Get Institution config.GetInstitution;Get Version config.GetVersion',
    '',
    'End config.SetInstitutionStatus',
  ),
  describe(
    'OP-116',
    'The module creates what stands here.',
    'Get Version config.GetVersion;List Versions config.ListVersions;Get Measures support.GetMeasures+wallet.support.view',
    '',
    'Save as draft config.PutDraft;Check config.Validate',
  ),
  describe(
    'OP-118',
    'The module creates what stands here.',
    'List Journeys onboarding.ListJourneys;Get Measures onboarding.GetMeasures',
    '',
    'Change onboarding.PutJourney',
  ),
  describe(
    'OP-119',
    'The module creates what stands here.',
    'Get Quality insight.GetQuality;Get Access Measures reach.GetAccessMeasures;Get Board Report reach.GetBoardReport+wallet.reach.islamic',
    '',
    'Change the rules config.PutDraft;Build the results of a person again insight.Recalculate',
  ),
];
