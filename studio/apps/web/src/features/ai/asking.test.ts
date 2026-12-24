// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { setupI18n } from "@lingui/core";
import { AiProposalSchema, AiTask } from "@plux/api";
import { loadSourceCatalogue } from "../../test-harness.tsx";
import { aiMessages } from "./ai.messages.ts";
import { type About, askedBefore, asking, MODES } from "./asking.ts";
import type { AskMode } from "./assistant.ts";
import { dataOf } from "./use-canvas-assistant.tsx";

const m = aiMessages(setupI18n({ locale: "en", messages: { en: loadSourceCatalogue() } }));
const target = { document: "pages/home.page.json", nodeIds: ["title"], screen: "Home", spread: false };
const pay = { document: "actions/pay.graph.json", name: "pay" };
const shop = { document: "plugin.json", name: "Shop" };
const nothing: About = { target: undefined, subject: undefined, data: undefined };
const ask = (mode: AskMode, about: Partial<About> = {}) => asking(mode, { ...nothing, ...about }, m);

describe("[AI-010] what each kind of request asks for", () => {
  test("each kind has a task of its own", () => {
    expect(MODES.map((mode) => ask(mode).task)).toEqual([
      AiTask.PAGE,
      AiTask.PLUGIN,
      AiTask.EDIT,
      AiTask.GRAPH,
      AiTask.MOCK,
    ]);
  });

  test("something new can be asked for with nothing selected, and names no document", () => {
    for (const mode of ["create", "screens", "flow"] as const) {
      expect(ask(mode, { target, data: shop })).toMatchObject({ ready: true, target: undefined });
    }
  });

  test("a change needs a selection on one screen", () => {
    expect(ask("change")).toMatchObject({ ready: false, about: m.targetNone });
    expect(ask("change", { target: { ...target, spread: true } })).toMatchObject({
      ready: false,
      about: m.targetScreens,
    });
    expect(ask("change", { target })).toMatchObject({ ready: true, target, about: m.targetWidgets(1, "Home") });
    expect(ask("change", { target: { ...target, nodeIds: [] } }).about).toBe(m.targetScreen("Home"));
  });

  test("a flow another pane named is changed as a whole", () => {
    expect(ask("flow", { subject: pay, target })).toMatchObject({
      ready: true,
      target: { document: pay.document, nodeIds: [] },
      about: "Changes the flow pay.",
      send: m.change,
    });
  });

  test("mock data is for the document with data sources, and cannot be asked for without one", () => {
    expect(ask("data", { target })).toMatchObject({ ready: false, target: undefined, about: m.targetNoData });
    expect(ask("data", { data: shop })).toMatchObject({
      ready: true,
      target: { document: "plugin.json", nodeIds: [] },
      about: m.targetData("Shop"),
    });
  });
});

describe("[AI-010] asking again what was asked before", () => {
  const before = (task: AiTask, document = "") => askedBefore(create(AiProposalSchema, { task, document }));

  test("the kind of request comes back, with the flow or the document it was about", () => {
    expect(before(AiTask.PLUGIN)).toEqual({ mode: "screens", subject: undefined });
    expect(before(AiTask.GRAPH)).toEqual({ mode: "flow", subject: undefined });
    expect(before(AiTask.GRAPH, "plugins/shop/actions/pay.graph.json")).toEqual({
      mode: "flow",
      subject: { document: "plugins/shop/actions/pay.graph.json", name: "pay" },
    });
    expect(before(AiTask.MOCK, "plugin.json").subject?.name).toBe("plugin");
  });

  test("a change is about what is selected now, and an unknown kind starts as a new screen", () => {
    expect(before(AiTask.EDIT, target.document)).toEqual({ mode: "change", subject: undefined });
    expect(before(AiTask.UNSPECIFIED)).toEqual({ mode: "create", subject: undefined });
  });
});

describe("[AI-010] which document mock data is for", () => {
  const file = (path: string, json: object) => ({ path, content: new TextEncoder().encode(JSON.stringify(json)) });
  const dataSources = [{ id: "d1", name: "rates" }];
  const home = (rest: object = {}) => file(target.document, { kind: "page", title: "Home", ...rest });
  const plugin = (rest: object = {}) => file("plugins/shop/plugin.json", { kind: "plugin", name: "Shop", ...rest });

  test("the screen in hand when it has data sources of its own, else the plugin", () => {
    const both = [home({ dataSources }), plugin({ dataSources })];
    expect(dataOf(target, both, {})).toEqual({ document: target.document, name: "Home" });
    expect(dataOf(undefined, both, {})).toEqual({ document: "plugins/shop/plugin.json", name: "Shop" });
    expect(dataOf(target, [home(), plugin({ dataSources })], {})?.name).toBe("Shop");
  });

  test("a data source that was just added counts, and one that was just removed does not", () => {
    const list = [home({ dataSources }), plugin()];
    expect(dataOf(target, [home(), plugin()], { [target.document]: { dataSources } })?.name).toBe("Home");
    expect(dataOf(target, list, { [target.document]: { dataSources: [] } })).toBeUndefined();
  });

  test("nothing without a data source", () => {
    expect(dataOf(target, [home(), plugin()], {})).toBeUndefined();
    expect(dataOf(undefined, [], {})).toBeUndefined();
  });
});
