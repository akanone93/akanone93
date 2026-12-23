// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Cupertino widgets in a Material page as Flutter 3.47.5 lays out and paints
// their texts (STU-005).

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { loadCanvasKit, testParagraphEngine } from "../../test-support/canvaskit.ts";
import { TextDirection } from "../flutter/geometry.ts";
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

/** A page's body with `node` in a column, and its boxes by id. */
function page(node: WidgetNode): (id: string) => Placed | undefined {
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
    paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) },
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
