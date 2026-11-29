// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { firstText } from "../plugin-canvas/plugin-model.ts";
import { insetOf, nodesById, pointerOf, sharedValue, withInset } from "./properties-model.ts";
import { subtreeOf } from "./tab-model.ts";

describe("PC-33 the insets editor reads every EdgeInsets form [WGT-010]", () => {
  test("each side's inset from the side, start/end, horizontal/vertical or all", () => {
    const sides = (o: Record<string, unknown>) =>
      (["left", "top", "right", "bottom"] as const).map((s) => insetOf(o, s));
    expect(sides({ all: 32 })).toEqual([32, 32, 32, 32]);
    expect(sides({ horizontal: 16, vertical: 8 })).toEqual([16, 8, 16, 8]);
    expect(sides({ all: 4, top: 12 })).toEqual([4, 12, 4, 4]);
    expect(sides({ start: 20, end: 10 })).toEqual([20, undefined, 10, undefined]);
    expect(sides({})).toEqual([undefined, undefined, undefined, undefined]);
  });

  test("editing one side spreads a shorthand, so the others keep their values", () => {
    expect(withInset({ all: 32 }, "top", 8)).toEqual({ left: 32, top: 8, right: 32, bottom: 32 });
    expect(withInset({ horizontal: 16 }, "left", undefined)).toEqual({ right: 16 });
    expect(withInset({ left: 4 }, "left", undefined)).toBeUndefined();
  });

  test("directional insets stay directional, so they still mirror right to left", () => {
    expect(withInset({ start: 20, end: 10 }, "left", 24)).toEqual({ start: 24, end: 10 });
    expect(withInset({ start: 20, all: 2 }, "top", 6)).toEqual({ start: 20, top: 6, end: 2, bottom: 2 });
  });
});

describe("[STU-121] the inspector reads every widget of a page (build log row 333)", () => {
  // A CustomScrollView's slivers and a SliverAppBar's actions are list-valued slots; a Variant's arms sit apart.
  const badge = { id: "badge", type: "Text", props: { data: { $expr: "string(app.unreadCount)" } } };
  const gap = { id: "gap", type: "SizedBox", props: { height: 16 } };
  const page = {
    root: {
      id: "scaffold",
      type: "Scaffold",
      slots: {
        body: {
          id: "scroll",
          type: "CustomScrollView",
          slots: {
            slivers: [
              {
                id: "bar",
                type: "SliverAppBar",
                slots: { actions: [{ id: "b", type: "Badge", slots: { label: badge } }] },
              },
              {
                id: "v",
                type: "Variant",
                experiment: "x",
                control: gap,
                variants: { wide: { id: "gap2", type: "SizedBox" } },
              },
            ],
          },
        },
      },
    },
  };

  test("a widget in a list-valued slot or in a Variant's arm is found, with its values", () => {
    const nodes = nodesById([page.root]);
    expect([...nodes.keys()].sort()).toEqual(["b", "badge", "bar", "gap", "gap2", "scaffold", "scroll", "v"]);
    expect(sharedValue([nodes.get("badge") ?? {}], "data", "compact")).toEqual({
      mixed: false,
      value: { $expr: "string(app.unreadCount)" },
      overridden: false,
    });
    expect(sharedValue([nodes.get("gap") ?? {}], "height", "compact")).toEqual({
      mixed: false,
      value: 16,
      overridden: false,
    });
  });

  test("a selection's subtree and a screen's first text reach into list slots and arms", () => {
    expect(subtreeOf(page.root).map((n) => n["id"])).toEqual([
      "scaffold",
      "scroll",
      "bar",
      "b",
      "badge",
      "v",
      "gap",
      "gap2",
    ]);
    const titled = {
      id: "r",
      type: "CustomScrollView",
      slots: { slivers: [{ id: "t", type: "Text", props: { data: "Inbox" } }] },
    };
    expect(firstText(titled as never)).toBe("Inbox");
  });

  test("its pointer runs through the list slot's index and the arm", () => {
    expect(pointerOf(page, "badge")).toBe("/root/slots/body/slots/slivers/0/slots/actions/0/slots/label");
    expect(pointerOf(page, "gap")).toBe("/root/slots/body/slots/slivers/1/control");
    expect(pointerOf(page, "gap2")).toBe("/root/slots/body/slots/slivers/1/variants/wide");
  });
});
