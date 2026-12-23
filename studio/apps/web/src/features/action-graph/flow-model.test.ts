// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { applyPatch, type JsonValue } from "../editor/json-patch.ts";
import { buildWhereUsed, checkFlowDelete, isBlocked, type LoadedDoc, renameFlow } from "../safety/index.ts";
import { flowKeyProblem, flowPathOf, flowsOf, newFlow } from "./flow-model.ts";
import { addStepRecipe, buildCatalogue, type GraphLocation, removeStepRecipe, stepsAt } from "./graph-model.ts";

const at: GraphLocation = { kind: "graph", path: "plugins/shop/actions/pay.graph.json" };
const entry = (key: string) => {
  const found = buildCatalogue().find((e) => e.key === key);
  if (found === undefined) {
    throw new Error(`no action ${key}`);
  }
  return found;
};

describe("[STU-065] [ACT-061] named flows of a plugin", () => {
  test("a plugin's flows are its action graphs without a page, by name", () => {
    const documents = [
      { path: "b.graph.json", json: { kind: "actionGraph", id: "2", key: "refund" } },
      { path: "a.graph.json", json: { kind: "actionGraph", id: "1", key: "pay", output: "GuardResult" } },
      { path: "c.graph.json", json: { kind: "actionGraph", id: "3", key: "own", page: "p1" } },
      { path: "p.page.json", json: { kind: "page", id: "p1", key: "home" } },
    ];
    expect(flowsOf(documents)).toEqual([
      { id: "1", key: "pay", path: "a.graph.json", guard: true },
      { id: "2", key: "refund", path: "b.graph.json", guard: false },
    ]);
  });

  test("a flow's name is a key no other action graph of the plugin has (SCH-002)", () => {
    const taken = ["pay"];
    expect(flowKeyProblem("require-sign-in", taken)).toBeUndefined();
    expect(flowKeyProblem("pay", taken)).toBe("taken");
    expect(flowKeyProblem("Pay now", taken)).toBe("form");
    expect(flowKeyProblem("pay-", taken)).toBe("form");
    expect(flowKeyProblem("a".repeat(65), taken)).toBe("form");
    expect(flowPathOf("plugins/shop/plugin.json", "pay")).toBe("plugins/shop/actions/pay.graph.json");
  });

  test("a new guard decides by sign-in and fails closed; a new flow ends at once (NAV-009)", () => {
    expect(newFlow("require-sign-in", "guard", "g1")).toMatchObject({
      schemaVersion: "1.0.0",
      kind: "actionGraph",
      id: "g1",
      key: "require-sign-in",
      output: "GuardResult",
      steps: [
        {
          action: "condition",
          input: { when: { $expr: "user.authenticated" } },
          // biome-ignore lint/suspicious/noThenProperty: a condition's branch is named `then` in the action registry
          branches: { then: "in", else: "out" },
        },
        { id: "in", action: "stop", input: { result: "allow" } },
        { id: "out", action: "stop", input: { result: "fallback" } },
      ],
    });
    expect(newFlow("pay", "flow", "f1")).toEqual({
      schemaVersion: "1.0.0",
      kind: "actionGraph",
      id: "f1",
      key: "pay",
      steps: [{ id: "end", action: "stop" }],
    });
  });

  test("the first step added to a new flow takes the place of its end, and a flow never has no step (SCH-023)", () => {
    const doc = newFlow("pay", "flow", "f1");
    addStepRecipe(at, entry("logout"), "logout1", buildCatalogue(), "end")(doc);
    expect(stepsAt(doc, at)).toEqual([{ id: "logout1", action: "logout" }]);
    removeStepRecipe(at, "logout1")(doc);
    expect(stepsAt(doc, at)).toEqual([{ id: "end", action: "stop" }]);
  });
});

