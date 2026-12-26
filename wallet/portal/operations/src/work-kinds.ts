// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/own-work.md OP-03: what the case of each kind of queue reads and which answers it has. */

export type Kind = { case: string; surroundings: string; reads: string[]; answers: { label: string; op: string }[] };

const kind = (text: string): Kind => {
  const [first = '', surroundings = '', reads = '', answers = ''] = text.split('|');
  return {
    case: first,
    surroundings,
    reads: reads === '' ? [] : reads.split(';'),
    answers: answers.split(';').map((a) => {
      const at = a.lastIndexOf(' ');
      return { label: a.slice(0, at), op: a.slice(at + 1) };
    }),
  };
};

export const KINDS: Readonly<Record<string, Kind>> = {
  identity_review: kind(
    'Reasons; pictures; typed, read and official data; checks; duplicates|Channel, phone, earlier attempts|onboarding.OpenImage|Approve, refuse, ask again onboarding.DecideApplication',
  ),
  recovery_review: kind(
    'Case of recovery, proofs, missing ones, reasons of risk; new phone, place|Security events of 90 days, last contact||Allow, refuse identity.DecideRecovery',
  ),
  held_movements: kind(
    'Amount, payer, payee, time left; reasons; facts; name check; warning|Earlier payments to this payee, protection of the customer||Release, reject risk.DecideCase;Ask the customer risk.RequestInformation',
  ),
  aml_alerts: kind(
    'Pattern with period and sums; movements; explanation|Rating, relations, earlier cases||Decide risk.DecideCase',
  ),
  screening_hits: kind(
    'Person and list entry; list, version, kind of entry|Remembered false matches, payment||False match, true match risk.DecideCase',
  ),
  unknown_movements: kind(
    'Road of the money to the open point; calls; statement|Other open calls of the connector||Completed, failed, keep waiting movement.Resolve',
  ),
  reconciliation: kind(
    'Three sides, difference in words, proposals of the rules|Same source and day||Match, correct, write off settlement.ResolveException',
  ),
  complaints: kind(
    'Text of the customer, movement, steps, deadline by law|Earlier complaints, templates||Answer, reject, compensate support.AnswerComplaint',
  ),
  disputes: kind(
    'Movement, answers of both sides, evidence, deadline|Other disputes of both sides||Accept, reject, ask support.DecideDispute',
  ),
  loan_review: kind(
    'Inputs of the decision, documents, reasons, exposure, history|Income as the bank sees it, other loans||Offer, refuse, ask lending.DecideApplication',
  ),
  hardship: kind(
    'Situation in the words of the customer, schedule, options|Contacts, arrears||Grant, refuse, ask lending.DecideHardship',
  ),
  agent_review: kind(
    'Application, moved outlet or disputed hand-over|Visits, class, float||Decide the application agent.DecideApplication;Decide the move agent.DecideOutletMove;Decide the hand-over agent.DecideHandOver',
  ),
  merchant_review: kind('Business, owners, name and category, site, risk|Same owner elsewhere||Decide ops.DecideItem'),
  partner_review: kind(
    'Contract, data protection, addresses, checklist|Health, complaints||Decide the partner market.DecidePartner;Review the version market.ReviewVersion',
  ),
  privacy_requests: kind(
    'Request, identity, parts by module, legal reasons to keep|Holds, open obligations||Run, refuse, ask consent.DecidePrivacyRequest',
  ),
  fraud_reports: kind(
    'Report with steps, kept amounts, both sides, messages|Notices about the same fraud||Confirmed, not confirmed, ask risk.DecideCase',
  ),
  migration_exceptions: kind(
    'Two records side by side, attributes|Run and file||Link, keep separate, reject migration.DecideMatch',
  ),
};
