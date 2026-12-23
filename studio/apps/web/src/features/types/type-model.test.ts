// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import {
  declarationOf,
  draftOf,
  isComplete,
  partProblem,
  putType,
  removeType,
  takenTypeNames,
  typeNameProblem,
  typesOf,
} from "./type-model.ts";

const keys = () => {
  let n = 0;
  return () => `k${n++}`;
};
const loan = {
  name: "Loan",
  "x-origin": "import",
  fields: [
    { name: "id", type: "string", "x-pii": true },
    { name: "rates", type: "list<list<double>>", sensitive: true, description: "By year" },
  ],
};

describe("[SCH-010] the declared types of a document", () => {
  test("a type is edited as a draft that keeps what the form does not know", () => {
    const draft = draftOf(loan, keys());
    expect(declarationOf(draft)).toEqual(loan);
    const [id, rates] = draft.fields;
    const changed = {
      ...draft,
      description: "A loan",
      fields: [
        { ...(id as NonNullable<typeof id>), type: "int" },
        { ...(rates as NonNullable<typeof rates>), sensitive: false, description: " " },
      ],
    };
    expect(declarationOf(changed)).toEqual({
      name: "Loan",
      "x-origin": "import",
      description: "A loan",
      fields: [
        { name: "id", type: "int", "x-pii": true },
        { name: "rates", type: "list<list<double>>" },
      ],
    });
  });

  test("an enum is its values, and needs one", () => {
    const status = { name: "Status", enum: ["open", "Closed"] };
    const draft = draftOf(status, keys());
    expect(draft.kind).toBe("enum");
    expect(declarationOf(draft)).toEqual(status);
    expect(isComplete(draft)).toBe(true);
    expect(isComplete({ ...draft, members: [] })).toBe(false);
  });

  test("a new type is an object whose first field needs a name", () => {
    const draft = draftOf(undefined, keys());
    expect(isComplete(draft)).toBe(false);
    const fields = draft.fields.map((f) => ({ ...f, name: "amount", type: "decimal" }));
    expect(declarationOf({ ...draft, name: "Offer", fields })).toEqual({
      name: "Offer",
      fields: [{ name: "amount", type: "decimal" }],
    });
  });

  test("names are checked as the compiler checks them", () => {
    expect(typeNameProblem("loan", [])).toBe("form");
    expect(typeNameProblem(`L${"o".repeat(64)}`, [])).toBe("form");
    expect(typeNameProblem("Loan", ["Loan"])).toBe("taken");
    expect(typeNameProblem("PluxLoan", [])).toBe("reserved");
    expect(typeNameProblem("EdgeInsets", [])).toBe("reserved");
    expect(typeNameProblem("Loan", ["Offer"])).toBeUndefined();
    const fields = [
      { key: "a", name: "id" },
      { key: "b", name: "id" },
    ];
    expect(partProblem(fields, { key: "b", name: "id" }, "object")).toBe("taken");
    expect(partProblem(fields, { key: "b", name: "Amount" }, "object")).toBe("form");
    expect(partProblem(fields, { key: "b", name: "Amount" }, "enum")).toBeUndefined();
  });

  test("a plugin's names and the app's are one space; the app's avoid those of every plugin", () => {
    const docs = [
      { kind: "app", pluginId: "", json: { types: [{ name: "Money2", fields: [] }] } },
      { kind: "plugin", pluginId: "a", json: { types: [loan] } },
      { kind: "plugin", pluginId: "b", json: { types: [{ name: "Card", fields: [] }] } },
      { kind: "page", pluginId: "a", json: { types: [{ name: "Not" }] } },
    ];
    expect(takenTypeNames(docs, "a")).toEqual(["Money2", "Loan"]);
    expect(takenTypeNames(docs, "")).toEqual(["Money2", "Loan", "Card"]);
  });

  test("recipes add a type, write over it and take the list away with the last one", () => {
    const doc: Record<string, unknown> = {};
    putType(loan)(doc);
    putType({ name: "Status", enum: ["open"] })(doc);
    putType({ name: "Loan", fields: [] })(doc);
    expect(doc["types"]).toEqual([
      { name: "Loan", fields: [] },
      { name: "Status", enum: ["open"] },
    ]);
    expect(typesOf(doc).map((t) => [t.name, t.kind, t.size])).toEqual([
      ["Loan", "object", 0],
      ["Status", "enum", 1],
    ]);
    removeType("Loan")(doc);
    removeType("Status")(doc);
    expect(doc).toEqual({});
  });
});
