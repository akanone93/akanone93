// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { baseTypes, parseType, type TypeParts } from "../state-designer/state-model.ts";
import { isObject, type Json } from "./use-document.ts";

/** A type a plugin or the app declares (SCH-010): an object with its fields, or an enum with its members. */
export interface TypeDecl {
  readonly name: string;
  readonly fields?: readonly { readonly name: string; readonly type: string }[];
  readonly members?: readonly string[];
}

function declOf(t: Json, name: string): TypeDecl {
  if (Array.isArray(t["enum"])) {
    return { name, members: t["enum"].filter((v): v is string => typeof v === "string") };
  }
  const fields = Array.isArray(t["fields"]) ? (t["fields"] as unknown[]).filter(isObject) : [];
  return { name, fields: fields.map((f) => ({ name: String(f["name"] ?? ""), type: String(f["type"] ?? "") })) };
}

/** The declared types of the documents, the first declaration of a name first, sorted by name. */
export function typeDecls(...docs: readonly (Json | undefined)[]): TypeDecl[] {
  const byName = new Map<string, TypeDecl>();
  const declared = docs.flatMap((doc) => (Array.isArray(doc?.["types"]) ? (doc["types"] as unknown[]) : []));
  for (const t of declared.filter(isObject)) {
    const name = t["name"];
    if (typeof name === "string" && !byName.has(name)) {
      byName.set(name, declOf(t, name));
    }
  }
  return [...byName.values()].sort((a, b) => a.name.localeCompare(b.name));
}

/** The names a type list offers: the declared types first, then the ones every app has. */
export const typeNames = (types: readonly TypeDecl[]): readonly string[] => [...types.map((t) => t.name), ...baseTypes];

const NUMBERS: ReadonlySet<string> = new Set(["int", "double", "duration"]);
const TEXTS: ReadonlySet<string> = new Set(["string", "date", "dateTime", "decimal", "color", "route", "asset"]);

/** How a value of a type is edited. */
export type Shape =
  | { readonly kind: "text" | "number" | "bool" | "json" }
  | { readonly kind: "enum"; readonly members: readonly string[] }
  | { readonly kind: "object"; readonly fields: NonNullable<TypeDecl["fields"]> }
  | { readonly kind: "list"; readonly item: string };

/** Types nest at most this deep in a form; what is deeper is edited as JSON. */
const MAX_DEPTH = 4;

function baseShape(parts: TypeParts, types: readonly TypeDecl[], depth: number): Shape {
  if (parts.base === "bool") {
    return { kind: "bool" };
  }
  if (NUMBERS.has(parts.base)) {
    return { kind: "number" };
  }
  if (TEXTS.has(parts.base)) {
    return { kind: "text" };
  }
  const decl = types.find((t) => t.name === parts.base);
  if (decl?.members !== undefined) {
    return { kind: "enum", members: decl.members };
  }
  return decl?.fields !== undefined && depth < MAX_DEPTH ? { kind: "object", fields: decl.fields } : { kind: "json" };
}

/** How the values of a type expression are edited; JSON for the ones a form cannot show (a map, money, an unknown type). */
export function shapeOf(type: string, types: readonly TypeDecl[], depth = 0): Shape {
  const parts = parseType(type);
  if (parts === undefined || parts.container === "map") {
    return { kind: "json" };
  }
  return parts.container === "list" ? { kind: "list", item: parts.base } : baseShape(parts, types, depth);
}

/** The emptiest value of a type, which a new item or a source's untouched mock holds. */
export function emptyOf(type: string, types: readonly TypeDecl[], depth = 0): unknown {
  const parts = parseType(type);
  if (parts === undefined || parts.nullable) {
    return null;
  }
  if (parts.container === "map") {
    return {};
  }
  const shape = shapeOf(type, types, depth);
  switch (shape.kind) {
    case "list":
      return [];
    case "text":
      // A decimal is a number written as text, which an empty one is not.
      return parts.base === "decimal" ? "0" : "";
    case "number":
      return 0;
    case "bool":
      return false;
    case "enum":
      return shape.members[0] ?? "";
    case "object":
      return Object.fromEntries(shape.fields.map((f) => [f.name, emptyOf(f.type, types, depth + 1)]));
    case "json":
      return null;
  }
}
