// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/own-work.md. */
import { describe } from './describe';

export const OWN_WORK = [
  describe('OP-01', 'Sign in with your key.', ''),
  describe(
    'OP-02',
    'Queues and announcements of the institution appear here.',
    'Business day ops.GetDay;Queues ops.GetQueueStats;Changes staff.ListChanges;Disturbed ops.GetSystemState+wallet.ops.system.view;' +
      'Days ledger.ListDays+wallet.ledger.view;Proof line ledger.GetProof+wallet.ledger.view;' +
      'Safeguarded money wallet.GetSafeguarding+wallet.ledger.view;Positions settlement.ListPositions+wallet.ledger.view;' +
      'Figures report.GetFigures+wallet.report.figures;Institution config.GetInstitution',
    '',
    'Prove now ledger.RunProof',
  ),
  describe(
    'OP-03',
    'The modules put items into a queue.',
    'Queue ops.ListQueue',
    'kind state priority createdAt',
    'Take the next one ops.TakeNext;Take this one ops.ClaimItem;Put back ops.ReleaseItem;Hand over ops.HandOverItem;' +
      'Raise ops.EscalateItem;Comment ops.CommentItem;Link ops.LinkItems;Decide ops.DecideItem;' +
      'Approve ops.ApproveDecision;Send back ops.ReturnItem',
  ),
  describe(
    'OP-04',
    'A queue appears when a module fills it.',
    'Figures ops.GetQueueStats;Items ops.ListQueue',
    'kind state',
    'Hand over ops.HandOverItem;Raise ops.EscalateItem',
  ),
  describe(
    'OP-05',
    'A change appears when someone prepares one.',
    'Changes staff.ListChanges',
    'title state preparedAt endsAt',
  ),
  describe(
    'OP-06',
    'A change appears when someone prepares one.',
    'Change staff.GetChange',
    '',
    'Sign staff.SignChange;Object staff.ObjectChange;Withdraw staff.WithdrawChange',
  ),
  describe(
    'OP-07',
    'Checklists come from the roles, notes from the shift before.',
    'Day ops.GetDay',
    '',
    'Sign the checklist ops.SignChecklist;Write a note ops.WriteShiftNote;Read ops.AcknowledgeShiftNote;Announce ops.PublishAnnouncement',
  ),
  describe(
    'OP-08',
    'Keys and sessions appear after the first sign-in.',
    'Person staff.GetPerson;Sessions staff.ListSessions;Saved filters ops.ListFilters',
    '',
    'End this session staff.EndSession;Key lost staff.EndKey;Declare a relation ops.DeclareStaffLink;Rename ops.PutFilter;Remove ops.EndFilter',
  ),
  describe(
    'OP-09',
    'The wall shows the state of the institution.',
    'State ops.GetSystemState;Queues ops.GetQueueStats;Day ops.GetDay;Proof line ledger.GetProof',
    '',
    'Start on this screen staff.StartDisplay',
  ),
];
