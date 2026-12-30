// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { DocumentDraft } from "../editor/index.ts";

type Obj = Record<string, unknown>;

const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** The scalar base types of a type expression (SCH-010). */
export const baseTypes = [
  "string",
  "int",
  "double",
  "bool",
  "decimal",
  "money",
  "date",
  "dateTime",
  "duration",
  "color",
  "asset",
  "route",
] as const;

/** Where a state entry lives (STA-003); the enum of `common.schema.json#/$defs/persistence`. */
export const persistences = ["memory", "session", "persisted", "secure"] as const;
export type Persistence = (typeof persistences)[number];

export interface StateEntry {
  readonly id: string;
  readonly name: string;
  readonly type: string;
  readonly persistence: Persistence | undefined;
  readonly sensitive: boolean;
  /** The default as JSON text; empty when there is none. */
  readonly defaultText: string;
  readonly computed: boolean;
}

/** The state entries of a plugin document, in document order; malformed ones are skipped. */
export function readState(plugin: unknown): StateEntry[] {
  const list = isObj(plugin) && Array.isArray(plugin["state"]) ? plugin["state"] : [];
  return list.flatMap((e) => {
    if (!isObj(e) || typeof e["id"] !== "string" || typeof e["name"] !== "string" || typeof e["type"] !== "string") {
      return [];
    }
    const persistence = persistences.find((p) => p === e["persistence"]);
    return [
      {
        id: e["id"],
        name: e["name"],
        type: e["type"],
        persistence,
        sensitive: e["sensitive"] === true,
        defaultText: "default" in e ? JSON.stringify(e["default"]) : "",
        computed: "computed" in e,
      },
    ];
  });
}

/** The names of the object types and enums a plugin or the app declares (`types`), for the type picker. */
export function declaredTypes(...docs: readonly unknown[]): string[] {
  const names = new Set<string>();
  for (const d of docs) {
    for (const t of isObj(d) && Array.isArray(d["types"]) ? d["types"] : []) {
      if (isObj(t) && typeof t["name"] === "string") {
        names.add(t["name"]);
      }
    }
  }
  return [...names].sort();
}

export type Container = "single" | "list" | "map";

export interface TypeParts {
  readonly container: Container;
  readonly base: string;
  readonly nullable: boolean;
}

/** Splits a type expression into what the pickers show; undefined for one the pickers cannot express. */
export function parseType(expr: string): TypeParts | undefined {
  const nullable = expr.endsWith("?");
  const bare = nullable ? expr.slice(0, -1) : expr;
  const list = /^list<([A-Za-z][A-Za-z0-9]*)>$/.exec(bare);
  if (list?.[1] !== undefined) {
    return { container: "list", base: list[1], nullable };
  }
  const map = /^map<string, ?([A-Za-z][A-Za-z0-9]*)>$/.exec(bare);
  if (map?.[1] !== undefined) {
    return { container: "map", base: map[1], nullable };
  }
  return /^[A-Za-z][A-Za-z0-9]*$/.test(bare) ? { container: "single", base: bare, nullable } : undefined;
}

/** The type expression of picker choices. */
export function composeType(p: TypeParts): string {
  const core = p.container === "list" ? `list<${p.base}>` : p.container === "map" ? `map<string,${p.base}>` : p.base;
  return p.nullable ? `${core}?` : core;
}

const namePattern = /^[a-z][A-Za-z0-9]*$/;

export type NameProblem = "empty" | "invalid" | "taken";

/** Why `name` cannot name a state entry (lowerCamelCase, unique in the plugin), if it cannot. */
export function nameProblem(name: string, others: readonly string[]): NameProblem | undefined {
  if (name === "") {
    return "empty";
  }
  if (!namePattern.test(name)) {
    return "invalid";
  }
  return others.includes(name) ? "taken" : undefined;
}

/** A name for a new entry that no other entry has. */
export function freshName(taken: readonly string[]): string {
  let n = 1;
  while (taken.includes(`value${n}`)) {
    n++;
  }
  return `value${n}`;
}

/** The base types whose values are JSON strings, which people type without the quotes. */
const TEXT_TYPES: ReadonlySet<string> = new Set(["string", "decimal", "date", "dateTime", "color"]);

/**
 * The value of default text for an entry of `type`: JSON, or for a type written as text the text itself when it is
 * not a JSON string or null (STA-002). `undefined` when the text is not JSON, `null` for no default.
 */
export function parseDefault(text: string, type: string): { value: unknown } | null | undefined {
  if (text.trim() === "") {
    return null;
  }
  const isText = TEXT_TYPES.has(type.replace(/\?$/, ""));
  try {
    const value: unknown = JSON.parse(text);
    return { value: isText && typeof value !== "string" && value !== null ? text : value };
  } catch {
    return isText ? { value: text } : undefined;
  }
}

const entryAt = (d: DocumentDraft, id: string): Obj | undefined => {
  const list = Array.isArray(d["state"]) ? (d["state"] as unknown[]) : [];
  return list.find((e): e is Obj => isObj(e) && e["id"] === id);
};

/** The plainest value of each type that has one. An asset and a route have none: each is one the app holds. */
const EMPTY: Readonly<Record<string, () => unknown>> = {
  string: () => "",
  bool: () => false,
  int: () => 0,
  double: () => 0,
  decimal: () => "0",
  duration: () => 0,
  money: () => ({ amount: "0", currency: "EUR" }),
  date: () => "2000-01-01",
  dateTime: () => "2000-01-01T00:00:00Z",
  color: () => "#000000",
};

/** The default a new or retyped entry holds; `undefined` when the type has no obvious empty value. */
export function emptyDefault(type: string): unknown {
  if (type.endsWith("?")) {
    return null;
  }
  if (type.startsWith("list<")) {
    return [];
  }
  if (type.startsWith("map<")) {
    return {};
  }
  return EMPTY[type]?.();
}

/** The recipe that appends an entry to a plugin's `state`; the schema wants a default (STA-002). */
export function addEntryRecipe(entry: { id: string; name: string; type: string }): (d: DocumentDraft) => void {
  return (d) => {
    const list = Array.isArray(d["state"]) ? (d["state"] as unknown[]) : [];
    d["state"] = [...list, { ...entry, default: emptyDefault(entry.type), persistence: "memory" }];
  };
}

/** The recipe that sets one field of an entry, or removes it for `undefined`; `empty` knows the default of a type. */
export function setFieldRecipe(
  id: string,
  field: string,
  value: unknown,
  empty: (type: string) => unknown = emptyDefault,
): (d: DocumentDraft) => void {
  return (d) => {
    const e = entryAt(d, id);
    if (e === undefined) {
      return;
    }
    // A default nobody has changed follows the type.
    if (field === "type" && JSON.stringify(e["default"]) === JSON.stringify(empty(String(e["type"])))) {
      const next = empty(String(value));
      if (next !== undefined) {
        e["default"] = next;
      }
    }
    if (value === undefined) {
      delete e[field];
    } else {
      e[field] = value;
    }
  };
}

/** The recipe that removes an entry. */
export function removeEntryRecipe(id: string): (d: DocumentDraft) => void {
  return (d) => {
    const list = Array.isArray(d["state"]) ? (d["state"] as unknown[]) : [];
    d["state"] = list.filter((e) => !(isObj(e) && e["id"] === id));
  };
}
