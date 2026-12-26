// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import {
  changeKind,
  freeName,
  getAt,
  inMode,
  kindOf,
  modeOf,
  pointerOf,
  problemsAt,
  renameKey,
  setAt,
} from "./source-model.ts";

describe("a data source's configuration [STU-063] [DAT-001]", () => {
  test("changing the kind keeps what the new kind reads, drops what it refuses and keeps unknown keys", () => {
    const rest = {
      id: "s",
      kind: "rest",
      route: "direct",
      config: {
        baseUrl: "api",
        path: "/x",
        method: "POST",
        cache: { policy: "networkOnly" },
        params: { a: 1 },
        operations: { save: { method: "POST", path: "/y", input: "T" } },
        imported: true,
      },
    };
    expect(changeKind(rest, "graphql")["config"]).toEqual({
      baseUrl: "api",
      path: "/x",
      cache: { policy: "networkOnly" },
      params: { a: 1 },
      operations: { save: { input: "T" } },
      imported: true,
    });
    expect(changeKind(rest, "sse")).toEqual({
      id: "s",
      kind: "sse",
      route: "direct",
      config: { baseUrl: "api", path: "/x", params: { a: 1 }, imported: true },
    });
    expect(changeKind(rest, "database")).toEqual({
      id: "s",
      kind: "database",
      config: { params: { a: 1 }, imported: true },
    });
    expect(changeKind({ kind: "rest", config: { path: "/x" } }, "static")).toEqual({ kind: "static" });
    expect(changeKind({ kind: "graphql", config: { operations: { q: { query: "{a}" }, bad: 1 } } }, "rest")).toEqual({
      kind: "rest",
      config: { operations: { q: {}, bad: 1 } },
    });
    expect(kindOf({ kind: "soap" })).toBe("rest");
  });

  test("a cleared value takes the objects it leaves empty with it", () => {
    const source = { config: { params: { a: 1 }, list: [1, 2] } };
    expect(setAt(source, ["config", "params", "b"], 2)).toEqual({ config: { params: { a: 1, b: 2 }, list: [1, 2] } });
    expect(setAt(source, ["config", "params", "a"], undefined)).toEqual({ config: { list: [1, 2] } });
    expect(setAt(source, ["config", "list", 0], undefined)).toEqual({ config: { params: { a: 1 }, list: [2] } });
    expect(setAt(source, ["config", "list", 1], 9)).toEqual({ config: { params: { a: 1 }, list: [1, 9] } });
    expect(setAt({}, ["config", "path"], "/x")).toEqual({ config: { path: "/x" } });
    expect(getAt(source, ["config", "list", 1])).toBe(2);
    expect(getAt(source, ["config", "none", "deeper"])).toBeUndefined();
  });

  test("names, pointers and problems", () => {
    expect(Object.keys(renameKey({ a: 1, b: 2, c: 3 }, "b", "z"))).toEqual(["a", "z", "c"]);
    expect(freeName("param", ["param", "param2"])).toBe("param3");
    expect(pointerOf(["dataSources", 0, "config", "headers", "a/b~c"])).toBe("/dataSources/0/config/headers/a~1b~0c");
    const at = (path: string) => ({ code: "C", severity: "error" as const, file: "", path, message: path });
    const found = [at("/a"), at("/a/b"), at("/ab")];
    expect(problemsAt(found, "/a").map((p) => p.path)).toEqual(["/a"]);
    expect(problemsAt(found, "/a", true).map((p) => p.path)).toEqual(["/a", "/a/b"]);
  });

  test("a value changes between text, number, yes or no and an expression", () => {
    expect(["a", 1, true, { $expr: "x" }, [1], null].map(modeOf)).toEqual([
      "text",
      "number",
      "bool",
      "expr",
      "json",
      "json",
    ]);
    expect(inMode("5", "number")).toBe(5);
    expect(inMode("x", "number")).toBe(0);
    expect(inMode(5, "text")).toBe("5");
    expect(inMode("me", "expr")).toEqual({ $expr: '"me"' });
    expect(inMode(5, "expr")).toEqual({ $expr: "5" });
    expect(inMode({ $expr: "true" }, "bool")).toBe(true);
    expect(inMode({ $expr: "a.b" }, "text")).toBe("a.b");
    expect(inMode([1], "json")).toEqual([1]);
  });
});
