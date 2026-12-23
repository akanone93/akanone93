// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { parseType } from "../state-designer/state-model.ts";
import { isObject } from "./use-document.ts";

/** One comparison of a filter (`filterCheck` in the compiler): a field, an operator, and a value or a parameter's name. */
export interface Comparison {
  readonly field: string;
  readonly op: string;
  readonly value?: unknown;
  readonly param?: string;
}

/** How the database compares a field's type: `other` for the types it cannot order (lists, maps, objects, money). */
export type FieldKind = "text" | "number" | "bool" | "other";

const KIND: Readonly<Record<string, FieldKind>> = {
  string: "text",
  date: "text",
  dateTime: "text",
  color: "text",
  asset: "text",
  route: "text",
  decimal: "text",
  int: "number",
  duration: "number",
  double: "number",
  bool: "bool",
};

export function kindOfField(type: string): FieldKind {
  const parts = parseType(type);
  return parts?.container === "single" ? (KIND[parts.base] ?? "other") : "other";
}

const EQUAL = ["eq", "ne"];
const NULLS = ["isNull", "notNull"];

/** The comparisons a field of a type has, as the compiler allows them (`checkComparison`). */
export function operatorsOf(type: string): readonly string[] {
  switch (kindOfField(type)) {
    case "text":
      return [...EQUAL, "contains", "startsWith", "in", "lt", "le", "gt", "ge", ...NULLS];
    case "number":
      return [...EQUAL, "lt", "le", "gt", "ge", "in", ...NULLS];
    case "bool":
      return [...EQUAL, ...NULLS];
    case "other":
      return NULLS;
  }
}

const EMPTY: Readonly<Record<FieldKind, unknown>> = { text: "", number: 0, bool: false, other: null };

/** A new comparison on a field; `op` is the first the field has when it does not have the one asked for. */
export function comparisonOn(field: string, type: string, op = "eq"): Comparison {
  const operators = operatorsOf(type);
  const chosen = operators.includes(op) ? op : (operators[0] ?? "eq");
  if (NULLS.includes(chosen)) {
    return { field, op: chosen };
  }
  return { field, op: chosen, value: chosen === "in" ? [] : EMPTY[kindOfField(type)] };
}

/** The comparison with another operator, keeping its value where the new operator takes one like it. */
export function withOperator(c: Comparison, op: string, type: string): Comparison {
  if (NULLS.includes(op)) {
    return { field: c.field, op };
  }
  if (c.param !== undefined) {
    return { ...c, op };
  }
  const fits = c.value !== undefined && (op === "in") === Array.isArray(c.value);
  return fits ? { ...c, op } : comparisonOn(c.field, type, op);
}

export const withParam = (c: Comparison, param: string): Comparison => ({ field: c.field, op: c.op, param });

export const GROUPS = ["and", "or", "not"] as const;
export type Group = (typeof GROUPS)[number];

/** A group's kind and what is in it, read in the compiler's order. */
export function groupOf(node: unknown): { readonly key: Group; readonly items: readonly unknown[] } {
  const o = isObject(node) ? node : {};
  const key = GROUPS.find((g) => g in o) ?? "and";
  const inside = o[key];
  if (key === "not") {
    return { key, items: [inside] };
  }
  return { key, items: Array.isArray(inside) ? inside : [] };
}

/** The items as a group; "not" holds one filter, so several go in as all of them. */
export function inGroup(key: Group, items: readonly unknown[]): unknown {
  return key === "not" ? { not: items.length === 1 ? items[0] : { and: items } } : { [key]: items };
}

/** The group as a group of another kind, with the same conditions in it. */
export function regroup(node: unknown, to: string): unknown {
  const { key, items } = groupOf(node);
  const next = GROUPS.find((g) => g === to) ?? key;
  if (key !== "not" || next === "not") {
    return inGroup(next, items);
  }
  // What "not" holds is one filter: a group's own conditions come out, so all, any and not change back and forth.
  const inner = items[0];
  return inGroup(next, isObject(inner) && Array.isArray(inner["and"]) ? inner["and"] : items);
}

/** The filter with one more condition: a first condition stands alone, a second makes the two a group. */
export function addCondition(filter: unknown, condition: Comparison): unknown {
  return filter === undefined ? condition : { and: [filter, condition] };
}

export const replaceAt = (items: readonly unknown[], at: number, next: unknown): unknown[] =>
  items.map((item, i) => (i === at ? next : item));
export const removeAt = (items: readonly unknown[], at: number): unknown[] => items.filter((_, i) => i !== at);
