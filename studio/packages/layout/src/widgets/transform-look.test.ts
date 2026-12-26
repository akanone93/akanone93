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

  /** Where the canvas draws a point of a box's own space: through the box's turn. */
  const seen = (box: Placed, x: number, y: number): readonly [number, number] => {
    const [a, b, c, d, tx, ty] = box.turn ?? [1, 0, 0, 1, 0, 0];
    return [a * x + c * y + tx, b * x + d * y + ty];
  };
  const near = (at: readonly [number, number], x: number, y: number): void => {
    expect(at[0]).toBeCloseTo(x, 6);
    expect(at[1]).toBeCloseTo(y, 6);
  };

  test("a rotated Transform keeps its child's upright box and turns it, its text with it", () => {
    const at = boxesOf("Transform", { angle: 0.5 });
    // The box as it was laid out; its middle (180, 320) stays, its corners go round it clockwise.
    expect(at("c")).toMatchObject({ x: 130, y: 300, w: 100, h: 40 });
    near(seen(at("c"), 180, 320), 180, 320);
    const [cos, sin] = [Math.cos(0.5), Math.sin(0.5)];
    near(seen(at("c"), 130, 300), 180 - 50 * cos + 20 * sin, 320 - 50 * sin - 20 * cos);
    near(seen(at("c"), 230, 300), 180 + 50 * cos + 20 * sin, 320 + 50 * sin - 20 * cos);
    expect(at("x").turn).toEqual(at("c").turn as NonNullable<Placed["turn"]>);
    // The Transform itself takes its upright place, as in Flutter.
    expect(at("n").turn).toBeUndefined();
    expect(at("n")).toMatchObject({ x: 130, y: 300, w: 100, h: 40 });
    expect(boxesOf("Transform", { angle: 0 })("c").turn).toBeUndefined();
    expect(boxesOf("Transform", { angle: 2 * Math.PI })("c").turn).toBeUndefined();
  });

  test("a rotation scales with its Transform once: the turn holds the scale, the text keeps its size", () => {
    const at = boxesOf("Transform", { angle: Math.PI / 2, scale: 2, offset: { dx: 10, dy: 0 } });
    expect(at("c")).toMatchObject({ x: 130, y: 300, w: 100, h: 40 });
    near(seen(at("c"), 130, 300), 190 + 40, 320 - 100);
    expect([at("x").textScale, at("x").textStyle?.letterSpacing]).toEqual([undefined, 1]);
    // A scale inside a rotation is laid on the upright box, as anywhere.
    const inner: WidgetNode = { id: "s", type: "Transform", props: { scale: 2 }, slots: { child: text } };
    const scaled = boxesOf("Transform", { angle: Math.PI / 2 }, inner)("x");
    expect([scaled.textScale, scaled.turn === undefined]).toEqual([2, false]);
  });

  test("a rotation inside a rotation adds up", () => {
    const inner: WidgetNode = { id: "t", type: "Transform", props: { angle: 0.25 }, slots: { child: text } };
    const box = boxesOf("Transform", { angle: 0.5 }, inner)("x");
    expect(Math.atan2(box.turn?.[1] ?? 0, box.turn?.[0] ?? 0)).toBeCloseTo(0.75, 6);
  });

  test("flipX and flipY mirror about the middle, whatever the alignment", () => {
    const across = boxesOf("Transform", { flipX: true, alignment: "topLeft" })("x");
    near(seen(across, 130, 300), 230, 300);
    const down = boxesOf("Transform", { flipY: true })("c");
    near(seen(down, 130, 300), 130, 340);
    expect(boxesOf("Transform", { flipX: false })("c").turn).toBeUndefined();
  });

  test("an AnimatedRotation is drawn turned to its end, about its alignment", () => {
    near(seen(boxesOf("AnimatedRotation", { turns: 0.25 })("c"), 130, 300), 200, 270);
    near(seen(boxesOf("AnimatedRotation", { turns: 0.25, alignment: "topLeft" })("c"), 230, 300), 130, 400);
  });

  test("the clip a turned widget puts on its children turns with it; one from above it does not", () => {
    const clipped = (type: string, props: Record<string, unknown>, id: string): WidgetNode => ({
      id,
      type,
      props,
      slots: { child: text },
    });
    const inside = boxesOf("Transform", { angle: 0.5 }, clipped("ClipRRect", { borderRadius: 4 }, "k"))("x");
    expect(inside.paint?.clips.map((c) => c.turn)).toEqual([inside.turn]);
    const outside = boxesOf("ClipRRect", { borderRadius: 4 }, clipped("Transform", { angle: 0.5 }, "t"))("x");
    expect(outside.turn).toBeDefined();
    expect(outside.paint?.clips.map((c) => c.turn)).toEqual([undefined]);
  });

  test("a FittedBox draws its text as large as it fits it", () => {
    const fitted: WidgetNode = { id: "f", type: "FittedBox", slots: { child: text } };
    const at = boxesOf("Transform", {}, fitted)("x");
    const natural = boxesOf("Transform", {}, { id: "k", type: "Center", slots: { child: text } })("x");
    expect(at.h).toBeCloseTo(40, 3);
    expect(at.textScale).toBeCloseTo(40 / natural.h, 3);
  });
});
