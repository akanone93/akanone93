// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/people.md. */
import { describe } from './describe';

export const PEOPLE = [
  describe('OP-10', 'Type one complete value.', '', 'maskedName', 'Search ops.SearchCustomers;Open ops.OpenCustomer'),
  describe(
    'OP-11',
    'The sections of a customer appear inside an open view.',
    'Section ops.GetCustomerSection',
    '',
    'Open a value ops.RevealValue;Close ops.CloseCustomer;Prepare ops.PrepareAction;Approve ops.ApproveAction;Reject ops.RejectAction',
  ),
  describe(
    'OP-12',
    'The record of the customer stands here.',
    'Record party.GetMasked;Relations party.ListRelations;History party.GetHistory+wallet.party.history',
    '',
    'Open a value party.Get;Correct party.Update;Change number party.ChangePhone;Restrict party.SetStatus',
  ),
  describe(
    'OP-13',
    'Applications come from the app, the counter and agents.',
    'Applications onboarding.ListApplications',
    'maskedPhone kind state channel createdAt',
  ),
  describe(
    'OP-14',
    'The application stands here.',
    'Application onboarding.GetApplication;Pictures onboarding.OpenImage+wallet.onboarding.view_documents',
    '',
    'Decide onboarding.DecideApplication;Link a bank customer onboarding.LinkCustomer',
  ),
  describe(
    'OP-15',
    'Start with who is present.',
    'Application onboarding.GetApplication',
    '',
    'Start onboarding.StartAssisted;Send the step onboarding.SubmitStep;Continue onboarding.Resume',
  ),
  describe(
    'OP-16',
    'A closure appears when someone asks for it.',
    'Closures onboarding.ListClosures',
    'partyId reasonClass state effectiveAt',
    'Close a customer onboarding.RequestClosure;Undo onboarding.CancelClosure',
  ),
  describe(
    'OP-17',
    'Cases come from the modules.',
    'Cases party.ListCases',
    'kind duplicateState deadlineAt',
    'Merge party.Merge;Not the same party.DecideDuplicate;Decide the number party.DecideNumberClaim;Confirm the death party.ReportDeath;This was an error party.CancelDeath',
  ),
  describe(
    'OP-18',
    'Start with the presence of the person.',
    'Section ops.GetCustomerSection',
    '',
    'Open ops.OpenCustomer;Record the presence ops.ConfirmPresence;Confirm the person identity.ConfirmPerson;Emergency stop trust.SetEmergencyStop',
  ),
  describe(
    'OP-19',
    'An agent appears here when named.',
    'Confirming persons identity.ListConfirmers',
    'outletId partyId since',
    'Name identity.SetConfirmer',
  ),
];
