// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/service.md. */
import { describe } from './describe';

export const SERVICE = [
  describe(
    'OP-72',
    'The module creates what stands here.',
    'List Conversations support.ListConversations;Get Conversation support.GetConversation',
    '',
    'Answer support.ReplyConversation;Hand over support.HandOver;Quality support.MarkQuality',
  ),
  describe(
    'OP-73',
    'The module creates what stands here.',
    'Get Complaint support.GetComplaint;Get movement.Get+wallet.movement.view',
    '',
    'Answer support.AnswerComplaint;Raise support.Escalate;Root cause support.RecordRootCause',
  ),
  describe(
    'OP-74',
    'The module creates what stands here.',
    'Get Dispute support.GetDispute;Get movement.Get+wallet.movement.view;Get Hand Over agent.GetHandOver+wallet.agent.view;List Authorisations card.ListAuthorisations+wallet.card.view',
    '',
    '',
  ),
  describe(
    'OP-75',
    'The module creates what stands here.',
    'List movement.List;List Cases support.ListCases',
    '',
    'Find the customer ops.SearchCustomers;Register the complaint support.RegisterComplaint',
  ),
  describe('OP-76', 'The module creates what stands here.', 'List Cases support.ListCases', '', ''),
  describe(
    'OP-77',
    'The module creates what stands here.',
    'Get Version config.GetVersion;List Versions config.ListVersions;Get Measures support.GetMeasures',
    '',
    'Save as draft config.PutDraft;Send for release config.Submit',
  ),
  describe(
    'OP-78',
    'The module creates what stands here.',
    'Get Institution config.GetInstitution;Get Measures support.GetMeasures',
    '',
    'Publish support.PublishNotice;Over support.EndNotice',
  ),
  describe(
    'OP-79',
    'The module creates what stands here.',
    'Get Report message.GetReport;Get Status message.GetStatus;Get Health connector.GetHealth+wallet.connector.view',
    '',
    'Send again message.SendAgain',
  ),
  describe('OP-80', 'The module creates what stands here.', 'Get Document message.GetDocument', '', ''),
  describe(
    'OP-81',
    'The module creates what stands here.',
    'List Versions config.ListVersions;Get Version config.GetVersion;Preview Template message.PreviewTemplate',
    '',
    'Send a test to me message.TestTemplate;Save as draft config.PutDraft;Send for release config.Submit',
  ),
  describe(
    'OP-82',
    'The module creates what stands here.',
    'List Campaigns message.ListCampaigns;Get Campaign message.GetCampaign',
    '',
    'Calculate message.PrepareCampaign;Try with a small part message.StartTrial;Release the rest message.ApproveCampaign;Stop message.PauseCampaign',
  ),
  describe(
    'OP-83',
    'The module creates what stands here.',
    'Get Measures support.GetMeasures;Get Queue Stats ops.GetQueueStats+wallet.ops.queue.manage',
    '',
    '',
  ),
];
