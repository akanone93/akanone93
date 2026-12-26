// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { withCache, withPagination } from "./source-loading-model.ts";
import { eventsOf, fileFields, mutates, withBody, withMethod, withTransfer } from "./source-operations-model.ts";
import { typeDecls } from "./source-types.ts";
import { handlersOf, withHandlers } from "./use-source-editor.ts";

const types = typeDecls({
  types: [
    {
      name: "File",
      fields: [
        { name: "size", type: "int" },
        { name: "path", type: "string" },
      ],
    },
  ],
});

describe("an operation of a data source [DAT-001]", () => {
  test("an upload and a download take the method they need and the first text field as the file [DAT-031]", () => {
    const op = { method: "DELETE", path: "/f", input: "File", offlineCapable: true };
    expect(fileFields(op, types)).toEqual(["path"]);
    expect(withTransfer(op, "upload", types)).toEqual({
      method: "POST",
      path: "/f",
      input: "File",
      transfer: { kind: "upload", body: "multipart", fileParam: "path" },
    });
    const put = withTransfer({ ...op, method: "PUT" }, "upload", types);
    expect(put["method"]).toBe("PUT");
    expect(withTransfer(put, "download", types)).toMatchObject({
      method: "GET",
      transfer: { kind: "download", fileParam: "path" },
    });
    expect(withTransfer(put, "-", types)["transfer"]).toBeUndefined();
    expect(withTransfer({ method: "POST" }, "upload", types)["transfer"]).toMatchObject({ fileParam: "" });
    expect(withBody({ kind: "upload", field: "f" }, "raw")).toEqual({ kind: "upload", body: "raw" });
    expect(withBody({ kind: "upload", contentType: "a/b" }, "multipart")).toEqual({
      kind: "upload",
      body: "multipart",
    });
  });

  test("only an operation that changes data can wait offline [DAT-020]", () => {
    expect(withMethod({ method: "POST", offlineCapable: true }, "GET")).toEqual({ method: "GET" });
    expect(withMethod({ method: "POST", offlineCapable: true }, "PUT")).toEqual({
      method: "PUT",
      offlineCapable: true,
    });
    expect(mutates({ query: " mutation A { a }" }, true)).toBe(true);
    expect(mutates({ query: "{ a }" }, true)).toBe(false);
  });

  test("a source offers the events it can have [ACT-002]", () => {
    const rest = (config: Record<string, unknown>) => eventsOf({ kind: "rest", config });
    expect(rest({})).toEqual(["onLoaded", "onFailed"]);
    expect(rest({ offlineCapable: true, operations: { a: { method: "POST" } } })).toContain("onSynced");
    expect(rest({ offlineCapable: true, operations: { a: { method: "POST", offlineCapable: false } } })).toHaveLength(
      2,
    );
    expect(rest({ operations: { a: { method: "GET", transfer: { kind: "download" } } } })).toContain("onProgress");
    expect(eventsOf({ kind: "graphql", config: { subscription: "subscription { a }" } })).toEqual([
      "onLoaded",
      "onMessage",
      "onFailed",
    ]);
    expect(eventsOf({ kind: "sse" })).toEqual(["onMessage", "onFailed"]);
    expect(eventsOf({ kind: "function" })).toEqual([]);
  });
});

describe("how a source loads [DAT-010] [DAT-011]", () => {
  test("a cache has a time unless it is never read, and another policy keeps it", () => {
    expect(withCache(undefined, "cacheFirst")).toEqual({ policy: "cacheFirst", ttlSeconds: 300 });
    expect(withCache({ policy: "cacheFirst", ttlSeconds: 9, key: "k" }, "networkFirst")).toEqual({
      policy: "networkFirst",
      ttlSeconds: 9,
      key: "k",
    });
    expect(withCache({ policy: "cacheFirst", ttlSeconds: 9 }, "networkOnly")).toEqual({ policy: "networkOnly" });
  });

  test("another style of pages keeps the size and drops the parameters of the old one", () => {
    const cursor = withPagination(undefined, "cursor");
    expect(cursor).toEqual({ style: "cursor", pageSize: 20, cursorParam: "cursor", nextCursor: "nextCursor" });
    expect(withPagination({ ...cursor, pageSize: 5, hasMore: "more" }, "page")).toEqual({
      style: "page",
      pageSize: 5,
      hasMore: "more",
      pageParam: "page",
    });
    expect(withPagination(cursor, "offset")).toEqual({ style: "offset", pageSize: 20, offsetParam: "offset" });
  });
});

describe("the handlers of a plugin's sources [ACT-002]", () => {
  test("a draft without changes is the document as it was", () => {
    const run = { $graph: "g" };
    const plugin = {
      dataSources: [{ id: "1", name: "a" }],
      triggers: { onAppResume: run, dataSources: { a: { onLoaded: run }, app: { onFailed: run } } },
    };
    expect(withHandlers(plugin, plugin, handlersOf(plugin))).toEqual(plugin);
    const bare = { dataSources: [{ id: "1", name: "a" }] };
    expect(withHandlers(bare, bare, handlersOf(bare))).toEqual(bare);
    expect(withHandlers(plugin, plugin, {})["triggers"]).toEqual({
      onAppResume: run,
      dataSources: { app: { onFailed: run } },
    });
  });
});
