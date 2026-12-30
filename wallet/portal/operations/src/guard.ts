// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The pages of the operations portal and their place in its navigation. */

import type { Entry } from '@wallet/portal-kit/engine/guard';
import { entry, guardOf } from '@wallet/portal-kit/engine/guard';
import type { Card } from './model';
import { PAGES } from './pages.gen';

export type { Entry, Match, Opening, Rights } from '@wallet/portal-kit/engine/guard';
export { may } from '@wallet/portal-kit/engine/guard';

export const PORTAL_PAGES: readonly Card[] = PAGES.filter((page) => page.id.startsWith('OP-'));

/** The groups and the order of operations-portal.md §3. */
export const NAVIGATION: readonly Entry[] = [
  entry('', 'Today', 'OP-02'),
  entry('', 'Work', 'OP-03', 'Team OP-04'),
  entry('', 'Changes', 'OP-05'),
  entry('', 'Shift', 'OP-07'),
  entry('People', 'Customers', 'OP-10', 'Branch OP-18;Closures OP-16;Duplicates, number claims, deaths OP-17'),
  entry('People', 'Applications', 'OP-13', 'New OP-15'),
  entry('People', 'Agents', 'OP-20', 'Visits OP-23;Confirming persons OP-19'),
  entry('People', 'Merchants', 'OP-24'),
  entry('People', 'Companies', 'OP-26'),
  entry('People', 'Partners', 'OP-28'),
  entry('Money', 'Movements', 'OP-32'),
  entry('Money', 'Ledger', 'OP-41', 'Days and proofs OP-44'),
  entry(
    'Money',
    'Settlement',
    'OP-45',
    'Positions OP-47;Statements OP-50;Comparison OP-51;Differences OP-52;Destinations OP-53;Rates OP-56',
  ),
  entry('Money', 'Safeguarding', 'OP-49', 'Unclaimed money OP-54'),
  entry('Money', 'Adjustments', 'OP-34', 'New OP-36;Bulk actions OP-105'),
  entry('Products', 'Cards', 'OP-60'),
  entry('Products', 'Loans', 'OP-65', 'Applications OP-62'),
  entry('Products', 'Savings and insurance', 'OP-66', 'Groups OP-68'),
  entry('Products', 'Billers', 'OP-70'),
  entry('Products', 'Offers', 'OP-31'),
  entry('Service', 'Conversations', 'OP-72'),
  entry('Service', 'Complaints and disputes', 'OP-76', 'New OP-75;Measures OP-83'),
  entry('Service', 'Messages', 'OP-79', 'Message rules OP-81;Campaigns OP-82'),
  entry('Service', 'Help and notices', 'OP-77', 'Service notices OP-78;Announcements to staff OP-108'),
  entry(
    'Control',
    'Risk',
    'OP-84',
    'Cases OP-85;Rules OP-88;Lists OP-89;Screening OP-90;Reports of suspicion OP-91;Links of staff OP-92;Fraud OP-93',
  ),
  entry('Control', 'Privacy', 'OP-95', 'Holds OP-96;Retention OP-97;Register OP-98;Incidents OP-99'),
  entry('Control', 'Reports', 'OP-100', 'Calendar OP-102;Deliveries OP-104;Exports OP-106'),
  entry('Control', 'Figures', 'OP-94'),
  entry('Control', 'Audit log', 'OP-107'),
  entry('Set-up', 'Configuration', 'OP-109', 'Releases OP-110;Effective value OP-111;Country pack OP-112'),
  entry('Set-up', 'Fees and limits', 'OP-113'),
  entry('Set-up', 'Texts', 'OP-116', 'Journeys OP-118;Insights and access OP-119'),
  entry('Set-up', 'Features', 'OP-114'),
  entry('Set-up', 'Institution', 'OP-115'),
  entry('System', 'State', 'OP-120', 'Jobs OP-121;Sign-in OP-122'),
  entry('System', 'Connectors', 'OP-123', 'Calls OP-125;Files and items OP-126;Conformance OP-127'),
  entry('System', 'Migration', 'OP-128', 'Matches OP-130;Waves OP-131;Launch OP-132;Leaving OP-133'),
  entry('Access', 'Staff', 'OP-135', 'Invite OP-137;Tools OP-141'),
  entry('Access', 'Roles and rights', 'OP-138', 'Review OP-139'),
  entry('Access', 'Emergency access', 'OP-140'),
];

/** Counts stand at these entries only, and a count older than 15 s is not shown. */
export const COUNTED = ['Work', 'Changes', 'Applications', 'Differences', 'Risk'];
export function countOf(label: string, count: { value: number; at: number } | undefined, now: number): number | null {
  if (!COUNTED.includes(label) || !count || now - count.at > 15_000) return null;
  return count.value;
}

/** §4: the page that an ID opens. An ID that is not listed stays plain text. */
const OPENS: Readonly<Record<string, string>> = {
  mov: 'OP-33',
  lac: 'OP-42',
  pty: 'OP-11',
  crd: 'OP-61',
  sav: 'OP-67',
  bil: 'OP-71',
  agt: 'OP-22',
  biz: 'OP-27',
  blk: 'OP-27',
  inv: 'OP-27',
  ofr: 'OP-31',
  cnv: 'OP-72',
  cmp: 'OP-73',
  frp: 'OP-86',
  stb: 'OP-46',
  exc: 'OP-52',
  rpt: 'OP-101',
  chg: 'OP-06',
  aud: 'OP-107',
  jnl: 'OP-43',
  wal: 'OP-48',
  lon: 'OP-64',
  grp: 'OP-68',
  sch: 'OP-69',
  req: 'OP-69',
  mer: 'OP-25',
  sto: 'OP-25',
  til: 'OP-25',
  ptn: 'OP-29',
  mna: 'OP-29',
  cas: 'OP-86',
  dsp: 'OP-74',
  ntc: 'OP-78',
  rec: 'OP-51',
  cfg: 'OP-109',
  mig: 'OP-129',
  stf: 'OP-136',
};

/** Records without a kind in their ID. */
const OPENS_RECORD = [
  { page: 'OP-30', has: ['miniAppId', 'versionNumber'] },
  { page: 'OP-105', has: ['bulkId'] },
  { page: 'OP-106', has: ['exportId'] },
  { page: 'OP-82', has: ['campaignId'] },
  { page: 'OP-103', has: ['submissionId'] },
  { page: 'OP-99', has: ['incidentId'] },
];

export const { open, navigation, addressOf, addressOfRecord, addressOfPage, match } = guardOf({
  pages: PORTAL_PAGES,
  navigation: NAVIGATION,
  opensId: OPENS,
  opensRecord: OPENS_RECORD,
});
