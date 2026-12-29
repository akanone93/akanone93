// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { configOf, kindOf } from "./source-model.ts";
import type { TypeDecl } from "./source-types.ts";
import { isObject, type Json } from "./use-document.ts";

export const METHODS = ["GET", "POST", "PUT", "PATCH", "DELETE"] as const;
const UPLOADS: ReadonlySet<unknown> = new Set(["POST", "PUT", "PATCH"]);

const without = (o: Json, ...keys: readonly string[]): Json =>
  Object.fromEntries(Object.entries(o).filter(([key]) => !keys.includes(key)));

/** Whether an operation changes data on the server, as the compiler decides (`isMutation`): only those can wait offline. */
export function mutates(op: Json, graphql: boolean): boolean {
  return graphql
    ? String(op["query"] ?? "")
        .trim()
        .startsWith("mutation")
    : op["method"] !== "GET";
}

export const newOperation = (graphql: boolean): Json => (graphql ? { query: "" } : { method: "POST", path: "/" });

/** The fields of an operation's input that can name a file: the compiler takes a string field. */
export function fileFields(op: Json, types: readonly TypeDecl[]): readonly string[] {
  const input = types.find((t) => t.name === op["input"]);
  return (input?.fields ?? []).filter((f) => f.type === "string").map((f) => f.name);
}

/** The operation with another method; one that only reads has nothing to queue while offline. */
export function withMethod(op: Json, method: string): Json {
  return method === "GET" ? { ...without(op, "offlineCapable"), method } : { ...op, method };
}

/** The operation as an upload, a download or neither, with the method each of them needs (DAT-031). */
export function withTransfer(op: Json, kind: string, types: readonly TypeDecl[]): Json {
  const base = without(op, "transfer", "offlineCapable");
  const before = isObject(op["transfer"]) ? op["transfer"] : {};
  const fileParam = before["fileParam"] ?? fileFields(op, types)[0] ?? "";
  if (kind === "upload") {
    const method = UPLOADS.has(op["method"]) ? op["method"] : "POST";
    return { ...base, method, transfer: { kind, body: "multipart", fileParam } };
  }
  return kind === "download" ? { ...base, method: "GET", transfer: { kind, fileParam } } : without(op, "transfer");
}

/** The upload with another body: a form has a field, a raw body a content type. */
export const withBody = (transfer: Json, body: string): Json => ({
  ...without(transfer, body === "raw" ? "field" : "contentType"),
  body,
});

/** The events a source can have (ACT-002), by what it does: load, receive messages, transfer files, replay changes. */
export function eventsOf(source: Json): readonly string[] {
  const kind = kindOf(source);
  const config = configOf(source);
  if (kind === "function") {
    return [];
  }
  const stream = kind === "websocket" || kind === "sse";
  const graphql = kind === "graphql";
  const operations = isObject(config["operations"]) ? Object.values(config["operations"]).filter(isObject) : [];
  const queued = operations.some(
    (op) =>
      mutates(op, graphql) &&
      op["transfer"] === undefined &&
      (op["offlineCapable"] ?? config["offlineCapable"]) === true,
  );
  return [
    ...(stream ? [] : ["onLoaded"]),
    ...(stream || config["subscription"] !== undefined ? ["onMessage"] : []),
    "onFailed",
    ...(operations.some((op) => op["transfer"] !== undefined) ? ["onProgress"] : []),
    ...(queued ? ["onSynced", "onSyncFailed", "onConflict"] : []),
  ];
}
