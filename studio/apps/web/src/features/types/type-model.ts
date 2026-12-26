// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The types a plugin or the app declares (`types`, SCH-010): objects with typed fields and enums. A type is edited as
 * a draft and written whole, so a document never holds one that is half made.
 */

import { enums, valueTypes } from "@plux/schema";
import type { DocumentDraft } from "../editor/index.ts";

type Json = Record<string, unknown>;

const isObject = (v: unknown): v is Json => typeof v === "object" && v !== null && !Array.isArray(v);
const text = (v: unknown): string => (typeof v === "string" ? v : "");

/** `common.schema.json` › `typeName`, `name` and `enumMember`, which share one length. */
const TYPE_NAME = /^[A-Z][A-Za-z0-9]*$/;
const FIELD_NAME = /^[a-z][a-zA-Z0-9]*$/;
const MEMBER_NAME = /^[a-zA-Z][a-zA-Z0-9]*$/;
const NAME_LENGTH = 64;

/** Names the compiler keeps for itself: its own types and those of the widget registry. */
const RESERVED_PREFIX = "Plux";
const RESERVED: ReadonlySet<string> = new Set([...valueTypes, ...enums].map((t) => t.name));

export type TypeKind = "object" | "enum";

/** A field or value as the form edits it; `key` is its identity while names change. */
export interface FieldDraft {
  readonly key: string;
  readonly name: string;
  readonly type: string;
  readonly sensitive: boolean;
  readonly description: string;
  /** The field as the document has it, with what the form does not know. */
  readonly source: Json;
}

export interface MemberDraft {
  readonly key: string;
  readonly name: string;
}

export interface TypeDraft {
  readonly name: string;
  readonly kind: TypeKind;
  readonly description: string;
  readonly fields: readonly FieldDraft[];
  readonly members: readonly MemberDraft[];
  readonly source: Json;
}

/** A declared type as the list shows it. */
export interface TypeInfo {
  readonly name: string;
  readonly kind: TypeKind;
  /** How many fields or values it has. */
  readonly size: number;
  readonly json: Json;
}

const listOf = (doc: unknown): readonly unknown[] =>
  isObject(doc) && Array.isArray(doc["types"]) ? (doc["types"] as readonly unknown[]) : [];

/** The types a document declares, by name; one without a name is the JSON editor's to repair. */
export function typesOf(doc: unknown): TypeInfo[] {
  return listOf(doc)
    .flatMap((t) => {
      const name = isObject(t) ? text(t["name"]) : "";
      if (!isObject(t) || name === "") {
        return [];
      }
      const kind: TypeKind = Array.isArray(t["enum"]) ? "enum" : "object";
      const parts = kind === "enum" ? t["enum"] : t["fields"];
      return [{ name, kind, size: Array.isArray(parts) ? parts.length : 0, json: t }];
    })
    .sort((a, b) => a.name.localeCompare(b.name, "en"));
}

/**
 * The names a type of `owner` ("" for the app) cannot take: a plugin's types and the app's share one space, so the
 * app's avoid those of every plugin (`declareTypes` of the compiler).
 */
export function takenTypeNames(
  docs: readonly { readonly kind: string; readonly pluginId: string; readonly json: unknown }[],
  owner: string,
): string[] {
  return docs
    .filter((d) => d.kind === "app" || (d.kind === "plugin" && (owner === "" || d.pluginId === owner)))
    .flatMap((d) => typesOf(d.json).map((t) => t.name));
}

export type NameProblem = "form" | "taken" | "reserved";

const problemOf = (name: string, pattern: RegExp, taken: readonly string[]): "form" | "taken" | undefined =>
  !pattern.test(name) || name.length > NAME_LENGTH ? "form" : taken.includes(name) ? "taken" : undefined;

/** Why a type cannot have the name; undefined for one it can. */
export const typeNameProblem = (name: string, taken: readonly string[]): NameProblem | undefined =>
  name.startsWith(RESERVED_PREFIX) || RESERVED.has(name) ? "reserved" : problemOf(name, TYPE_NAME, taken);

