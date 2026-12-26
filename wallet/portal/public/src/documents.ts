// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** What the answers of the public operations hold, by their interface descriptions. */
import { type Amount, day, list, money, object, oneCurrency, oneOf, optional, taken, text } from './read';

const KINDS = {
  ACCOUNT_DOCUMENT_KIND_STATEMENT: 'Statement',
  ACCOUNT_DOCUMENT_KIND_RECEIPT: 'Receipt',
  ACCOUNT_DOCUMENT_KIND_ACCOUNT_PROOF: 'Proof of an account',
  ACCOUNT_DOCUMENT_KIND_BALANCE_CERTIFICATE: 'Certificate of a balance',
};
const ENTRY_STATES = {
  ACCOUNT_ENTRY_STATE_PENDING: 'Not yet complete',
  ACCOUNT_ENTRY_STATE_COMPLETED: 'Paid',
  ACCOUNT_ENTRY_STATE_FAILED: 'Failed',
  ACCOUNT_ENTRY_STATE_RETURNED: 'Given back',
  ACCOUNT_ENTRY_STATE_REVERSED: 'Reversed',
  ACCOUNT_ENTRY_STATE_REFUNDED: 'Given back',
};
/** States in which the money of a document did not stay where it says (ACC-045). */
const UNDONE: ReadonlySet<string> = new Set(['Failed', 'Given back', 'Reversed']);

const verdict = object({
  verdict: oneOf({ ACCOUNT_VERDICT_GENUINE: 'genuine', ACCOUNT_VERDICT_UNKNOWN: 'unknown' }),
  kind: optional(oneOf(KINDS)),
  state: optional(oneOf(ENTRY_STATES)),
  movementReference: optional(text(80)),
  amount: optional(money),
  fee: optional(money),
  tax: optional(money),
  bookedAt: optional(day),
  maskedParties: list(text(), 4),
  maskedNumber: optional(text(40)),
  fromDate: optional(day),
  toDate: optional(day),
  balance: optional(money),
});

export type Found = { rows: [string, string | null][]; undone: string | null };

/** A document that the institution has signed, or null. */
export function documentOf(value: unknown): Found | null {
  const found = taken((v) => {
    const all = verdict(v);
    oneCurrency(all.amount, all.fee, all.tax, all.balance);
    return all;
  }, value);
  if (found?.verdict !== 'genuine') return null;
  const shown = (amount: Amount | null) => amount?.text ?? null;
  return {
    undone: found.state && UNDONE.has(found.state) ? found.state : null,
    rows: [
      ['Document', found.kind],
      ['State', found.state],
      ['Amount', shown(found.amount)],
      ['Fee', shown(found.fee)],
      ['Tax', shown(found.tax)],
      ['Balance', shown(found.balance)],
      ['Reference', found.movementReference],
      ['Booked', found.bookedAt],
      ['From', found.fromDate],
      ['To', found.toDate],
      ['Account', found.maskedNumber],
      ['Parties', found.maskedParties.length ? found.maskedParties.join('\n') : null],
    ],
  };
}

const certificate = object({
  state: oneOf({
    SAVINGS_DEPOSIT_STATE_OPEN: 'Open',
    SAVINGS_DEPOSIT_STATE_CLOSING: 'Being closed',
    SAVINGS_DEPOSIT_STATE_CLOSED: 'Closed',
    SAVINGS_DEPOSIT_STATE_MATURED: 'Matured',
    SAVINGS_DEPOSIT_STATE_RENEWED: 'Renewed',
    SAVINGS_DEPOSIT_STATE_PAID_OUT: 'Paid out',
  }),
  amount: money,
  openedOn: day,
  maturesOn: day,
});

export function certificateOf(value: unknown): Found | null {
  const found = taken(certificate, value);
  return (
    found && {
      undone: null,
      rows: [
        ['Document', 'Certificate of a deposit'],
        ['State', found.state],
        ['Amount', found.amount.text],
        ['Opened', found.openedOn],
        ['Matures', found.maturesOn],
      ],
    }
  );
}

