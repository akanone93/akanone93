// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Reads the parts of a described page. A part without its right is left out; each part fails alone. */
import type { Client } from './client';
import type { Description, Read } from './describe';
import { may, type Rights } from './guard';
import type { Input } from './inputs';
import type { Card, Operation } from './model';
import { type Part, partOf } from './parts';
import type { Record_, Value, Wire } from './wire';

/** No page asks more than this when it opens (PRT-011); all parts are asked at once. */
export const MOST_REQUESTS = 12;

const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;

type Params = Readonly<Record<string, string>>;

/** The period that a part shows until somebody names another. */
const DAYS = 30;

/** What a page says by itself where the address says nothing: the last days, and the language of the portal. */
function byItself(name: string, rule: string): string | undefined {
  if (rule === 'language') return 'en';
  if (!/^(calendar|business) date$/.test(rule)) return undefined;
  const back = /^from/.test(name) ? DAYS - 1 : /^to/.test(name) ? 0 : null;
  return back === null ? undefined : new Date(Date.now() - back * 86_400_000).toISOString().slice(0, 10);
}

/** No more records than this are offered to choose from. */
const MOST_CHOICES = 20;
const NAME = /^[\w-]{1,64}$/;

/** The different records in these answers that have all of the names, as members for an address. */
function named(answers: readonly Value[], names: readonly string[]): Params[] {
  const found = new Map<string, Params>();
  const look = (value: Value | undefined, depth: number): void => {
    if (typeof value !== 'object' || value === null || depth > 6 || found.size >= MOST_CHOICES) return;
    if (Array.isArray(value)) {
      for (const item of value) look(item, depth + 1);
      return;
    }
    const own = names.map((name) => [name, value[name]] as const);
    if (own.every(([, member]) => ['string', 'number'].includes(typeof member) && NAME.test(String(member)))) {
      const record = Object.fromEntries(own.map(([name, member]) => [name, String(member)]));
      found.set(JSON.stringify(record), record);
      return;
    }
    for (const item of Object.values(value)) look(item, depth + 1);
  };
  if (names.length > 0) for (const answer of answers) look(answer, 0);
  return [...found.values()];
}

export type EngineTables = {
  operationOf: (op: string) => Operation | null;
  fieldsOf: Wire['fieldsOf'];
  statesOf: Wire['statesOf'];
  blockOf: (op: string, chosen: Readonly<Record<string, string>>) => Record_;
  pages: readonly Card[];
  /** Operation to the rights that open it, one of which is enough. */
  openedBy: Readonly<Record<string, string>>;
  /** The kind of ID that the session gives, so that no record of an address is of this kind. */
  ownRule?: string;
  /** The kind of ID of a page whose first read does not say it. */
  kinds?: Readonly<Record<string, string>>;
  /** For an operation that no right names. */
  opensUnnamed: (op: string) => boolean;
};

