// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The first value of a type, as the inspector writes it for something a person has not chosen yet: a new list entry,
 * or a field a value type cannot do without.
 */

import { enums, valueTypes } from "@plux/schema";

/** An empty value of `type`: zero, no text, no entries, the first name of an enum. */
export function emptyValue(type: string): unknown {
  const bare = type.replace(/\?$/, "");
  if (bare === "int" || bare === "double" || bare === "duration") {
    return 0;
  }
  if (bare === "bool") {
    return false;
  }
  if (bare.startsWith("list<")) {
    return [];
  }
  const names = enums.find((e) => e.name === bare)?.values;
  if (names !== undefined) {
    return names[0]?.name ?? "";
  }
  return valueTypes.some((v) => v.name === bare) ? {} : "";
}

/** The fields of a value type; `money` is a primitive written as an object (SCH-010). */
export function fieldsOf(type: string): readonly {
  readonly name: string;
  readonly type: string;
  readonly required?: boolean;
  readonly translatable?: boolean;
}[] {
  const bare = type.replace(/\?$/, "");
  return bare === "money" ? MONEY : (valueTypes.find((v) => v.name === bare)?.fields ?? []);
}

const MONEY = [
  { name: "amount", type: "string", required: true },
  { name: "currency", type: "string", required: true },
];

/** What a required field starts as where an empty value is refused: an amount of nothing in euros, a plain icon. */
const firstOf: Readonly<Record<string, unknown>> = { amount: "0", currency: "EUR" };
const ICON = { name: "circle", set: "material" };

function firstField(name: string, type: string): unknown {
  if (type.startsWith("IconData")) {
    return { ...ICON };
  }
  if (type === "string") {
    return firstOf[name] ?? "";
  }
  if (type.startsWith("money")) {
    return complete(type, { amount: firstOf["amount"] });
  }
  const empty = emptyValue(type);
  if (typeof empty !== "object" || Array.isArray(empty)) {
    return empty;
  }
  return complete(type, {});
}

/**
 * `value` with every field its type requires, so that the first field a person sets does not leave a value the compiler
 * refuses. Money without an amount is no value.
 */
export function complete(type: string, value: Readonly<Record<string, unknown>>): Record<string, unknown> | undefined {
  if (type.startsWith("money") && value["amount"] === undefined) {
    return undefined;
  }
  const out: Record<string, unknown> = { ...value };
  for (const f of fieldsOf(type)) {
    if (f.required === true && out[f.name] === undefined) {
      out[f.name] = firstField(f.name, f.type);
    }
  }
  return out;
}

/** A new entry of a list of `type`. */
export function newEntry(type: string): unknown {
  return type === "string" ? "" : firstField("", type);
}
