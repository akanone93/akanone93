// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The groups and the order of business-portal.md §3, and the page that an ID opens. */
import { entry } from '@wallet/portal-kit/engine/guard';

export const NAVIGATION = [
  entry('', 'Overview', 'BP-03'),
  entry('', 'Waiting for me', 'BP-04'),
  entry('Payments', 'Payments', 'BP-15', 'Standing orders BP-16;Money asked back BP-17'),
  entry('Payments', 'Files', 'BP-20'),
  entry('Payments', 'Suppliers', 'BP-21', 'Saved receivers BP-23'),
  entry('Income', 'Invoices', 'BP-26', 'Without an invoice BP-29'),
  entry('Income', 'Collections', 'BP-30'),
  entry('Income', 'Requests', 'BP-32'),
  entry('Income', 'Debit mandates', 'BP-33'),
  entry('Money', 'Accounts', 'BP-36'),
  entry('Money', 'Cash position', 'BP-39'),
  entry('Money', 'Statements', 'BP-40', 'Delivery BP-41'),
  entry('Money', 'Loans', 'BP-42'),
  entry('Shops', 'Sales', 'BP-48', 'Payments BP-49;Disputes BP-58'),
  entry('Shops', 'Take a payment', 'BP-51'),
  entry('Shops', 'Shops', 'BP-52', 'Persons BP-54;Links BP-55;Price list BP-56'),
  entry('Shops', 'Settlement', 'BP-57'),
  entry('Shops', 'Merchant', 'BP-60'),
  entry('Partner', 'Partner', 'BP-64'),
  entry('Partner', 'Mini apps', 'BP-66'),
  entry('Partner', 'Payments', 'BP-68', 'Statement BP-70'),
  entry('Partner', 'Requests to delete data', 'BP-69'),
  entry('Partner', 'Keys and test area', 'BP-71'),
  entry('Company', 'Team', 'BP-74', 'Yearly review BP-77'),
  entry('Company', 'Approval rules', 'BP-78', 'Changes BP-79'),
  entry('Company', 'Company software', 'BP-80'),
  entry('Company', 'Record of actions', 'BP-81'),
  entry('Company', 'Protection', 'BP-11'),
  entry('Company', 'Company', 'BP-82'),
  entry('', 'Messages', 'BP-06'),
  entry('', 'Help', 'BP-07', 'Complaints and disputes BP-08;Report a fraud BP-09'),
];

export const OPENS: Readonly<Record<string, string>> = {
  ord: 'BP-05',
  msg: 'BP-06',
  cnv: 'BP-07',
  sup: 'BP-22',
  inv: 'BP-27',
  col: 'BP-31',
  lac: 'BP-37',
  wal: 'BP-37',
  jnl: 'BP-38',
  lon: 'BP-44',
  fil: 'BP-19',
  chg: 'BP-79',
  pty: 'BP-75',
  cmp: 'BP-08',
  dsp: 'BP-08',
  frp: 'BP-09',
  stb: 'BP-57',
};

/** Records without a kind in their ID; the first that fits counts. */
export const OPENS_RECORD = [
  { page: 'BP-31', has: ['collectionId'] },
  { page: 'BP-50', has: ['id', 'receiptCode'] },
];
