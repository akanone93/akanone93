// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
import { expect, test } from 'bun:test';
import {
  after,
  bulkAllowed,
  changed,
  openChange,
  reasonFault,
  recheck,
  ruleFault,
  stepsOf,
  supportNotice,
  Unsent,
  versionState,
  whoSigns,
} from '../src/action';
import { addressOf, countOf, match, may, NAVIGATION, navigation, open, PORTAL_PAGES } from '../src/guard';
import {
  actionsAllowed,
  filtersOf,
  fromAddress,
  looksPersonal,
  type Part,
  partOf,
  readsNext,
  sentence,
  toAddress,
} from '../src/parts';
import { SECURITY_UNTIL } from '../src/release';
import { customerSees, Resume, timeLeft, Views } from '../src/view';

const card = (id: string) => {
  const found = PORTAL_PAGES.find((page) => page.id === id);
  if (!found) throw new Error(id);
  return found;
};
const id = (prefix: string, n: number) => `${prefix}_01m8qedc00e00800000000000${n}`;
const now = Date.parse('2026-12-26T10:00:00Z');

// Verifies: PRT-002, PRT-003. Example: PRT-003/a.
test('an address without the right names the right, the same for every record', () => {
  const rights = new Set(['wallet.cards.view']);
  const a = open(`/customers/${id('pty', 1)}`, rights);
  expect(a).toEqual(open(`/customers/${id('pty', 2)}`, rights));
  expect(a.kind).toBe('refused');
  expect(a.kind === 'refused' && a.need).toEqual(['wallet.ops.view']);
  expect(open('/customers', null).kind).toBe('refused');
  expect(match('/applications/new')?.card.id).toBe('OP-15');
});

// Verifies: PRT-005.
test('a right that ends takes page, tab and link away at the next look', () => {
  const rights = new Set(['wallet.onboarding.view', 'wallet.onboarding.assist']);
  expect(may(card('OP-13'), rights)).toBe(true);
  rights.delete('wallet.onboarding.view');
  expect(open('/applications', rights).kind).toBe('refused');
  expect(navigation(rights).find((e) => e.label === 'Applications')?.page).toBe('OP-15');
});

// Verifies: PRT-060, PRT-061, PRT-062.
test('navigation keeps the order, shows only what opens, and counts are young', () => {
  expect(navigation(null)).toEqual([]);
  const nothing = navigation(new Set()).map((e) => e.label);
  expect(nothing).not.toContain('Customers');
  expect(nothing[0]).toBe('Today');
  for (const item of NAVIGATION)
    for (const [page] of [[item.page], ...item.tabs]) expect(card(page ?? '').addresses[0]).toBeDefined();
  expect(countOf('Work', { value: 3, at: now - 15_000 }, now)).toBe(3);
  expect(countOf('Work', { value: 3, at: now - 15_001 }, now)).toBeNull();
  expect(countOf('Ledger', { value: 3, at: now }, now)).toBeNull();
});

// Verifies: PRT-030.
test('an ID opens its page with the right and is plain text otherwise', () => {
  expect(addressOf(id('pty', 1), new Set(['wallet.ops.view']))).toBe(`/customers/${id('pty', 1)}`);
  expect(addressOf(id('pty', 1), new Set())).toBeNull();
  expect(addressOf(id('prm', 1), new Set(['wallet.ops.view']))).toBeNull();
  expect(addressOf('<img src=x>', new Set(['wallet.ops.view']))).toBeNull();
});

// Verifies: PRT-010, PRT-011, PRT-012, PRT-013, PRT-014. Example: PRT-012/a.
test('each state of a part has its own words and a lost source keeps the value without actions', () => {
  const start: Part = { state: 'loading' };
  const none = { kind: 'ok' as const, value: { items: [] }, at: '2026-12-26T14:02:11.000Z' };
  expect(sentence(partOf(start, none, { filtered: false, area: 'North branch' }), 'x')).toBe(
    'Nothing in your area: North branch.',
  );
  expect(sentence(partOf(start, none, { filtered: true }), 'x')).toBe('Nothing with this filter.');
  expect(sentence(partOf(start, none, { filtered: false }), 'Staff create items.')).toBe('Staff create items.');
  const ready = partOf(start, { ...none, value: { items: [1] } }, { filtered: false });
  const stale = partOf(ready, { kind: 'unknown', at: '' }, { filtered: false });
  expect(sentence(stale, 'x')).toBe('Not known, last value 14:02:11.');
  // An empty list is current: the first entry can be made there.
  expect(actionsAllowed(true, { state: 'empty', why: 'nothing' })).toBe(true);
  expect([actionsAllowed(true, ready), actionsAllowed(true, stale), actionsAllowed(false, ready)]).toEqual([
    true,
    false,
    false,
  ]);
});

// Verifies: PRT-020, PRT-021, PRT-022, PRT-024. Example: PRT-022/a.
test('a list offers the filters of the operation and keeps only codes in the address', () => {
  expect(readsNext(40, 50, true)).toBe(true);
  expect(readsNext(10, 50, true)).toBe(false);
  const coded = filtersOf('onboarding.ListApplications').find((f) => f.codes);
  if (!coded?.codes?.[0]) throw new Error('no coded filter');
  const address = toAddress('onboarding.ListApplications', {
    [coded.name]: coded.codes[0],
    name: 'Abebe',
    from: '100',
  });
  expect(address).toBe(`${coded.name}=${coded.codes[0]}`);
  expect(fromAddress('onboarding.ListApplications', `${coded.name}=%3Cimg%3E&x=1`)).toEqual({});
  expect(looksPersonal('+251 91 000 4471')).toBe(true);
});

