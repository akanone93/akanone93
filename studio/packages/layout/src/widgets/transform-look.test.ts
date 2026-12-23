// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// What a paint transform does to the canvas (STU-005): a `Transform` turns
// and scales about its middle, as the runtime's builder does
// (packages/plux_flutter/lib/src/render/builders/builders.dart, _transform),
// AnimatedScale and AnimatedSlide draw their end (animation.dart), and the
// texts and icons under a scale are drawn at it.

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { loadCanvasKit, testParagraphEngine } from "../../test-support/canvaskit.ts";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import type { CanvasKitParagraphEngine } from "../text/canvaskit-engine.ts";
import { defaultScreenTheme, layoutScreen, type Placed, type WidgetNode } from "./screen.ts";

let engine: CanvasKitParagraphEngine;
beforeAll(async () => {
  engine = testParagraphEngine(await loadCanvasKit());
});
afterAll(() => {
  engine.dispose();
});

const text: WidgetNode = { id: "x", type: "Text", props: { data: "Hello", style: { fontSize: 10, letterSpacing: 1 } } };

/** The boxes of `child`, 100 by 40 in the middle of a 360 by 640 page, under a widget of `type`. */
function boxesOf(type: string, props: Record<string, unknown>, child: WidgetNode = text): (id: string) => Placed {
  const card: WidgetNode = { id: "c", type: "Container", props: { width: 100, height: 40 }, slots: { child } };
  const root: WidgetNode = {
    id: "r",
    type: "Center",
    slots: { child: { id: "n", type, props, slots: { child: card } } },
  };
  const { boxes } = layoutScreen(root, {
    engine,
    theme: { ...defaultScreenTheme, width: 360, fontFamilies: ["NotoSans"] },
    deviceHeight: 640,
    paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) },
  });
  return (id) => {
    const box = boxes.find((b) => b.id === id);
    if (box === undefined) {
      throw new Error(`no box ${id}`);
    }
    return box;
  };
}

describe("[STU-005] paint transforms on the canvas", () => {
  test("a Transform scales about its middle, or about its alignment and origin when it has them", () => {
    expect(boxesOf("Transform", {})("c")).toMatchObject({ x: 130, y: 300, w: 100, h: 40 });
    expect(boxesOf("Transform", { scale: 2 })("c")).toMatchObject({ x: 80, y: 280, w: 200, h: 80 });
    expect(boxesOf("Transform", { scale: 2, alignment: "topLeft" })("c")).toMatchObject({ x: 130, y: 300, w: 200 });
    // A point 10 right of and 5 below the middle stays where it is.
    const moved = boxesOf("Transform", { scale: 2, origin: { dx: 10, dy: 5 } });
    expect(moved("c")).toMatchObject({ x: 70, y: 275, w: 200, h: 80 });
  });

  test("an AnimatedScale and an AnimatedSlide are drawn at their end", () => {
    expect(boxesOf("AnimatedScale", { scale: 0.5 })("c")).toMatchObject({ x: 155, y: 310, w: 50, h: 20 });
    const corner = boxesOf("AnimatedScale", { scale: 0.5, alignment: "bottomRight" });
    expect(corner("c")).toMatchObject({ x: 180, y: 320, w: 50, h: 20 });
    // By a share of the child's own size.
    const slid = boxesOf("AnimatedSlide", { offset: { dx: 0.5, dy: -1 } });
    expect(slid("c")).toMatchObject({ x: 180, y: 260, w: 100, h: 40 });
  });

  test("a text and an icon under a scale are drawn at it, letter spacing too", () => {
    const plain = boxesOf("Transform", {})("x");
    expect([plain.textScale, plain.textStyle?.size, plain.textStyle?.letterSpacing]).toEqual([undefined, 10, 1]);
    const large = boxesOf("Transform", { scale: 2 })("x");
    expect([large.textScale, large.textStyle?.size, large.textStyle?.letterSpacing]).toEqual([2, 10, 2]);
    const icon: WidgetNode = { id: "i", type: "Icon", props: { icon: { name: "star" }, size: 20 } };
    expect(boxesOf("AnimatedScale", { scale: 1.5 }, icon)("i").paint?.icon?.size).toBe(30);
  });

  test("a FittedBox draws its text as large as it fits it", () => {
    const fitted: WidgetNode = { id: "f", type: "FittedBox", slots: { child: text } };
    const at = boxesOf("Transform", {}, fitted)("x");
    const natural = boxesOf("Transform", {}, { id: "k", type: "Center", slots: { child: text } })("x");
    expect(at.h).toBeCloseTo(40, 3);
    expect(at.textScale).toBeCloseTo(40 / natural.h, 3);
  });
});
