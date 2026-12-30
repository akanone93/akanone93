// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/system.md. */
import { describe } from './describe';

export const SYSTEM = [
  describe(
    'OP-120',
    'The module creates what stands here.',
    'Get System State ops.GetSystemState;Get Health connector.GetHealth',
    '',
    '',
  ),
  describe(
    'OP-121',
    'The module creates what stands here.',
    'Get System State ops.GetSystemState',
    '',
    'Try again ops.RepeatJob;Stop ops.StopJob',
  ),
  describe(
    'OP-122',
    'The module creates what stands here.',
    'Get Monitor identity.GetMonitor;Get Health connector.GetHealth',
    '',
    '',
  ),
  describe(
    'OP-123',
    'The module creates what stands here.',
    'List Connectors connector.ListConnectors;Get Health connector.GetHealth',
    '',
    '',
  ),
  describe(
    'OP-124',
    'The module creates what stands here.',
    'List Connectors connector.ListConnectors;Get Health connector.GetHealth;List Reports connector.ListReports;List Calls connector.ListCalls',
    '',
    'Pause connector.Pause;Open again connector.Resume;New credential connector.RotateCredential',
  ),
  describe(
    'OP-125',
    'The module creates what stands here.',
    'List Calls connector.ListCalls;Get Call connector.GetCall;Open Message connector.OpenMessage+wallet.connector.message',
    '',
    'Hand the result over again connector.RepeatHandOver',
  ),
  describe(
    'OP-126',
    'The module creates what stands here.',
    'List Files connector.ListFiles;Get File connector.GetFile;List Open Items connector.ListOpenItems',
    '',
    'Bring a file connector.AddFile;Decide connector.DecideOpenItem',
  ),
  describe(
    'OP-127',
    'The module creates what stands here.',
    'List Reports connector.ListReports;Get Report connector.GetReport',
    '',
    'Run connector.StartConformance;Bring the report to live connector.ImportReport',
  ),
  describe(
    'OP-128',
    'The module creates what stands here.',
    'List Runs migration.ListRuns',
    '',
    'New run migration.StartRun',
  ),
  describe(
    'OP-129',
    'The module creates what stands here.',
    'Get Run migration.GetRun;Get Error File migration.GetErrorFile;Get Quality Report migration.GetQualityReport',
    '',
    'Pause migration.PauseRun;Continue migration.ResumeRun;Go back migration.RollbackRun',
  ),
  describe(
    'OP-130',
    'The module creates what stands here.',
    'List Matches migration.ListMatches',
    '',
    'Link by hand migration.LinkParty',
  ),
  describe(
    'OP-131',
    'The module creates what stands here.',
    'List Waves migration.ListWaves;Get Wave migration.GetWave',
    '',
    'Stop the invitations migration.StopRollout;Plan migration.PlanWave;Open the next wave migration.AdvanceWave;Continue migration.ResumeRollout',
  ),
  describe(
    'OP-132',
    'The module creates what stands here.',
    'Get Launch List migration.GetLaunchList',
    '',
    'Confirm with a proof migration.SignLaunchPoint',
  ),
  describe('OP-133', 'The module creates what stands here.', 'Get Run migration.GetRun', '', ''),
];
