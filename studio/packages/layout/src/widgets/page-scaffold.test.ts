// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// The parts of a page's Scaffold and AppBar as Flutter 3.47.5 places and
// paints them (STU-005).

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { loadCanvasKit, testParagraphEngine } from "../../test-support/canvaskit.ts";
import { TextDirection } from "../flutter/geometry.ts";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import { roleColor } from "../paint/paint.ts";
import type { CanvasKitParagraphEngine } from "../text/canvaskit-engine.ts";
import { defaultScreenTheme, layoutScreen, type Placed, type WidgetNode } from "./screen.ts";

let engine: CanvasKitParagraphEngine;
beforeAll(async () => {
  engine = testParagraphEngine(await loadCanvasKit());
});
afterAll(() => {
  engine.dispose();
});

const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };

function page(node: WidgetNode, rtl = false): (id: string) => Placed | undefined {
  const { boxes } = layoutScreen(node, {
    engine,
    theme: { ...defaultScreenTheme, width: 360, fontFamilies: ["NotoSans"] },
    textScale: 1,
    textDirection: rtl ? TextDirection.rtl : TextDirection.ltr,
    deviceHeight: 640,
    viewPadding: { top: 40, right: 0, bottom: 30, left: 0 },
    paint: { ...paint, rtl },
  });
  return (id) => boxes.find((b) => b.id === id);
}

const box = (id: string, width: number, height: number): WidgetNode => ({
  id,
  type: "SizedBox",
  props: { width, height },
});

describe("[STU-005] a Scaffold's persistent footer", () => {
  const footer = (props: Record<string, unknown> = {}, rtl = false) => {
    const slots = { persistentFooterButtons: [box("a", 50, 40), box("b", 60, 40)] } as unknown as WidgetNode["slots"];
    return page({ id: "s", type: "Scaffold", props, ...(slots === undefined ? {} : { slots }) }, rtl);
  };

  test("has a divider at its top by default, one pixel of outlineVariant that its buttons stand below", () => {
    const at = footer();
    // 640 - (30 home indicator + 8 + 40 + 8 + 1 border).
    expect(at("s#footer")).toMatchObject({ x: 0, y: 553, w: 360, h: 87 });
    expect(at("b")).toMatchObject({ x: 292, y: 562 });
    expect(at("s")?.paint?.boxes[1]).toMatchObject({
      y: 553,
      border: { kind: "sides", top: { color: roleColor(paint, "outlineVariant"), width: 1 } },
    });
  });

  test("a decoration replaces the divider, and its border pads the buttons", () => {
    const at = footer({
      persistentFooterDecoration: { color: "#336699FF", border: { all: { color: "#000000FF", width: 3 } } },
    });
    expect(at("s#footer")).toMatchObject({ y: 548, h: 92 });
    expect(at("b")).toMatchObject({ x: 289, y: 559 });
    expect(at("s")?.paint?.boxes[1]).toMatchObject({ y: 548, fill: 0x336699ff, border: { kind: "all" } });
  });

  test("the alignment places the row of buttons, from the reading direction's start", () => {
    const start = { persistentFooterAlignment: { start: -1, y: 0 } };
    expect(footer(start)("a")?.x).toBe(8);
    expect(footer(start, true)("a")?.x).toBe(302);
    expect(footer({ persistentFooterAlignment: { start: 0, y: 0 } })("a")?.x).toBe(121);
  });
});

describe("[STU-005] an AppBar's flexibleSpace", () => {
  const bar = (space: WidgetNode) =>
    page({
      id: "s",
      type: "Scaffold",
      slots: {
        appBar: {
          id: "bar",
          type: "AppBar",
          slots: { title: { id: "t", type: "Text", props: { data: "Title" } }, flexibleSpace: space },
        },
      },
    });

  test("fills the bar under the status bar, over its surface and behind its title", () => {
    const at = bar({ id: "f", type: "Container", props: { color: "#336699FF" } });
    // The toolbar's 56 and the status bar's 40.
    expect(at("f")).toMatchObject({ x: 0, y: 0, w: 360, h: 96 });
    expect(at("bar")).toMatchObject({ y: 0, h: 96 });
    const order = (id: string) => at(id)?.paint?.order ?? Number.NaN;
    expect(order("bar")).toBeLessThan(order("f"));
    expect(order("f")).toBeLessThan(order("t"));
  });

  test("of its own height stands at the bar's top, as wide as the bar", () => {
    const at = bar({ id: "f", type: "SizedBox", props: { width: 80, height: 30 } });
    expect(at("f")).toMatchObject({ x: 0, y: 0, w: 360, h: 30 });
    expect(at("t")?.y).toBeGreaterThan(40);
  });
});
