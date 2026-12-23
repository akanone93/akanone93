/* Sample data. Every name, number and amount here is invented. */
import { Building2, CreditCard, Landmark, Lock, Network, Smartphone, Store, Wallet } from 'lucide-react';
import type { BandPoint, FallStep } from '../ui/viz';
import type { QueueItem, Voter } from '../ui/work';
import type { DayMark, Leg, Stop } from '../ui/flow';

export const CUR = 'ETB';

/** A complete ID with the given last four characters. */
export const id = (kind: string, end: string) => `${kind}_01jfq6y8t2m4x9pcv7wd3n${end}`;

export const fall: FallStep[] = [
  { label: 'Held yesterday', value: 1_842_600_000, kind: 'level' },
  { label: 'Cash in at agents', value: 212_400_000, kind: 'in' },
  { label: 'From banks', value: 168_900_000, kind: 'in' },
  { label: 'Cards', value: 41_200_000, kind: 'in' },
  { label: 'Cash out', value: 176_300_000, kind: 'out' },
  { label: 'To banks', value: 121_800_000, kind: 'out' },
  { label: 'Shops and bills', value: 94_700_000, kind: 'out' },
  { label: 'Held now', value: 1_872_300_000, kind: 'level' },
];

const wave = [4, 3, 3, 2, 2, 3, 5, 8, 11, 13, 14, 15, 16, 15, 13];
export const band: BandPoint[] = Array.from({ length: 24 }, (_, i) => {
  const base = i < 15 ? wave[i] : [12, 12, 13, 14, 13, 11, 9, 7, 5][i - 15];
  const v = i > 14 ? null : base + [0, 1, -1, 0, 1, -1, 0, 1, 0, -1, 2, 1, 9, 14, 3][i];
  return { label: `${String(i).padStart(2, '0')}:00`, value: v, low: Math.max(0, base - 4), high: base + 4 };
});

export const marks: DayMark[] = [
  { at: 0.4, label: 'Day opened', time: '00:24', state: 'done' },
  { at: 6, label: 'Schedules', time: '06:00', state: 'done' },
  { at: 9.5, label: 'Settlement 1', time: '09:30', state: 'done' },
  { at: 13, label: 'Settlement 2', time: '13:00', state: 'done' },
  { at: 16, label: 'Bank cut-off', time: '16:00', state: 'next' },
  { at: 19.5, label: 'Settlement 3', time: '19:30', state: 'later' },
  { at: 23.5, label: 'Day closes', time: '23:30', state: 'later' },
];

export const queue: QueueItem[] = [
  { id: id('cas', '7f3k'), kind: 'Held payment', title: 'New payee after a new phone', meta: 'Rule: new device, large amount', deadline: '6 min left', urgency: 'soon' },
  { id: id('cas', '7f2m'), kind: 'Screening hit', title: 'Name close to a list entry', meta: '78% match, other birth year', deadline: '1 h 12 min', urgency: 'calm' },
  { id: id('exc', '5519'), kind: 'Difference', title: 'Bank statement without a movement', meta: 'Instant network, 13:02', deadline: '2 h 40 min', urgency: 'calm' },
  { id: id('chg', '0208'), kind: 'Change to sign', title: 'Fees, transfers inside', meta: '4 values, first signature missing', deadline: 'Today', urgency: 'calm' },
  { id: id('dsp', '3301'), kind: 'Dispute', title: 'Paid twice at one shop', meta: 'Merchant answered', deadline: '1 day late', urgency: 'late', takenBy: 'Dawit K.' },
  { id: id('cas', '7ez1'), kind: 'Held payment', title: 'Ten payments in four minutes', meta: 'Rule: many receivers', deadline: '18 min left', urgency: 'calm' },
  { id: id('app', '9012'), kind: 'Agent application', title: 'Second outlet in Hawassa', meta: 'Site photos are complete', deadline: '2 days', urgency: 'calm' },
];
export const amounts: Record<string, number> = { [id('cas', '7f3k')]: 4_850_000, [id('exc', '5519')]: 1_200_000, [id('dsp', '3301')]: 64_500, [id('cas', '7ez1')]: 1_940_000 };

export const stops: Stop[] = [
  { key: 'w', icon: Wallet, title: 'Main wallet', sub: 'S•••• T••••••' },
  { key: 'h', icon: Lock, title: 'Held', sub: 'since 14:07:31', held: true },
  { key: 'n', icon: Network, title: 'Instant network', sub: 'Route chosen: fastest' },
  { key: 'b', icon: Landmark, title: 'Account at a bank', sub: '•••• 4471' },
];
export const legsPending: Leg[] = [
  { state: 'done', label: 'Reserved', time: '0.2 s' },
  { state: 'done', label: 'Sent', time: '14:07:32' },
  { state: 'running', label: 'Waiting for an answer', time: 'asked 3 times' },
];
export const legsDone: Leg[] = [
  { state: 'done', label: 'Reserved', time: '0.2 s' },
  { state: 'done', label: 'Sent', time: '14:07:32' },
  { state: 'done', label: 'Confirmed', time: '14:09:04' },
];

