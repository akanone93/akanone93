// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** The statement that staff sign, and the content behind its digest, read into what a page shows. */
import { decimals, type Money } from '../money';
import { type Content, read } from './canonical';
import { digestOf, fingerprint } from './digest';

/** What the acting module wrote: the statement for the key and the complete content, both canonical. */
export type Offer = { statement: string; content: string };

const KINDS = ['adjustment', 'batch', 'resolution', 'reversal', 'config', 'policy', 'access', 'stop_lift', 'rebuild'];
const EFFECTS = ['tightens', 'neutral', 'loosens'] as const;
export type Effect = (typeof EFFECTS)[number];

const NEEDED = ['kind', 'op', 'ref', 'digest', 'effect', 'not_before', 'expires'];
const WITH_MONEY = ['amount', 'currency', 'to'];
const MEMBERS = [...NEEDED, ...WITH_MONEY];

export type Statement = {
  kind: string;
  op: string;
  ref: string;
  digest: string;
  effect: Effect;
  money: Money | null;
  to: string | null;
  notBefore: string;
  expires: string;
};

export type Type = 'money' | 'count' | 'percent' | 'instant' | 'id' | 'text';
export type Value = { type: 'money'; money: Money } | { type: Exclude<Type, 'money'>; texts: readonly string[] };

/**
 * One line of a content: which members hold its values. `was` and `will` make a line that changes,
 * `is` a line that is only told. The words come from the messages, the values only from the content.
 */
export type Line = { label: string; note?: string; type: Type; currency?: string } & (
  | { was: string; will: string }
  | { is: string }
);

/** How the content of one operation is read. A member that no line names makes it unreadable. */
export type Form = { title: string; subject?: { member: string; words: Record<string, string> }; lines: Line[] };
export type Forms = Record<string, Form>;

export type Change = { label: string; note?: string; was: Value | null; will: Value | null };
export type Fact = { label: string; note?: string; value: Value };

export type Why = 'form' | 'digest' | 'unknown' | 'contradicts';
export type Unreadable = { ok: false; offer: Offer; why: Why };
export type Readable = {
  ok: true;
  offer: Offer;
  statement: Statement;
  title: string;
  changes: Change[];
  facts: Fact[];
  /** Values that the content repeats without changing them. */
  same: number;
  fingerprint: string[];
};
export type Reading = Readable | Unreadable;

/** An instant with milliseconds in UTC that exists in the calendar. */
export function isInstant(text: string): boolean {
  if (!/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/.test(text)) return false;
  const time = Date.parse(text);
  return Number.isFinite(time) && new Date(time).toISOString() === text;
}

const isWhole = (text: string) => /^(0|-?[1-9]\d{0,29})$/.test(text);
const isCode = (text: string) => /^[a-z0-9][a-z0-9_.-]{0,63}$/.test(text);

function moneyOf(minor: string, currency: string | undefined): Money | null {
  return isWhole(minor) && currency && decimals(currency) !== null ? { minor, currency } : null;
}

function readStatement(text: string): Statement | null {
  const content = read(text);
  if (!content || [...content.keys()].some((name) => !MEMBERS.includes(name))) return null;
  const at = (name: string) => {
    const value = content.get(name);
    return typeof value === 'string' ? value : '';
  };
  const effect = EFFECTS.find((e) => e === at('effect'));
  if ([...content.values()].some((value) => typeof value !== 'string') || !NEEDED.every(at) || !effect) return null;
  if (!KINDS.includes(at('kind')) || !isInstant(at('not_before')) || !isInstant(at('expires'))) return null;
  const money = content.has('amount') ? moneyOf(at('amount'), at('currency')) : null;
  if (content.has('amount') !== content.has('currency') || (content.has('amount') && !money)) return null;
  return {
    kind: at('kind'),
    op: at('op'),
    ref: at('ref'),
    digest: at('digest'),
    effect,
    money,
    to: at('to') || null,
    notBefore: at('not_before'),
    expires: at('expires'),
  };
}

