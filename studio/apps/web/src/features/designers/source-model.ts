// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Problem } from "@plux/validator";
import { isObject, type Json } from "./use-document.ts";

/** The kinds of data source the schema names (`dataSourceKind`). */
export const KINDS = ["rest", "graphql", "websocket", "sse", "function", "database", "static"] as const;
export type SourceKind = (typeof KINDS)[number];

const REQUEST = ["baseUrl", "path", "params", "headers", "auth", "select", "responseType", "transform", "mocks"];
const LOADED = [...REQUEST, "cache", "pagination", "operations", "offlineCapable"];

/**
 * The configuration each kind reads, as the compiler does (`backend/internal/compiler`: `dataConfig`,
 * `databaseConfig`, `staticConfig`); it refuses the others on that kind.
 */
export const CONFIG_KEYS: Readonly<Record<SourceKind, readonly string[]>> = {
  rest: [...LOADED, "method"],
  graphql: [...LOADED, "query", "subscription"],
  websocket: [...REQUEST, "subscribeMessage"],
  sse: REQUEST,
  function: [],
  database: ["collection", "filter", "params", "orderBy", "descending", "limit", "offset"],
  static: ["value"],
};

const KNOWN: ReadonlySet<string> = new Set(Object.values(CONFIG_KEYS).flat());

/** The kinds that reach a network origin, which alone have a route and a transaction (SEC-030). */
const NETWORK: ReadonlySet<string> = new Set<SourceKind>(["rest", "graphql", "websocket", "sse"]);

export const kindOf = (source: Json): SourceKind => KINDS.find((k) => k === source["kind"]) ?? "rest";
export const isNetwork = (kind: SourceKind): boolean => NETWORK.has(kind);
export const configOf = (source: Json): Json => (isObject(source["config"]) ? source["config"] : {});

/** The operation keys only a REST source has, and only a GraphQL one. */
const REST_OPERATION = ["method", "path", "transfer"];
const GRAPHQL_OPERATION = ["query"];

function operationsFor(kind: SourceKind, operations: unknown): unknown {
  if (!isObject(operations)) {
    return operations;
  }
  const refused = new Set(kind === "graphql" ? REST_OPERATION : GRAPHQL_OPERATION);
  return Object.fromEntries(
    Object.entries(operations).map(([name, op]) => [name, isObject(op) ? without(op, (key) => refused.has(key)) : op]),
  );
}

const without = (o: Json, drop: (key: string) => boolean): Json =>
  Object.fromEntries(Object.entries(o).filter(([key]) => !drop(key)));

/**
 * The source as a source of another kind: the configuration the new kind reads stays, what it refuses goes, and a key
 * no kind knows — an import or a person wrote it — is kept.
 */
export function changeKind(source: Json, kind: SourceKind): Json {
  const reads = new Set(CONFIG_KEYS[kind]);
  const config = without(configOf(source), (key) => KNOWN.has(key) && !reads.has(key));
  if ("operations" in config) {
    config["operations"] = operationsFor(kind, config["operations"]);
  }
  const next: Json = without(
    { ...source, kind },
    (key) => !isNetwork(kind) && (key === "route" || key === "transaction"),
  );
  if (Object.keys(config).length > 0) {
    next["config"] = config;
  } else {
    delete next["config"];
  }
  return next;
}

export type Path = readonly (string | number)[];

/** The value at a path inside a source; undefined when there is none. */
export function getAt(value: unknown, path: Path): unknown {
  return path.reduce<unknown>(
    (at, key) => (Array.isArray(at) ? at[Number(key)] : isObject(at) ? at[String(key)] : undefined),
    value,
  );
}

/**
 * The value with `next` at the path; `undefined` removes the key, and the objects that leaves empty go with it, so a
 * cleared field leaves nothing behind.
 */
export function setAt(value: unknown, path: Path, next: unknown): unknown {
  const [key, ...rest] = path;
  if (key === undefined) {
    return next;
  }
  if (Array.isArray(value)) {
    const inner = setAt(value[Number(key)], rest, next);
    return inner === undefined
      ? value.filter((_, i) => i !== Number(key))
      : value.map((v, i) => (i === Number(key) ? inner : v));
  }
  const base = isObject(value) ? value : {};
  const inner = setAt(base[String(key)], rest, next);
  if (inner !== undefined) {
    return { ...base, [key]: inner };
  }
  const left = without(base, (k) => k === String(key));
  return Object.keys(left).length === 0 ? undefined : left;
}

/** The object with one key renamed in place, so the order of the rows does not change. */
export const renameKey = (o: Json, from: string, to: string): Json =>
  Object.fromEntries(Object.entries(o).map(([key, v]) => [key === from ? to : key, v]));

/** `base`, `base2`, `base3`… : the first name no other entry has. */
export function freeName(base: string, taken: readonly string[]): string {
  let name = base;
  for (let n = 2; taken.includes(name); n += 1) {
    name = `${base}${n}`;
  }
  return name;
}

const segment = (s: string | number): string => String(s).replaceAll("~", "~0").replaceAll("/", "~1");
export const pointerOf = (path: Path): string => path.map((s) => `/${segment(s)}`).join("");

/** The problems at a pointer: exactly there, or also below it. */
export function problemsAt(problems: readonly Problem[], pointer: string, below = false): readonly Problem[] {
  return problems.filter((p) => p.path === pointer || (below && p.path.startsWith(`${pointer}/`)));
}

/** What a parameter's value is: a literal of one of these kinds, or an expression. */
export type ValueMode = "text" | "number" | "bool" | "expr" | "json";

export const exprOf = (v: unknown): string | undefined =>
  isObject(v) && typeof v["$expr"] === "string" && Object.keys(v).length === 1 ? v["$expr"] : undefined;

export function modeOf(v: unknown): ValueMode {
  if (exprOf(v) !== undefined) {
    return "expr";
  }
  switch (typeof v) {
    case "string":
      return "text";
    case "number":
      return "number";
    case "boolean":
      return "bool";
    default:
      return "json";
  }
}

/** The value as a value of another mode, keeping what can be kept of what was typed. */
export function inMode(v: unknown, mode: ValueMode): unknown {
  const text = exprOf(v) ?? (typeof v === "string" ? v : (JSON.stringify(v) ?? ""));
  switch (mode) {
    case "text":
      return text;
    case "number":
      return Number.isFinite(Number(text)) ? Number(text) : 0;
    case "bool":
      return text === "true";
    case "expr":
      return { $expr: typeof v === "string" ? JSON.stringify(v) : text };
    case "json":
      return v;
  }
}