export function engineOf(portal: EngineTables) {
  const cardOf = (id: string): Card | undefined => portal.pages.find((card) => card.id === id);

  /** The request of a read from the address: only members that the operation has. */
  function requestOf(op: string, params: Params): Record_ {
    const fields = portal.fieldsOf(portal.operationOf(op)?.input ?? '') ?? new Map();
    const id = params.id;
    const out: Record_ = {};
    const uuids = [...fields].filter(([, field]) => field.rule === 'uuid' && !field.optional);
    for (const [name, field] of fields) {
      const count = params[name.replace(/Number$/, '')];
      if (/^u?int32$/.test(field.type) && name.endsWith('Number') && count && /^\d{1,9}$/.test(count)) {
        out[name] = Number(count);
      }
      // An ID without a prefix belongs to the one member that needs such an ID.
      if (id && UUID.test(id) && field.rule === 'uuid' && uuids.length === 1 && !field.optional) out[name] = id;
      if (id && field.rule === 'entity' && !field.optional && /^[a-z]{3}_/.test(id)) out[name] = id;
      if (/^u?int(32|64)$/.test(field.type) && /^\d{1,9}$/.test(params[name] ?? '')) {
        out[name] = field.type.endsWith('64') ? (params[name] ?? '') : Number(params[name]);
      }
      const value =
        params[name] ??
        (field.optional ? undefined : byItself(name, field.rule)) ??
        (id && /^[a-z]{3}_$/.test(field.rule) && id.startsWith(field.rule) ? id : undefined);
      if (value !== undefined && field.type === 'string' && !field.repeated) out[name] = value;
    }
    return { ...portal.blockOf(op, params), ...out };
  }

  /** Every page of the record with this ID: those with a read that takes an ID of this kind (PRT-062). */
  function pagesOf(id: string, rights: Rights): { page: string; title: string; address: string }[] {
    if (!UUID.test(id) && !/^[a-z]{3}_[0-9a-z]{26}$/.test(id)) return [];
    const [, prefix = ''] = id.match(/^([a-z]{3})_[0-9a-z]{26}$/) ?? [];
    // The first read that needs an ID says of what kind the record of the page is; the others only add to it.
    const wants = (card: Card): boolean => {
      const kind = portal.kinds?.[card.id];
      if (kind) return kind === prefix;
      const reads = card.calls.map((call) => portal.operationOf(call.op)).filter((op) => op?.effect === 'READS');
      const fields = reads.map((op) => [...(portal.fieldsOf(op?.input ?? '') ?? [])].map(([, field]) => field));
      const ids = fields.map((of) =>
        of.filter(
          (field) => field.rule !== portal.ownRule && (field.rule === 'uuid' || /^[a-z]{3}_$/.test(field.rule)),
        ),
      );
      const needed = ids.map((of) => of.filter((field) => !field.optional)).find((of) => of.length > 0);
      const rule = prefix === '' ? 'uuid' : `${prefix}_`;
      // An ID without a kind belongs to a page only if its read needs exactly that.
      if (needed) return needed.some((field) => field.rule === rule) && (rule !== 'uuid' || needed.length === 1);
      return prefix !== '' && ids.flat().some((field) => field.rule === rule);
    };
    return portal.pages.flatMap((card) => {
      const address = card.addresses.find((a) => /^[^:]*:id(\/[^:]*)?$/.test(a));
      if (!address || !may(card, rights) || !wants(card)) return [];
      return [{ page: card.id, title: card.title, address: address.replace(':id', id) }];
    });
  }

  /** Whether a right of the person opens the operation, by the permission tables. */
  function opens(op: string, rights: Rights): boolean {
    const named = portal.openedBy[op];
    if (named !== undefined) return named.split(' ').some((right) => rights.has(right));
    return portal.opensUnnamed(op);
  }

  /** A part or action is shown only if a right of the person opens the operation behind it (PRT-002). */
  function visibleReads(description: Description, rights: Rights): Read[] {
    const open = description.reads.filter((read) => (!read.right || rights.has(read.right)) && opens(read.op, rights));
    return open.slice(0, MOST_REQUESTS);
  }

  /** The members that the operation needs and the address does not name. */
  function missing(op: string, params: Params): string[] {
    const request = requestOf(op, params);
    const fields = portal.fieldsOf(portal.operationOf(op)?.input ?? '') ?? new Map();
    const needed = [...fields].filter(([, field]) => !field.optional && !field.repeated && field.type !== 'bool');
    return needed.map(([name]) => name).filter((name) => request[name] === undefined);
  }

  /**
   * Whether the address says all that the read needs. What needs a reason or a text of a person is an action
   * of the page: opening a page never asks for it.
   */
  const askable = (op: string, params: Params): boolean => missing(op, params).length === 0;

  /**
   * What a person can type to open the part, or nothing if it needs a reason, a personal value or more than
   * plain values: those never stand in an address.
   */
  function typed(op: string, params: Params): Input[] {
    const fields = portal.fieldsOf(portal.operationOf(op)?.input ?? '') ?? new Map();
    const inputs = missing(op, params).map((name) => {
      const { type = '', rule = '' } = fields.get(name) ?? {};
      const choices = portal.statesOf(type).filter((code) => !code.endsWith('_UNSPECIFIED'));
      const plain = type === 'string' || /^u?int(32|64)$/.test(type) || choices.length > 0;
      const said = rule === 'personal' || rule === 'text' || /reason/i.test(name);
      return plain && !said ? { name, rule: type === 'string' ? rule : 'number', optional: false, choices } : null;
    });
    const all = inputs.filter((input) => input !== null);
    return all.length === inputs.length ? all : [];
  }

  /**
   * Calls each visible part at once and reports each as it arrives. A part that the address does not name is
   * looked for in the records that the others brought: one is read, several are offered to choose from.
   */
  async function load(
    client: Client,
    description: Description,
    rights: Rights,
    params: Params,
    arrived: (part: string, state: Part) => void,
  ): Promise<void> {
    const card = cardOf(description.id);
    if (!card || !may(card, rights)) return;
    const call = client.forPage(card);
    const answers = new Map<string, Record_>();
    const ask = async (read: Read, all: Params) => {
      const outcome = await call(read.op, requestOf(read.op, all));
      if (outcome.kind === 'ok') answers.set(read.part, outcome.value);
      arrived(read.part, partOf({ state: 'loading' }, outcome, { filtered: false }));
    };
    const reads = visibleReads(description, rights);
    await Promise.all(reads.filter((read) => askable(read.op, params)).map((read) => ask(read, params)));
    // In the order of the page, not of their arrival: the choices never stand in another order.
    const known = reads.flatMap((read) => answers.get(read.part) ?? []);
    await Promise.all(
      reads
        .filter((read) => !askable(read.op, params))
        .map(async (read) => {
          const choices = named(known, missing(read.op, params));
          const [only] = choices;
          if (only && choices.length === 1) return ask(read, { ...params, ...only });
          arrived(read.part, { state: 'empty', why: 'unnamed', choices, typed: typed(read.op, params) });
        }),
    );
  }

  return { cardOf, pagesOf, requestOf, askable, opens, visibleReads, load };
}