export const voters: Voter[] = [
  { name: 'Hana B.', role: 'Product manager', state: 'asked', at: '11:20' },
  { name: 'You', role: 'Compliance officer', state: 'waiting' },
  { name: 'Second look', role: 'In the safety console', state: 'waiting' },
  { name: 'Yonas G.', role: 'Product manager', state: 'barred', note: 'May not sign: prepared a part of it' },
];

export const networks = [
  { icon: Network, name: 'Instant network', state: 'Slower than usual', bad: true, p: '98.1%', t: '9.4 s', spark: [2, 2, 3, 2, 2, 3, 2, 4, 7, 9] },
  { icon: CreditCard, name: 'Card processor', state: 'Normal', p: '99.7%', t: '0.4 s', spark: [4, 4, 5, 4, 4, 4, 5, 4, 4, 4] },
  { icon: Landmark, name: 'Core banking', state: 'Normal', p: '99.9%', t: '0.2 s', spark: [3, 3, 3, 4, 3, 3, 3, 3, 4, 3] },
  { icon: Smartphone, name: 'SMS', state: 'Normal', p: '99.2%', t: '3.1 s', spark: [5, 4, 5, 6, 5, 5, 4, 5, 5, 5] },
  { icon: Store, name: 'Bill payments', state: 'Normal', p: '99.4%', t: '1.6 s', spark: [3, 4, 4, 3, 4, 4, 4, 3, 4, 4] },
];

export const streams = {
  in: [
    { key: 'agents', label: 'Cash in at agents', value: 212_400_000 },
    { key: 'banks', label: 'From banks', value: 168_900_000 },
    { key: 'pay', label: 'Salaries', value: 74_300_000 },
    { key: 'cards', label: 'Cards', value: 41_200_000 },
  ],
  out: [
    { key: 'cash', label: 'Cash out', value: 176_300_000 },
    { key: 'banks2', label: 'To banks', value: 121_800_000 },
    { key: 'shops', label: 'Shops', value: 94_700_000 },
    { key: 'bills', label: 'Bills and airtime', value: 52_600_000 },
    { key: 'fees', label: 'Fees and taxes', value: 6_100_000 },
  ],
};

export const journals = [
  { ref: 'K7QF-2M9D-81X', what: 'Transfer to another bank', at: '14:09:04', kind: 'Payment', minor: 4_862_075 },
  { ref: 'M2XA-77PQ-04D', what: 'Cash in at an agent', at: '14:08:51', kind: 'Payment', minor: 120_000 },
  { ref: 'B4TT-90JK-33W', what: 'Purchase in a shop', at: '14:08:47', kind: 'Payment', minor: 64_500 },
  { ref: 'ADJ-2212-07', what: 'Money without an owner returned', at: '13:55:12', kind: 'Adjustment', minor: 1_200_000 },
  { ref: 'H8WE-10RS-62T', what: 'Electricity bill', at: '13:54:40', kind: 'Payment', minor: 231_250 },
];

export const company = [
  { icon: Building2, name: 'Main account', no: '•••• 1180', value: 184_220_550 },
  { icon: Wallet, name: 'Company wallet', no: '•••• 0093', value: 12_906_000 },
  { icon: Store, name: 'Shop sales, not settled', no: 'Tomorrow, 09:30', value: 3_481_275 },
];

/** Eight weeks of daily sums: salary days stand out, one holiday is closed. */
export const heat = Array.from({ length: 51 }, (_, i) => {
  const row = i % 7;
  const week = Math.floor(i / 7);
  const d = new Date(Date.UTC(2026, 9, 26 + i));
  const dom = d.getUTCDate();
  const base = [62, 58, 60, 64, 88, 71, 34][row] + ((i * 37) % 13);
  const v = dom >= 26 && dom <= 28 ? base + 80 : base;
  return { row, week, date: d.toLocaleDateString('en-GB', { day: 'numeric', month: 'short', timeZone: 'UTC' }), value: i === 24 ? null : v * 1_000_000, note: dom === 27 ? 'salary day' : i === 24 ? 'public holiday' : undefined };
});

/** Payments per minute in the last hour. */
export const minutes = Array.from({ length: 60 }, (_, i) => Math.round(520 + 90 * Math.sin(i / 7) + ((i * 53) % 61) - (i > 40 && i < 46 ? 210 : 0)));
