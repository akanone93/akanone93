// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The value a typed text stands for in a state entry (ACT-001, STA-002): a literal of the entry's declared type, or a
 * PXL expression. A quick action knows its entry only by the path a person typed, so the types of all paths are read
 * from the documents first.
 */

import { enums as registryEnums } from "@plux/schema";
import { formsOf } from "../panels/forms-model.ts";
import { readState } from "../state-designer/state-model.ts";
import { typesOf } from "../types/type-model.ts";

/** The declared type of a state entry, with the values of an enum. */
export interface StateType {
  readonly type: string;
  readonly members?: readonly string[];
}

const isObj = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** The values of the enums the documents and the widget registry declare, by the enum's name. */
function enumsOf(docs: readonly unknown[]): ReadonlyMap<string, readonly string[]> {
  return new Map([
    ...registryEnums.map((e) => [e.name, e.values.map((v) => v.name)] as const),
    ...docs.flatMap(typesOf).flatMap((t) => {
      const members = isObj(t.json) ? t.json["enum"] : undefined;
      return Array.isArray(members) ? [[t.name, members.map(String)] as const] : [];
    }),
  ]);
}

/** The type of every state path an action of a page can write: `<scope>.<name>` and a form's `page.<form>.values.<field>`. */
export function stateTypes(docs: {
  readonly app?: unknown;
  readonly plugin?: unknown;
  readonly page?: unknown;
}): ReadonlyMap<string, StateType> {
  const enums = enumsOf([docs.app, docs.plugin]);
  const out = new Map<string, StateType>();
  const add = (path: string, type: string) => {
    const members = enums.get(type.replace(/\?$/, ""));
    out.set(path, { type, ...(members === undefined ? {} : { members }) });
  };
  for (const scope of ["app", "plugin", "page"] as const) {
    for (const entry of readState(docs[scope])) {
      add(`${scope}.${entry.name}`, entry.type);
    }
  }
  for (const form of formsOf(docs.page)) {
    for (const field of form.fields) {
      add(`page.${form.name}.values.${field.name}`, field.type);
      add(`page.${form.name}.touched.${field.name}`, "bool");
    }
  }
  return out;
}

/** The types whose literals are JSON strings of one form (document model §3); the compiler checks the value itself. */
const WRITTEN: Readonly<Record<string, RegExp>> = {
  decimal: /^-?\d+(\.\d+)?$/,
  date: /^\d{4}-\d{2}-\d{2}$/,
  dateTime: /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}[\d:.]*(Z|[+-]\d{2}:\d{2})$/,
  color: /^#([0-9A-Fa-f]{6}|[0-9A-Fa-f]{8})$/,
};

function parsed(text: string): unknown {
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return undefined;
  }
}

/** Whether the JSON value `v` has the shape of a literal of `type`, which is no string type. */
function fits(type: string, v: unknown): boolean {
  switch (type) {
    case "bool":
      return typeof v === "boolean";
    case "int":
      return Number.isSafeInteger(v);
    case "duration":
      return Number.isSafeInteger(v) && Number(v) >= 0;
    case "double":
      return typeof v === "number";
    case "money":
      return isObj(v) && typeof v["amount"] === "string" && typeof v["currency"] === "string";
    default:
      return type.startsWith("list<") ? Array.isArray(v) : isObj(v);
  }
}

/** What `text` writes into an entry of `state`: a literal of its type, else the expression `{ $expr: text }`. */
export function stateValue(state: StateType | undefined, text: string): unknown {
  const value = parsed(text);
  if (state === undefined) {
    return value === undefined ? text : value;
  }
  const type = state.type.replace(/\?$/, "");
  if (type === "string" || type === "route") {
    return text;
  }
  if (state.type.endsWith("?") && value === null) {
    return null;
  }
  const written = state.members?.includes(text) ?? WRITTEN[type]?.test(text);
  if (written !== undefined) {
    return written ? text : { $expr: text };
  }
  return fits(type, value) ? value : { $expr: text };
}