const PLAIN: Record<Exclude<Type, 'money'>, (text: string) => boolean> = {
  count: isWhole,
  percent: (text) => /^-?(0|[1-9]\d{0,8})(\.\d{1,8})?$/.test(text),
  instant: isInstant,
  id: (text) => /^[!-~]+$/.test(text),
  text: () => true,
};

/** Hands out the members of a content and remembers which of them nobody has asked for. */
class Members {
  readonly left: Set<string>;
  constructor(private readonly content: Content) {
    this.left = new Set(content.keys());
  }
  has(name: string): boolean {
    return this.content.has(name);
  }
  /** The texts of a member: one, or those of its list. None if the content does not have it. */
  texts(name: string): readonly string[] {
    this.left.delete(name);
    const value = this.content.get(name) ?? [];
    return typeof value === 'string' ? [value] : value;
  }
  /** The text of a member that must not be a list. */
  text(name: string): string | undefined {
    const [text, more] = this.texts(name);
    return more === undefined ? text : undefined;
  }
  value(name: string, line: Line): Value | null {
    const { type } = line;
    if (type !== 'money') {
      const texts = this.texts(name);
      const list = type === 'text' || type === 'id';
      const good = texts.length > 0 && (list || texts.length === 1) && texts.every(PLAIN[type]);
      return good ? { type, texts } : null;
    }
    const money = moneyOf(this.text(name) ?? '', this.text(line.currency ?? 'currency'));
    return money && { type, money };
  }
}

function readLines(form: Form, members: Members) {
  const changes: Change[] = [];
  const facts: Fact[] = [];
  let same = 0;
  for (const line of form.lines) {
    const { label, note } = line;
    const names = 'is' in line ? [line.is] : [line.was, line.will];
    const values = names.map((name) => members.value(name, line));
    const unread = names.some((name, i) => members.has(name) && !values[i]);
    if (unread || values.every((value) => !value)) return null;
    const [first = null, second = null] = values;
    if ('is' in line) {
      if (first) facts.push({ label, note, value: first });
    } else if (JSON.stringify(first) === JSON.stringify(second)) same += 1;
    else changes.push({ label, note, was: first, will: second });
  }
  return { changes, facts, same };
}

/** The word for the subject of a content, or its code. A sentence in this place is refused. */
function subjectOf({ member, words }: { member: string; words: Record<string, string> }, members: Members) {
  const code = members.text(member) ?? '';
  if (Object.hasOwn(words, code)) return words[code] ?? null;
  return isCode(code) ? code : null;
}

/**
 * Reads an offer. The digest is computed here from the content that is shown; title, lines and values
 * come from that content alone. What cannot be read completely is refused, so that nobody signs a
 * value that was not on the page.
 */
export async function readOffer(offer: Offer, forms: Forms): Promise<Reading> {
  const refuse = (why: Why): Unreadable => ({ ok: false, offer, why });
  const statement = readStatement(offer.statement);
  const content = read(offer.content);
  if (!statement || !content) return refuse('form');
  const digest = await digestOf(offer.content);
  const short = fingerprint(digest);
  if (digest !== statement.digest || !short) return refuse('digest');
  const form = Object.hasOwn(forms, statement.op) ? forms[statement.op] : undefined;
  if (!form) return refuse('unknown');

  const signed = read(offer.statement);
  const members = new Members(content);
  for (const name of MEMBERS) {
    if (!content.has(name) || !signed?.has(name)) continue;
    if (members.text(name) !== signed.get(name)) return refuse('contradicts');
  }
  const subject = form.subject && subjectOf(form.subject, members);
  const lines = readLines(form, members);
  if (subject === null || !lines || members.left.size > 0) return refuse('unknown');
  return {
    ok: true,
    offer,
    statement,
    title: subject ? `${form.title}, ${subject}` : form.title,
    ...lines,
    fingerprint: short,
  };
}

/** Labels of the lines whose value differs between two readings of the same thing. */
export function differing(before: Readable, after: Readable): string[] {
  const all = (r: Readable) =>
    new Map([...r.changes, ...r.facts].map((line) => [line.label, JSON.stringify(line)] as const));
  const [old, now] = [all(before), all(after)];
  return [...new Set([...old.keys(), ...now.keys()])].filter((label) => old.get(label) !== now.get(label));
}
