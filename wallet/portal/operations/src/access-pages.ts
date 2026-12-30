// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/access.md. */
import { describe } from './describe';

export const ACCESS = [
  describe('OP-135', 'The module creates what stands here.', 'List People staff.ListPeople', '', ''),
  describe(
    'OP-136',
    'The module creates what stands here.',
    'Get Person staff.GetPerson;List Sessions staff.ListSessions',
    '',
    'Suspend at once staff.SuspendPerson;End staff.EndPerson;Resume staff.ResumePerson;Give a role staff.AssignRole;Take a role away staff.EndAssignment;Add a key staff.AddKey;End a key staff.EndKey',
  ),
  describe('OP-137', 'The module creates what stands here.', 'List Roles staff.ListRoles', '', ''),
  describe('OP-138', 'The module creates what stands here.', 'List Roles staff.ListRoles', '', 'Change staff.PutRole'),
  describe(
    'OP-139',
    'The module creates what stands here.',
    'List Reviews staff.ListReviews',
    '',
    'Take away staff.DecideReview',
  ),
  describe(
    'OP-140',
    'The module creates what stands here.',
    'List Emergencies staff.ListEmergencies',
    '',
    'Ask staff.RequestEmergency;Approve staff.ApproveEmergency;Check afterwards staff.CheckEmergency',
  ),
  describe(
    'OP-141',
    'The module creates what stands here.',
    'List Clients staff.ListClients',
    '',
    'Change staff.PutClient;End staff.PutClient',
  ),
];
