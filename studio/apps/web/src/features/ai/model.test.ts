// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { type AiChange, AiChangeSchema, AiDocumentSchema } from "@plux/api";
import { bytes, change } from "../../test-ai.ts";
import {
  changeIds,
  chosenAtFirst,
  documentsOf,
  groupsOf,
  marksOf,
  nodeTypes,
  pageIdOf,
  pluginFolders,
  pluginOf,
  readablePath,
  shortValue,
  touched,
} from "./model.ts";

const made = (...args: Parameters<typeof change>): AiChange => create(AiChangeSchema, change(...args));

const changes = [
  made(1, "insertNode", { group: 1, node: "n1", target: "body" }),
  made(2, "setValue", { group: 2, target: "page", security: ["Screenshots become possible.", "Shared reason."] }),
  made(3, "setValue", { group: 1, target: "n1" }),
  made(4, "setValue", { group: 2, target: "page", security: ["Shared reason."] }),
  made(5, "deleteNode", { group: 3, target: "old" }),
];

describe("[AI-005] the groups of a proposal's changes", () => {
  test("changes that need each other are one group, in the order of the proposal", () => {
    const groups = groupsOf(changes);
    expect(groups.map((g) => [g.id, g.changes.map((c) => c.id)])).toEqual([
      [2, [2, 4]],
      [1, [1, 3]],
      [3, [5]],
    ]);
  });

  test("a group relevant for security comes first with each reason once, and is not chosen [AI-042]", () => {
    const groups = groupsOf(changes);
    expect(groups[0]?.security).toEqual(["Screenshots become possible.", "Shared reason."]);
    expect([...chosenAtFirst(groups)]).toEqual([1, 3]);
    expect(changeIds(changes, chosenAtFirst(groups))).toEqual([1, 3, 5]);
  });
});

describe("[AI-005] the marks on the canvas", () => {
  const root = (page: string) => (page === "page" ? "page-root" : undefined);

  test("each touched node is marked with what happens to it, a page at its root", () => {
    const marks = marksOf(changes, new Set([1, 2, 3]), root);
    expect([...marks]).toEqual([
      ["n1", "added"],
      ["page-root", "changed"],
      ["old", "removed"],
    ]);
  });

  test("a group that is left out has no marks", () => {
    expect([...marksOf(changes, new Set([3]), root).keys()]).toEqual(["old"]);
  });

  test("a new page is marked once it is on the canvas, and a moved node as moved", () => {
    const list = [
      made(1, "createDocument", { node: "page", file: "pages/new.page.json" }),
      made(2, "createDocument", { node: "elsewhere", file: "flows/save.action.json" }),
      made(3, "moveNode", { node: "n2", target: "body" }),
    ];
    expect([...marksOf(list, new Set([1, 2, 3]), root)]).toEqual([
      ["page-root", "added"],
      ["n2", "moved"],
    ]);
  });
});

describe("[AI-005] the documents of a proposal", () => {
  test("empty content is a document that is not there", () => {
    const list = documentsOf([
      create(AiDocumentSchema, { path: "a.json", content: bytes({ kind: "page", id: "p" }) }),
      create(AiDocumentSchema, { path: "b.json", content: bytes(null) }),
    ]);
    expect(list).toEqual({ "a.json": { kind: "page", id: "p" }, "b.json": null });
    expect(pageIdOf(list["a.json"])).toBe("p");
    expect(pageIdOf(list["b.json"])).toBeUndefined();
  });

  test("the comparison lists what differs, pages first", () => {
    const same = { kind: "page", id: "same" };
    const before = { "plugin.json": { kind: "plugin" }, "same.json": same };
    const after = { "plugin.json": { kind: "plugin", pages: ["p"] }, "same.json": same, "p.json": { kind: "page" } };
    expect(touched(after, before)).toEqual(["p.json", "plugin.json"]);
  });

  test("nodes are found at any depth with their types", () => {
    const types = nodeTypes(
      {
        "p.json": {
          root: { id: "r", type: "Scaffold", slots: { body: { id: "c", children: [{ id: "t", type: "Text" }] } } },
        },
      },
      { "p.json": null },
    );
    expect([...types]).toEqual([
      ["r", "Scaffold"],
      ["t", "Text"],
    ]);
  });
});

describe("[AI-005] the plugin a document belongs to", () => {
  const folders = pluginFolders([
    { path: "plugins/shop/plugin.json", pluginId: "shop-id" },
    { path: "plugins/shop/extra/plugin.json", pluginId: "extra-id" },
    { path: "app.json", pluginId: "" },
  ]);

  test("the deepest folder wins, and a file outside of every folder is the app's", () => {
    expect(pluginOf("plugins/shop/pages/a.page.json", folders)).toBe("shop-id");
    expect(pluginOf("plugins/shop/extra/pages/a.page.json", folders)).toBe("extra-id");
    expect(pluginOf("app.json", folders)).toBe("");
  });

  test("a plugin whose files stand at the top owns them", () => {
    expect(pluginOf("pages/a.page.json", pluginFolders([{ path: "plugin.json", pluginId: "pl" }]))).toBe("pl");
  });
});

describe("[AI-005] values and paths as people read them", () => {
  test("a pointer is written with dots, without the leading props", () => {
    expect(readablePath("/props/style/color")).toBe("style.color");
    expect(readablePath("/state/a~1b")).toBe("state.a/b");
  });

  test("a long value is shortened, a string has no quotes, nothing is empty", () => {
    expect(shortValue(bytes("Sign in"))).toBe("Sign in");
    expect(shortValue(bytes({ a: 1 }))).toBe('{"a":1}');
    expect(shortValue(bytes("x".repeat(200)))).toHaveLength(80);
    expect(shortValue(bytes(null))).toBe("");
  });
});
