// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Start, approvals, messages, help and protection: pages/biz-own.md (§5.1). */
import { describe } from '@wallet/portal-kit/engine/describe';

export const OWN = [
  describe(
    'BP-03',
    'What needs you appears here.',
    'Waiting for you business.ListWaiting;The company business.GetAccount;Accounts account.List+company.payments.view;Payments business.ListOrders+company.payments.view;Files business.ListFiles+company.files.view;Cash position business.GetPosition+company.position.view;Invoices business.ListInvoices+company.invoices.view;Partner health market.GetHealth+company.partner.view;Protection trust.GetSecurityOverview+company.manage;Running changes config.GetCapabilities;Messages message.ListInbox',
    '',
    '',
  ),
  describe(
    'BP-04',
    'Nothing waits for you.',
    'Waiting business.ListWaiting;Payment business.GetOrder+company.payments.approve;Warning trust.GetWarning+company.payments.approve;File business.GetFile+company.files.view;Suppliers business.ListSuppliers+company.suppliers.view;Changes business.ListChanges+company.manage',
    'orderId kind state urgent expiresAt amount creatorId',
    'Approve business.DecideApproval;Confirm the supplier business.ConfirmSupplier;Decide on the change business.DecideChange;Comment business.AddComment;Answer the warning trust.AnswerWarning',
  ),
  describe(
    'BP-05',
    'This payment is shown here.',
    'Payment business.GetOrder;Money on its way account.GetEntry+company.payments.view',
    '',
    'Withdraw business.WithdrawOrder;Comment business.AddComment;Receipt account.GetReceipt',
  ),
  describe(
    'BP-06',
    'Messages and documents of the company appear here.',
    'Messages message.ListInbox;Message message.GetMessage',
    'subjectRef category createdAt documentRefs',
    'Mark as read message.MarkRead;Open the document message.GetDocument',
  ),
  describe(
    'BP-07',
    'Help and your conversations appear here.',
    'Running faults support.GetServiceState;Articles support.SearchHelp;Article support.GetArticle;Conversations support.ListConversations;Conversation support.GetConversation;Call support.GetCallState',
    '',
    'Write support.StartConversation;Send support.SendMessage;Add a file support.UploadFile;Call me back support.RequestCallback;Number and code for a call support.StartCall;Solved support.SolveConversation',
  ),
  describe(
    'BP-08',
    'No complaint and no dispute.',
    'Cases support.ListOwnCases;Complaint support.GetComplaint;Dispute support.GetDispute',
    'number kind state dueAt openedBy',
    'Complain support.OpenComplaint;Dispute a payment support.OpenDispute;Answer the question support.AnswerQuestion;Withdraw the complaint support.WithdrawComplaint;Withdraw the dispute support.WithdrawDispute;Not solved support.ReopenComplaint;Appeal support.AppealDispute',
  ),
  describe(
    'BP-09',
    'Reports of fraud of the company appear here.',
    'Reports trust.ListReports;Report trust.GetReport;Payments account.ListEntries+company.payments.view',
    'number kind state createdAt decideBy',
    'Report trust.ReportFraud;Add something trust.AddToReport;Withdraw trust.WithdrawReport',
  ),
  describe(
    'BP-10',
    'Your sessions and settings appear here.',
    'Sign-ins identity.ListSessions;Phones identity.ListDevices;Messages message.GetPreferences;Display reach.GetPreferences',
    'browser place createdAt current state',
    'End this session identity.EndSession;Remove the passkey identity.RemovePasskey;Add a passkey identity.AddPasskey;Save message settings message.SetPreferences;Save display settings reach.SetPreferences;Give up my access to this company business.RemoveUser;Sign out identity.SignOut',
  ),
  describe(
    'BP-12',
    'A question of the institution appears here.',
    'Question risk.GetInformationRequest',
    '',
    'Send the answer risk.AnswerInformationRequest',
  ),
];
