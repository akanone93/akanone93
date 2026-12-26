// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** pages/own-work.md OP-03: what the case of each kind of queue shows and which answers it has. */

export type Kind = { case: string; surroundings: string; answers: string };

const kind = (text: string): Kind => {
  const [first = '', surroundings = '', answers = ''] = text.split('|');
  return { case: first, surroundings, answers };
};

export const KINDS: Readonly<Record<string, Kind>> = {
  identity_review: kind(
    'Reasons; pictures; typed, read and official data; checks; duplicates|Channel, phone, earlier attempts|Approve, refuse, ask again',
  ),
  recovery_review: kind(
    'Case of recovery, proofs, missing ones, reasons of risk; new phone, place|Security events of 90 days, last contact|Allow, refuse',
  ),
  held_movements: kind(
    'Amount, payer, payee, time left; reasons; facts; name check; warning|Earlier payments to this payee, protection of the customer|Release, reject, ask the customer',
  ),
  aml_alerts: kind(
    'Pattern with period and sums; movements; explanation of the customer|Rating, relations, earlier cases|As the risk module says',
  ),
  screening_hits: kind(
    'Person and list entry; list, version, kind of entry|Remembered false matches, payment concerned|False match, true match',
  ),
  unknown_movements: kind(
    'Road of the money to the open point; calls with time and answer; statement|Other open calls of the connector|Completed, failed, keep waiting',
  ),
  reconciliation: kind(
    'Three sides, difference in words, proposals of the rules|Same source and day|Match, correct, write off',
  ),
  complaints: kind(
    'Text of the customer, movement, steps, deadline by law|Earlier complaints, templates|Answer, reject, compensate',
  ),
  disputes: kind(
    'Movement, answers of both sides, evidence, deadline|Other disputes of both sides|Accept, reject, ask',
  ),
  loan_review: kind(
    'Inputs of the decision, documents, reasons, exposure, history|Income as the bank sees it, other loans|Offer, refuse, ask',
  ),
  hardship: kind('Situation in the words of the customer, schedule, options|Contacts, arrears|Grant, refuse, ask'),
  agent_review: kind('Application, moved outlet or disputed hand-over with evidence|Visits, class, float|Decide'),
  merchant_review: kind(
    'Business, owners, name and category, site, risk|Same owner elsewhere|Decide, approve the name',
  ),
  partner_review: kind('Contract, data protection, addresses, checklist|Health, complaints|Decide, review the version'),
  privacy_requests: kind(
    'Request, identity, parts by module, legal reasons to keep|Holds, open obligations|Run, refuse, ask',
  ),
  fraud_reports: kind(
    'Report with steps, kept amounts, both sides, messages|Notices about the same fraud|Confirmed, not confirmed, false report, ask',
  ),
  migration_exceptions: kind(
    'Two records side by side, sure and unsure attributes|Run and file|Link, keep separate, reject',
  ),
};