// Verifies: PRT-031, PRT-032. Example: PRT-031/a.
test('a view shows one customer only and nothing after its end', () => {
  const views = new Views();
  const view = {
    viewId: 'v',
    partyId: id('pty', 1),
    reason: 'call',
    openedAt: '2026-12-26T09:50:00Z',
    expiresAt: '2026-12-26T10:05:00Z',
  };
  views.open(view);
  views.keep(view.partyId, 'name', 'A', now);
  expect(views.read(id('pty', 2), 'name', now)).toBeUndefined();
  expect(views.of(id('pty', 2), now)).toBeNull();
  expect(timeLeft(view, now)).toBeNull();
  expect(timeLeft(view, now + 4 * 60_000)).toBe(60);
  expect(customerSees(view)).toContain('reason: call');
  expect(views.read(view.partyId, 'name', now + 5 * 60_000)).toBeUndefined();
});

// Verifies: PRT-033, PRT-040, PRT-042, PRT-043, PRT-044. Example: PRT-043/a.
test('steps follow the class, and a changed record is looked at again', () => {
  expect(stepsOf('S0')).not.toContain('sign');
  expect(stepsOf('S1')).not.toContain('approve');
  expect(stepsOf('S2')).toContain('approve');
  expect(stepsOf(undefined)).toEqual(stepsOf('S4'));
  const found = recheck(
    { op: 'movement.Cancel', seen: { state: 'authorized' }, signed: false },
    { state: 'sent' },
    (r) => r.state === 'authorized',
  );
  expect(found).toEqual({ marks: ['state'], close: true, askAgain: true });
  expect(changed({ a: 1 }, { a: 1 })).toEqual([]);
  const open = { subject: 'p', operation: 'identity.UnblockAccess', preparedAt: 't', open: true };
  expect(openChange([open], 'p', 'identity.UnblockAccess')).toBe(open);
  expect(whoSigns(['Finance controllers'], false)).toBe('Finance controllers can sign this. None is signed in now.');
  expect(after('Blocked.', 'Nothing.', null)[2]).toBe('Not known what the customer is told.');
});

// Verifies: PRT-015, PRT-023, PRT-041, PRT-045, PRT-046.
test('reasons, rules, unsent forms, versions and bulk limits', () => {
  const reasons = [{ code: 'other', label: 'Other', text: true }];
  expect(reasonFault(reasons, 'x', '')).not.toBeNull();
  expect(reasonFault(reasons, 'other', 'too short')).not.toBeNull();
  expect(reasonFault(reasons, 'other', 'call 0911 000 447 back')).not.toBeNull();
  expect(reasonFault(reasons, 'other', 'asked at the counter')).toBeNull();
  expect(ruleFault('pty_', id('mov', 1))).not.toBeNull();
  const form = new Unsent();
  form.typed();
  expect([form.mayLeave(), form.mayLeave()]).toEqual([false, true]);
  expect(versionState('1', '2', now, now)).toBe('asks');
  expect(versionState('1', '2', now - 30 * 60_000, now)).toBe('refuses');
  expect([bulkAllowed(true, 50), bulkAllowed(true, 51), bulkAllowed(false, 2)]).toEqual([true, false, false]);
});

// Verifies: QLT-064 (U, R).
test('every release names the end of its security corrections and staff hear of it 180 days before', () => {
  const at = (day: string) => Date.parse(`${day}T12:00:00Z`);
  expect(supportNotice('2028-12-30', at('2028-07-02'))).toBeNull();
  expect(supportNotice('2028-12-30', at('2028-07-03'))).toContain('until 2028-12-30');
  expect(supportNotice('2028-12-30', at('2028-12-30'))).toContain('until 2028-12-30');
  expect(supportNotice('2028-12-30', at('2028-12-31'))).toContain('since 2028-12-30');
  for (const none of ['', 'soon', '2028-13-01', '2028']) expect(supportNotice(none, 0)).toContain('names no day');
  // This release names one, and it is not over when the program is built.
  expect(supportNotice(SECURITY_UNTIL, Date.now()) ?? '').not.toMatch(/names no day|since/);
});

// Verifies: PRT-004.
test('only the same person returns to the last address, once, and not after another', () => {
  const resume = new Resume();
  resume.leave('stf_a', '/applications?state=X');
  expect(resume.back('stf_a')).toBe('/applications?state=X');
  expect(resume.back('stf_a')).toBe('/');
  // Another person in between forgets it.
  resume.leave('stf_a', '/applications?state=X');
  expect(resume.back('stf_b')).toBe('/');
  expect(resume.back('stf_a')).toBe('/');
});

// Verifies: PRT-062.
test('every page without a part to choose is in the navigation, two keys away from Today', () => {
  // OP-09 is a command of the find box.
  const listed = new Set(['OP-09', ...NAVIGATION.flatMap((e) => [e.page, ...e.tabs.map(([id]) => id)])]);
  const open = PORTAL_PAGES.filter((p) => p.addresses.some((a) => !a.includes(':')));
  expect(open.filter((p) => !listed.has(p.id) && p.who === 'right').map((p) => p.id)).toEqual([]);
});