function docs(): LoadedDoc[] {
  const call = (id: string, flow: string) => ({ id, action: "callFlow", input: { flow } });
  return [
    {
      pluginId: "",
      path: "app.json",
      kind: "app",
      revision: 4,
      json: { kind: "app", triggers: { onAppResume: { steps: [call("c", "shop/pay")] } } },
    },
    {
      pluginId: "S",
      path: "plugins/shop/plugin.json",
      kind: "plugin",
      revision: 2,
      json: { kind: "plugin", key: "shop" },
    },
    {
      pluginId: "C",
      path: "plugins/cards/plugin.json",
      kind: "plugin",
      revision: 2,
      json: { kind: "plugin", key: "cards" },
    },
    {
      pluginId: "S",
      path: "plugins/shop/actions/pay.graph.json",
      kind: "actionGraph",
      revision: 7,
      json: { kind: "actionGraph", id: "f1", key: "pay", steps: [{ id: "end", action: "stop" }] },
    },
    {
      pluginId: "S",
      path: "plugins/shop/actions/unused.graph.json",
      kind: "actionGraph",
      revision: 1,
      json: { kind: "actionGraph", id: "f2", key: "unused", steps: [{ id: "end", action: "stop" }] },
    },
    {
      pluginId: "S",
      path: "plugins/shop/pages/home.page.json",
      kind: "page",
      revision: 3,
      json: {
        kind: "page",
        id: "p1",
        key: "home",
        routeOptions: { guards: [{ $graph: "f1" }] },
        root: { id: "r", type: "Text", events: { onTap: { steps: [call("a", "pay"), call("b", "unknown")] } } },
      },
    },
    {
      pluginId: "C",
      path: "plugins/cards/pages/card.page.json",
      kind: "page",
      revision: 5,
      json: {
        kind: "page",
        id: "p2",
        key: "card",
        root: { id: "r2", type: "Text", events: { onTap: { steps: [call("x", "shop/pay"), call("y", "pay")] } } },
      },
    },
  ];
}

describe("[STU-072] where a flow is used", () => {
  test("a guard, a handler and every callFlow that names it, from its plugin and from others, block its delete", () => {
    const index = buildWhereUsed(docs());
    const check = checkFlowDelete(index, "f1");
    expect(isBlocked(check)).toBe(true);
    expect(check.incoming.map((u) => `${u.path}#${u.pointer}`).sort()).toEqual([
      "app.json#/triggers/onAppResume/steps/0/input/flow",
      "plugins/cards/pages/card.page.json#/root/events/onTap/steps/0/input/flow",
      "plugins/shop/pages/home.page.json#/root/events/onTap/steps/0/input/flow",
      "plugins/shop/pages/home.page.json#/routeOptions/guards/0/$graph",
    ]);
    expect(isBlocked(checkFlowDelete(index, "f2"))).toBe(false);
  });

  test("a rename moves the document and follows every callFlow, in one change set; guards name it by its ID", () => {
    const all = docs();
    const changes = renameFlow(all, buildWhereUsed(all), "f1", "checkout");
    const edits = new Map(changes.flatMap((d) => d.edits.map((e) => [e.path, { pluginId: d.pluginId, edit: e }])));
    expect(new Set(changes.map((d) => d.pluginId)).size).toBe(changes.length);
    expect(edits.get("plugins/shop/actions/pay.graph.json")?.edit).toEqual({
      path: "plugins/shop/actions/pay.graph.json",
      ifRevision: 7,
      delete: true,
    });
    expect(edits.get("plugins/shop/actions/checkout.graph.json")).toMatchObject({
      pluginId: "S",
      edit: { ifRevision: 0, content: { id: "f1", key: "checkout", steps: [{ id: "end", action: "stop" }] } },
    });
    const patched = (path: string) => {
      const found = edits.get(path)?.edit;
      const json = all.find((d) => d.path === path)?.json as JsonValue;
      return JSON.stringify(found !== undefined && "patch" in found ? applyPatch(json, found.patch) : json);
    };
    expect(patched("plugins/shop/pages/home.page.json")).toContain('"input":{"flow":"checkout"}');
    expect(patched("plugins/shop/pages/home.page.json")).toContain('"guards":[{"$graph":"f1"}]');
    expect(patched("plugins/cards/pages/card.page.json")).toContain('"input":{"flow":"shop/checkout"}');
    expect(patched("plugins/cards/pages/card.page.json")).toContain('"input":{"flow":"pay"}');
    expect(patched("app.json")).toContain('"input":{"flow":"shop/checkout"}');
  });
});
