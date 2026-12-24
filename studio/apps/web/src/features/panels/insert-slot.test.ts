// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import type { Node } from "../plugin-canvas/plugin-model.ts";
import { modelOf, placeIn, slotPlace } from "./model.ts";

describe("inserting into a widget with slots [STU-061]", () => {
  test("an empty Scaffold takes the new widget in its body, not its app bar", () => {
    const model = modelOf([{ id: "s", type: "Scaffold" } as Node]);
    expect(placeIn(model, "s")).toEqual({ parent: "s", index: 0, slot: "body" });
  });

  test("a screen's first content goes in its body inside a SafeArea and a Column; a layout goes as it is", () => {
    const model = modelOf([{ id: "s", type: "Scaffold" } as Node]);
    expect(placeIn(model, "s", "ElevatedButton")).toEqual({ parent: "s", index: 0, slot: "body", screenContent: true });
    expect(placeIn(model, "s", "ListView")).toEqual({ parent: "s", index: 0, slot: "body" });
  });

  test("chrome slots take only their own widgets: an AppBar the app bar, a button never", () => {
    const body = { id: "sa", type: "SafeArea", slots: { child: { id: "col", type: "Column", children: [] } } };
    const model = modelOf([{ id: "s", type: "Scaffold", slots: { body } } as Node]);
    expect(placeIn(model, "s", "AppBar")).toEqual({ parent: "s", index: 0, slot: "appBar" });
    expect(placeIn(model, "s", "FloatingActionButton")?.slot).toBe("floatingActionButton");
    // With the body taken, a button goes on into the body's Column, at its end.
    expect(placeIn(model, "s", "ElevatedButton")).toEqual({ parent: "col", index: 0, slot: null });
  });

  test("with the body taken by a widget that holds nothing more, a button has no place on the screen", () => {
    const model = modelOf([{ id: "s", type: "Scaffold", slots: { body: { id: "t", type: "Text" } } } as Node]);
    expect(placeIn(model, "s", "ElevatedButton")).toBeNull();
  });

  test("a wrapper takes it as its child", () => {
    const model = modelOf([{ id: "p", type: "Padding" } as Node]);
    expect(placeIn(model, "p")?.slot).toBe("child");
  });

  test("a required slot is filled before an optional one: an IconButton takes its icon, not its selected icon", () => {
    const model = modelOf([{ id: "b", type: "IconButton" } as Node]);
    expect(placeIn(model, "b", "Icon")?.slot).toBe("icon");
  });

  test("a required list slot takes the widget before an optional single one: a Match fills its branches", () => {
    const model = modelOf([{ id: "m", type: "Match" } as Node]);
    expect(placeIn(model, "m", "Text")).toEqual({ parent: "m", index: 0, slot: "branches", list: true });
    const two = { branches: [{ id: "a", type: "Text" }] } as unknown as Node["slots"];
    const filled = modelOf([{ id: "m", type: "Match", slots: two } as Node]);
    expect(placeIn(filled, "m", "Text")).toEqual({ parent: "m", index: 1, slot: "branches", list: true });
  });

  test("a slot chosen in Layers takes the widget: last in a list slot, a single one only while it is empty", () => {
    const actions = [{ id: "i", type: "IconButton" }];
    const bar = { id: "b", type: "AppBar", slots: { title: { id: "t", type: "Text" }, actions } } as unknown as Node;
    const model = modelOf([bar]);
    expect(slotPlace(model, { parent: "b", slot: "actions" }, "PopupMenuButton")).toEqual({
      parent: "b",
      index: 1,
      slot: "actions",
      list: true,
    });
    expect(slotPlace(model, { parent: "b", slot: "leading" }, "BackButton")).toMatchObject({
      index: 0,
      slot: "leading",
    });
    expect(slotPlace(model, { parent: "b", slot: "title" }, "Text")).toBe("full");
    expect(slotPlace(model, { parent: "b", slot: "leading" }, "Expanded")).toBe("needsFlex");
    expect(slotPlace(model, { parent: "b", slot: "nothing" }, "Text")).toBeNull();
  });
});
