// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Cupertino widgets in a Material page as Flutter 3.47.5 lays out and paints
// their texts (STU-005).

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { loadCanvasKit, testParagraphEngine } from "../../test-support/canvaskit.ts";
import { TextDirection } from "../flutter/geometry.ts";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import type { PaintTheme } from "../paint/paint.ts";
import type { CanvasKitParagraphEngine } from "../text/canvaskit-engine.ts";
import { defaultScreenTheme, layoutScreen, type Placed, type WidgetNode } from "./screen.ts";

let engine: CanvasKitParagraphEngine;
beforeAll(async () => {
  engine = testParagraphEngine(await loadCanvasKit());
});
afterAll(() => {
  engine.dispose();
});

/** A page's body with `node` in a column, and its boxes by id. */
function page(node: WidgetNode, typography: PaintTheme["typography"] = {}): (id: string) => Placed | undefined {
  const root: WidgetNode = {
    id: "s",
    type: "Scaffold",
    slots: { body: { id: "col", type: "Column", children: [node] } },
  };
  const { boxes } = layoutScreen(root, {
    engine,
    theme: { ...defaultScreenTheme, width: 360, fontFamilies: ["NotoSans"] },
    textScale: 1,
    textDirection: TextDirection.ltr,
    deviceHeight: 640,
    paint: { scheme: colorSchemeFromSeed(0xff6750a4, false), typography },
  });
  return (id) => boxes.find((b) => b.id === id);
}

const text = (id: string, data: string): WidgetNode => ({ id, type: "Text", props: { data } });

describe("[STU-005] a CupertinoSlidingSegmentedControl's labels", () => {
  const control = (props: Record<string, unknown>) =>
    page({
      id: "n",
      type: "CupertinoSlidingSegmentedControl",
      props: { values: ["cuts", "shaves"], ...props },
      slots: { segments: [text("a", "Haircuts"), text("b", "Shaves")] } as unknown as Record<string, WidgetNode>,
    });

  test("are drawn in the weight they are measured in, so each stays on its line", () => {
    const at = control({ groupValue: "shaves" });
    expect(at("a")?.textStyle).toMatchObject({ size: 13, weight: 500 });
    expect(at("b")?.textStyle).toMatchObject({ size: 13, weight: 600 });
  });

  test("stand on a thumb as wide as the whole segment and 1 more on each side, with both its shadows", () => {
    const at = control({ groupValue: "shaves" });
    const [track, thumb] = at("n")?.paint?.boxes ?? [];
    const label = at("b");
    // sliding_segmented_control.dart:34 (_kThumbInsets), :25 (3 and 2 of padding), :48 (a separator of 1), :1486 (shadows).
    const half = ((track?.w ?? 0) - 6 - 1) / 2;
    expect(thumb?.w).toBeCloseTo(half + 2, 0);
    expect(thumb?.w).toBeGreaterThan((label?.w ?? 0) + 10);
    expect((thumb?.x ?? 0) + (thumb?.w ?? 0)).toBeCloseTo((track?.x ?? 0) + (track?.w ?? 0) - 2, 3);
    expect([thumb?.y, thumb?.h]).toEqual([(track?.y ?? 0) + 2, (track?.h ?? 0) - 4]);
    expect(thumb?.shadows).toEqual([
      { color: 0x0000001f, dx: 0, dy: 3, blur: 8, spread: 0 },
      { color: 0x0000000a, dx: 0, dy: 3, blur: 1, spread: 0 },
    ]);
  });

  test("have no highlighted one without a group value, nor in a momentary control", () => {
    expect(control({})("a")?.textStyle).toMatchObject({ weight: 500 });
    expect(control({ groupValue: "cuts", isMomentary: true })("a")?.textStyle).toMatchObject({ weight: 500 });
  });
});

test("[STU-005] a CupertinoButton's icon is 1.2 times its label's size", () => {
  const icon = (sizeStyle: string) =>
    page({
      id: "n",
      type: "CupertinoButton",
      props: { sizeStyle },
      slots: { child: { id: "i", type: "Icon", props: { icon: { set: "material", name: "star" } } } },
    })("i");
  expect(icon("large")?.w).toBeCloseTo(20.4, 3);
  expect(icon("large")?.paint?.icon?.size).toBeCloseTo(20.4, 3);
  expect(icon("small")?.w).toBeCloseTo(18, 3);
});

describe("[STU-005] a Cupertino widget's text style takes the place of Material's", () => {
  // `height` 0 is Flutter's `kTextHeightNone`: the line is as high as the font makes it.
  test("a button's label: 17 pixels tracked -0.41, small 15 tracked -0.23, each as high as its font", () => {
    const label = (sizeStyle: string) =>
      page({ id: "n", type: "CupertinoButton", props: { sizeStyle }, slots: { child: text("t", "Continue") } })("t");
    const large = label("large");
    expect(large?.textStyle).toMatchObject({ size: 17, weight: 400, letterSpacing: -0.41, height: 0 });
    // Noto Sans is 1.362 em high; `bodyMedium`'s line height made it 24.
    expect(large?.h).toBe(23);
    expect(label("small")?.textStyle).toMatchObject({ size: 15, letterSpacing: -0.23, height: 0 });
  });

  test("a list tile's title and subtitle, and a navigation bar's title", () => {
    const tile = page({
      id: "n",
      type: "CupertinoListTile",
      slots: { title: text("t", "Title"), subtitle: text("u", "Below") },
    });
    expect(tile("t")?.textStyle).toMatchObject({ size: 17, letterSpacing: -0.41, height: 0 });
    expect(tile("u")?.textStyle).toMatchObject({ size: 12, letterSpacing: -0.41, height: 0 });
    const bar = page({ id: "n", type: "CupertinoNavigationBar", slots: { middle: text("t", "Title") } });
    expect(bar("t")?.textStyle).toMatchObject({ size: 17, weight: 600, letterSpacing: -0.41, height: 0 });
  });

  test("the app's bodyLarge token gives Cupertino text its weight, tracking and line height, not its size", () => {
    const bodyLarge = { size: 20, weight: 300, letterSpacing: 1, height: 2 };
    const node: WidgetNode = {
      id: "n",
      type: "CupertinoListTile",
      slots: {
        title: text("t", "Title"),
        trailing: { id: "b", type: "CupertinoButton", slots: { child: text("c", "Go") } },
      },
    };
    const at = page(node, { bodyLarge });
    expect(at("t")?.textStyle).toMatchObject({ size: 17, weight: 300, letterSpacing: 1, height: 2 });
    expect(at("c")?.textStyle).toMatchObject({ size: 17, weight: 400, letterSpacing: -0.41, height: 0 });
  });
});
