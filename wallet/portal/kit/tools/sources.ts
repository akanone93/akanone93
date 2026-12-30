// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
/** Reads the page cards and the interface descriptions. What cannot be read is a fault, never a guess. */

export type Call = { op: string; cls?: string };
export type Card = {
  id: string;
  title: string;
  file: string;
  addresses: string[];
  layout: string;
  who: 'nobody' | 'signedIn' | 'right';
  rights: string[];
  all: boolean;
  calls: Call[];
};
export type Field = { type: string; repeated: boolean; optional: boolean; rule: string };
export type Operation = {
  input: string;
  output: string;
  service: string;
  rights: string[];
  approval: string;
  effect: string;
};
export type Proto = {
  messages: Map<string, Map<string, Field>>;
  enums: Map<string, string[]>;
  operations: Map<string, Operation>;
  modules: Set<string>;
};

const camel = (name: string): string => name.replace(/_([a-z0-9])/g, (_, c: string) => c.toUpperCase());
const ticked = (text: string): string[] => [...text.matchAll(/`([^`]+)`/g)].map((m) => m[1] ?? '');

function opening(line: string): Pick<Card, 'addresses' | 'layout' | 'who' | 'rights' | 'all'> | null {
  const [where, layout, ...rest] = line.split(' · ');
  if (!where || !layout || rest.length === 0) return null;
  const need = rest.join(' · ');
  const rights = ticked(need).filter((right) => /^(wallet|company|shop)\./.test(right));
  const who = rights.length > 0 ? 'right' : /^nobody/.test(need) ? 'nobody' : 'signedIn';
  const all = / and /.test(need);
  return { addresses: ticked(where).filter((a) => a.startsWith('/')), layout: layout.trim(), who, rights, all };
}

/** The calls that a card names: `module.Operation`, with the class that stands behind it. */
export function callsOf(body: string, modules: Set<string>): Call[] {
  const found = new Map<string, Call>();
  for (const [, module, name, cls] of body.matchAll(/`([a-z]+)\.([A-Z]\w*)`(?:\s*\(`(S\d|phone\+?)`)?/g)) {
    if (!module || !name || !modules.has(module)) continue;
    const op = `${module}.${name}`;
    const before = found.get(op)?.cls;
    const higher = [before, cls]
      .filter((c): c is string => c !== undefined && c !== '')
      .sort()
      .at(-1);
    found.set(op, higher ? { op, cls: higher } : { op });
  }
  return [...found.values()].sort((a, b) => a.op.localeCompare(b.op));
}

export function readCards(file: string, text: string, modules: Set<string>): { cards: Card[]; faults: string[] } {
  const cards: Card[] = [];
  const faults: string[] = [];
  for (const block of text.split(/^### /m).slice(1)) {
    const [head = '', ...lines] = block.split('\n');
    const title = head.match(/^([A-Z]{2}-\d+) (.+)$/);
    if (!title) continue;
    const first = lines.find((line) => line.trim() !== '') ?? '';
    const read = opening(first);
    const [, id = '', name = ''] = title;
    if (!read || read.addresses.length === 0) faults.push(`${file}: ${id} has no line of addresses`);
    else cards.push({ id, title: name, file, ...read, calls: callsOf(lines.join('\n'), modules) });
  }
  return { cards, faults };
}

function list(declaration: string, key: string): string[] {
  const found = declaration.match(new RegExp(`\\b${key}: \\[([^\\]]*)\\]`));
  return [...(found?.[1] ?? '').matchAll(/"([^"]+)"/g)].map((m) => m[1] ?? '');
}

function readService(proto: Proto, name: string, body: string): void {
  const module = name.replace(/Service$/, '').toLowerCase();
  proto.modules.add(module);
  for (const block of body.split(/^ {2}rpc /m).slice(1)) {
    const head = block.match(/^(\w+)\((\w+)\) returns \((\w+)\)/);
    if (!head) throw new Error(`${name}: an rpc that cannot be read`);
    const [, rpc = '', input = '', output = ''] = head;
    proto.operations.set(`${module}.${rpc}`, {
      input,
      output,
      service: `wallet.v1.${name}`,
      rights: list(block, 'permission'),
      approval: block.match(/approval: APPROVAL_REQUIREMENT_(\w+)/)?.[1] ?? 'UNKNOWN',
      effect: block.match(/effect: EFFECT_(\w+)/)?.[1] ?? 'UNKNOWN',
    });
  }
}

function readMessage(body: string): Map<string, Field> {
  const fields = new Map<string, Field>();
  let comment = '';
  for (const raw of body.split('\n')) {
    const line = raw.trim();
    if (line.startsWith('//')) {
      comment += ` ${line.slice(2).trim()}`;
      continue;
    }
    const field = line.match(/^(repeated |optional )?(map<[^>]+>|[\w.]+) (\w+) = \d+/);
    if (field) {
      const [, mark = '', type = '', name = ''] = field;
      const rule = comment.match(/Type: ([^.]+)\./)?.[1] ?? '';
      const repeated = mark === 'repeated ';
      fields.set(camel(name), { type, repeated, optional: mark === 'optional ' || /^oneof/.test(type), rule });
    }
    comment = '';
  }
  return fields;
}

/** Adds the services, messages and enums of one file. A message may be empty: it is still known. */
export function readProto(proto: Proto, text: string): void {
  for (const [, kind, name = '', body = ''] of text.matchAll(
    /^(service|message|enum) (\w+) \{(?:\}|\n([\s\S]*?)^\})/gm,
  )) {
    if (kind === 'service') readService(proto, name, body);
    else if (kind === 'message') proto.messages.set(name, readMessage(body));
    else
      proto.enums.set(
        name,
        [...body.matchAll(/^\s*([A-Z0-9_]+) = \d+/gm)].map((m) => m[1] ?? ''),
      );
  }
}

export const emptyProto = (): Proto => ({
  messages: new Map(),
  enums: new Map(),
  operations: new Map(),
  modules: new Set(),
});