const quantity = (value: unknown): string => {
  const milli = text(15)(value);
  if (!/^\d+$/.test(milli)) return text(0)(null);
  const padded = milli.padStart(4, '0');
  return `${padded.slice(0, -3)}.${padded.slice(-3)}`.replace(/\.?0+$/, '');
};

const invoice = object({
  invoiceId: text(40),
  number: optional((v) => (Number.isInteger(v) ? String(v) : text(0)(null))),
  series: optional(text(20)),
  customerRef: optional(text(80)),
  lines: list(
    object({
      descriptionRef: text(),
      quantityMilli: optional(quantity),
      unitPrice: money,
      tax: optional(object({ value: optional((v) => (Number.isInteger(v) ? String(v) : text(0)(null))) })),
    }),
    500,
  ),
  net: money,
  tax: money,
  gross: money,
  paid: money,
  open: money,
  dueDate: day,
  reference: optional(text(80)),
  state: oneOf({
    BUSINESS_INVOICE_STATE_SENT: 'Open',
    BUSINESS_INVOICE_STATE_SEEN: 'Open',
    BUSINESS_INVOICE_STATE_PARTLY_PAID: 'Partly paid',
    BUSINESS_INVOICE_STATE_PAID: 'Paid',
    BUSINESS_INVOICE_STATE_OVERDUE: 'Open, past the day due',
    BUSINESS_INVOICE_STATE_CANCELLED: 'Cancelled',
  }),
  remindersSent: optional((v) => v),
  reminderPlan: optional((v) => v),
});

export type Invoice = {
  rows: [string, string | null][];
  lines: { what: string; count: string; price: string }[];
  state: string;
};

/** What stands on an invoice. Whom it is for and how often it was reminded is not shown (PRT-563). */
export function invoiceOf(value: unknown): Invoice | null {
  const found = taken((v) => {
    const all = object({ invoice })(v).invoice;
    oneCurrency(all.net, all.tax, all.gross, all.paid, all.open, ...all.lines.map((line) => line.unitPrice));
    return all;
  }, value);
  return (
    found && {
      state: found.state,
      lines: found.lines.map((line) => ({
        what: line.descriptionRef,
        count: line.quantityMilli ?? '0',
        price: line.unitPrice.text,
      })),
      rows: [
        ['Number', found.number === null ? null : `${found.series ?? ''}${found.number}`],
        ['Net', found.net.text],
        ['Tax', found.tax.text],
        ['Sum', found.gross.text],
        ['Paid', found.paid.text],
        ['Open', found.open.text],
        ['Day due', found.dueDate],
        ['Reference', found.reference],
      ],
    }
  );
}

const notice = object({
  noticeId: text(40),
  services: list(text(60), 40),
  channels: list(text(60), 20),
  text: text(1000),
  from: day,
  expectedUntil: optional(day),
  state: oneOf({ SUPPORT_NOTICE_STATE_PUBLISHED: 'published', SUPPORT_NOTICE_STATE_OVER: 'over' }),
});

export function noticesOf(value: unknown) {
  return taken(object({ notices: list(notice, 50) }), value)?.notices.filter((n) => n.state === 'published') ?? null;
}

const article = object({
  code: (v) => {
    const code = text(60)(v);
    return /^[\w.-]+$/.test(code) ? code : text(0)(null);
  },
  version: optional((v) => v),
  language: text(20),
  title: text(),
  body: optional(text(10_000)),
  audio: optional((v) => v),
  links: optional((v) => v),
  offlineRank: optional((v) => v),
});

export const articlesOf = (value: unknown) =>
  taken(object({ articles: list(article, 50), notices: optional((v) => v) }), value)?.articles ?? null;

export const articleOf = (value: unknown) => taken(object({ article }), value)?.article ?? null;