/** Why a field or a value cannot have its name beside the others of its type; undefined for one it can. */
export function partProblem(
  parts: readonly { readonly key: string; readonly name: string }[],
  part: { readonly key: string; readonly name: string },
  kind: TypeKind,
): "form" | "taken" | undefined {
  const others = parts.filter((o) => o.key !== part.key).map((o) => o.name);
  return problemOf(part.name, kind === "enum" ? MEMBER_NAME : FIELD_NAME, others);
}

export const newField = (key: string): FieldDraft => ({
  key,
  name: "",
  type: "string",
  sensitive: false,
  description: "",
  source: {},
});

/** The draft of a declared type, or of a new one: an object with a first field to fill in. */
export function draftOf(json: Json | undefined, newKey: () => string): TypeDraft {
  if (json === undefined) {
    const first = { fields: [newField(newKey())], members: [{ key: newKey(), name: "" }] };
    return { name: "", kind: "object", description: "", source: {}, ...first };
  }
  const fields = Array.isArray(json["fields"]) ? (json["fields"] as readonly unknown[]).filter(isObject) : [];
  const members = Array.isArray(json["enum"]) ? (json["enum"] as readonly unknown[]) : [];
  return {
    name: text(json["name"]),
    kind: Array.isArray(json["enum"]) ? "enum" : "object",
    description: text(json["description"]),
    fields: fields.map((f) => ({
      key: newKey(),
      name: text(f["name"]),
      type: text(f["type"]),
      sensitive: f["sensitive"] === true,
      description: text(f["description"]),
      source: f,
    })),
    members: members.map((v) => ({ key: newKey(), name: text(v) })),
    source: json,
  };
}

/** `source` with `values` over it; an undefined one is removed. */
function over(source: Json, values: Json): Json {
  return Object.fromEntries(Object.entries({ ...source, ...values }).filter(([, v]) => v !== undefined));
}

/** The declaration a draft stands for. */
export function declarationOf(draft: TypeDraft): Json {
  const own = { name: draft.name, description: draft.description.trim() === "" ? undefined : draft.description };
  if (draft.kind === "enum") {
    return over(draft.source, { ...own, enum: draft.members.map((v) => v.name) });
  }
  return over(draft.source, {
    ...own,
    fields: draft.fields.map((f) =>
      over(f.source, {
        name: f.name,
        type: f.type,
        sensitive: f.sensitive ? true : undefined,
        description: f.description.trim() === "" ? undefined : f.description,
      }),
    ),
  });
}

/** Whether every part of a draft can be written; its name is checked where it is typed. */
export function isComplete(draft: TypeDraft): boolean {
  const parts = draft.kind === "enum" ? draft.members : draft.fields;
  return (
    (draft.kind === "object" || parts.length > 0) &&
    parts.every((part) => partProblem(parts, part, draft.kind) === undefined) &&
    (draft.kind === "enum" || draft.fields.every((f) => f.type !== ""))
  );
}

const indexOf = (types: readonly unknown[], name: unknown): number =>
  types.findIndex((t) => isObject(t) && t["name"] === name);

/** The recipe that writes a declaration: over the type of its name, or as the last one. */
export function putType(declaration: Json): (doc: DocumentDraft) => void {
  return (doc) => {
    const types = doc["types"];
    if (!Array.isArray(types)) {
      doc["types"] = [declaration];
      return;
    }
    const at = indexOf(types, declaration["name"]);
    types[at < 0 ? types.length : at] = declaration;
  };
}

/** The recipe that removes a type, and the list with the last one. */
export function removeType(name: string): (doc: DocumentDraft) => void {
  return (doc) => {
    const types = doc["types"];
    const at = Array.isArray(types) ? indexOf(types, name) : -1;
    if (!Array.isArray(types) || at < 0) {
      return;
    }
    if (types.length === 1) {
      delete doc["types"];
    } else {
      types.splice(at, 1);
    }
  };
}
