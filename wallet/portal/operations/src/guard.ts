// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Which page an address is, who may open it, what the navigation shows and what an ID opens. */
import type { Card } from './model';
import { PAGES } from './pages.gen';

export type Rights = ReadonlySet<string>;

export const PORTAL_PAGES: readonly Card[] = PAGES.filter((page) => page.id.startsWith('OP-'));

/** Whether the rights open the page. Nothing that is unknown opens anything. */
export function may(card: Card, rights: Rights | null): boolean {
  if (card.who === 'nobody') return true;
  if (rights === null) return false;
  if (card.who === 'signedIn') return true;
  if (card.rights.length === 0) return false;
  return card.all ? card.rights.every((r) => rights.has(r)) : card.rights.some((r) => rights.has(r));
}

export type Match = { card: Card; params: Record<string, string> };

function fit(pattern: string, parts: readonly string[]): Record<string, string> | null {
  const wanted = pattern.split('/');
  if (wanted.length !== parts.length) return null;
  const params: Record<string, string> = {};
  for (const [i, want] of wanted.entries()) {
    const part = parts[i] ?? '';
    if (want.startsWith(':') && /^[\w-]{1,80}$/.test(part)) params[want.slice(1)] = part;
    else if (want !== part) return null;
  }
  return params;
}

/** The page of an address; a written word wins over a parameter. */
export function match(path: string, pages: readonly Card[] = PORTAL_PAGES): Match | null {
  const parts = path.split(/[?#]/)[0]?.split('/') ?? [];
  let best: (Match & { loose: number }) | null = null;
  for (const card of pages) {
    for (const address of card.addresses) {
      const params = fit(address, parts);
      if (!params) continue;
      const loose = Object.keys(params).length;
      if (!best || loose < best.loose) best = { card, params, loose };
    }
  }
  return best && { card: best.card, params: best.params };
}

export type Opening =
  | { kind: 'page'; match: Match }
  /** Says the right and nothing of the record. `probe` is read so that the module refuses and records it. */
  | { kind: 'refused'; need: readonly string[]; probe: string | null }
  | { kind: 'nothing' };

export function open(path: string, rights: Rights | null): Opening {
  const found = match(path);
  if (!found) return { kind: 'nothing' };
  if (may(found.card, rights)) return { kind: 'page', match: found };
  const probe = found.card.calls.find((call) => /\.(Get|List)/.test(call.op))?.op ?? null;
  return { kind: 'refused', need: found.card.rights, probe };
}

export type Entry = { group: string; label: string; page: string; tabs: readonly [string, string][] };

const entry = (group: string, label: string, page: string, tabs: string = ''): Entry => ({
  group,
  label,
  page,
  tabs:
    tabs === '' ? [] : tabs.split(';').map((t) => [t.slice(t.lastIndexOf(' ') + 1), t.slice(0, t.lastIndexOf(' '))]),
});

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

/** The entries and tabs that the person can open; an entry with nothing to open is not shown. */
export function navigation(rights: Rights | null): Entry[] {
  const opens = (id: string) => PORTAL_PAGES.some((card) => card.id === id && may(card, rights));
  return NAVIGATION.flatMap((item) => {
    const tabs = item.tabs.filter(([id]) => opens(id));
    const page = opens(item.page) ? item.page : tabs[0]?.[0];
    return page ? [{ ...item, page, tabs }] : [];
  });
}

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

export function addressOf(id: string, rights: Rights | null): string | null {
  const [, prefix = ''] = id.match(/^([a-z]{3})_[0-9a-z]{26}$/) ?? [];
  const card = PORTAL_PAGES.find((page) => page.id === OPENS[prefix]);
  const address = card?.addresses.find((a) => a.includes(':'));
  if (!card || !address || !may(card, rights)) return null;
  return address.replace(/:\w+/, id).replace(/\/:\w+/g, '');
}

/** The first address of a page without a part that has to be chosen. */
export const addressOfPage = (id: string): string =>
  PORTAL_PAGES.find((page) => page.id === id)?.addresses.find((a) => !a.includes(':')) ?? '/';
