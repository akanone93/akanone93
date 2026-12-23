// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { domainAllowed, refusedHosts } from "./source-base-url.tsx";
import {
  addCondition,
  comparisonOn,
  groupOf,
  inGroup,
  kindOfField,
  operatorsOf,
  regroup,
  withOperator,
  withParam,
} from "./source-filter.ts";
import { emptyOf, shapeOf, typeDecls } from "./source-types.ts";
import { addAddresses, baseUrlsOf, withAddresses, withDomains } from "./use-source-editor.ts";

const a = { field: "a", op: "eq", value: 1 };
const b = { field: "b", op: "eq", value: 2 };

describe("a filter of a database source [DB-006]", () => {
  test("a field offers the comparisons the compiler allows for its type", () => {
    expect(["string?", "int", "bool", "list<string>", "Task", "money"].map(kindOfField)).toEqual([
      "text",
      "number",
      "bool",
      "other",
      "other",
      "other",
    ]);
    expect(operatorsOf("bool")).toEqual(["eq", "ne", "isNull", "notNull"]);
    expect(operatorsOf("int")).not.toContain("contains");
    expect(operatorsOf("Task")).toEqual(["isNull", "notNull"]);
    expect(comparisonOn("t", "Task")).toEqual({ field: "t", op: "isNull" });
    expect(comparisonOn("n", "int", "contains")).toEqual({ field: "n", op: "eq", value: 0 });
  });

  test("another operator keeps the value where it still fits", () => {
    expect(withOperator(a, "gt", "int")).toEqual({ ...a, op: "gt" });
    expect(withOperator(a, "in", "int")).toEqual({ field: "a", op: "in", value: [] });
    expect(withOperator({ field: "a", op: "in", value: [1] }, "eq", "int")).toEqual({ field: "a", op: "eq", value: 0 });
    expect(withOperator(a, "isNull", "int")).toEqual({ field: "a", op: "isNull" });
    expect(withOperator(withParam(a, "p"), "ne", "int")).toEqual({ field: "a", op: "ne", param: "p" });
  });

  test("conditions become a group, and a group changes between all, any and not without losing one", () => {
    expect(addCondition(undefined, a)).toEqual(a);
    expect(addCondition(a, b)).toEqual({ and: [a, b] });
    expect(groupOf({ or: [a] })).toEqual({ key: "or", items: [a] });
    expect(inGroup("not", [a, b])).toEqual({ not: { and: [a, b] } });
    const not = regroup({ and: [a, b] }, "not");
    expect(not).toEqual({ not: { and: [a, b] } });
    expect(regroup(not, "or")).toEqual({ or: [a, b] });
    expect(regroup({ not: a }, "and")).toEqual({ and: [a] });
    expect(regroup({ or: [a, b] }, "and")).toEqual({ and: [a, b] });
  });
});

describe("the types and addresses the form offers [DAT-001] [DAT-003]", () => {
  const types = typeDecls(
    {
      types: [
        {
          name: "Task",
          fields: [
            { name: "id", type: "string" },
            { name: "tags", type: "list<string>" },
          ],
        },
      ],
    },
    { types: [{ name: "Task", fields: [] }, { name: "Mood", enum: ["good", "bad"] }, 1] },
  );

  test("a plugin's type wins over the app's, and each has its emptiest value", () => {
    expect(types.map((t) => t.name)).toEqual(["Mood", "Task"]);
    expect(emptyOf("Task", types)).toEqual({ id: "", tags: [] });
    expect(
      ["Mood", "list<Task>", "map<string, int>", "int?", "bool", "nonsense<"].map((t) => emptyOf(t, types)),
    ).toEqual(["good", [], {}, null, false, null]);
    expect(shapeOf("map<string, int>", types).kind).toBe("json");
  });

  test("a field of a declared type starts as a value of its own type (E-A-f4-01) [SCH-010]", () => {
    const visit = typeDecls({
      types: [
        {
          name: "Visit",
          fields: ["date", "color", "money", "decimal", "duration"].map((type) => ({ name: type, type })),
        },
      ],
    });
    expect(emptyOf("Visit", visit)).toEqual({
      date: "2000-01-01",
      color: "#000000",
      money: { amount: "0", currency: "EUR" },
      decimal: "0",
      duration: 0,
    });
  });

  test("a type that holds itself ends as JSON instead of a form without end", () => {
    const node = typeDecls({ types: [{ name: "Node", fields: [{ name: "next", type: "Node" }] }] });
    expect(emptyOf("Node", node)).toEqual({ next: { next: { next: { next: null } } } });
  });

  test("addresses go into their environment, and only a text variable that is no secret can hold one", () => {
    const app = {
      variables: [
        { name: "url", type: "string" },
        { name: "key", type: "string", sensitive: true },
        { name: "size", type: "int" },
      ],
      environments: [{ key: "p", name: "Production", values: { url: "https://a.example" } }, { key: "s" }],
    };
    const next = withAddresses(app, addAddresses({}, "url", { s: " https://b.example ", p: "" }));
    expect(baseUrlsOf(next)).toEqual([
      {
        name: "url",
        urls: [
          { key: "p", environment: "Production", url: "https://a.example" },
          { key: "s", environment: "s", url: "https://b.example" },
        ],
      },
    ]);
    expect(withAddresses(app, {})).toBe(app);
  });

  test("a base URL on a domain the plugin does not declare is named, as the compiler matches it [SEC-080]", () => {
    expect(domainAllowed("api.example.org", ["*.example.org"])).toBe(true);
    expect(domainAllowed("example.org", ["*.example.org"])).toBe(false);
    const urls = ["https://a.example/v1", "https://a.example/v2", "http://plain.example", "nonsense", undefined];
    const base = { name: "url", urls: urls.map((url, i) => ({ key: String(i), environment: String(i), url })) };
    expect(refusedHosts(base, [])).toEqual(["a.example"]);
    expect(refusedHosts(base, ["a.example"])).toEqual([]);
    expect(withDomains({ capabilities: { networkDomains: ["x"], deviceApis: [] } }, ["a.example"])).toEqual({
      capabilities: { networkDomains: ["x", "a.example"], deviceApis: [] },
    });
    expect(withDomains({}, [])).toEqual({});
  });
});
