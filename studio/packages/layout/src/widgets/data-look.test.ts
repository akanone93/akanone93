// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// The keys of the charts and the markers of a timeline, where the runtime's
// widgets put them (packages/plux_charts/lib/src/charts.dart,
// packages/plux_components/lib/src/components_a.dart) (STU-005).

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

function boxesOf(node: WidgetNode, rtl = false): (id: string) => Placed | undefined {
  const { boxes } = layoutScreen(node, {
    engine,
    theme: { ...defaultScreenTheme, width: 360, fontFamilies: ["NotoSans"] },
    textScale: 1,
    textDirection: rtl ? TextDirection.rtl : TextDirection.ltr,
    deviceHeight: 640,
    paint: { ...paint, rtl },
  });
  return (id) => boxes.find((b) => b.id === id);
}

const middle = (b: Placed | undefined) => (b === undefined ? Number.NaN : b.y + b.h / 2);

describe("[STU-005] a chart's key", () => {
  const dots = (at: Placed | undefined) => (at?.paint?.boxes ?? []).filter((b) => b.w === 10 && b.oval === true);

  test("a line chart's stands below its 220 high drawing, a dot in each series' colour before its name", () => {
    const props = {
      series: [
        { name: "Teas", values: [3, 5] },
        { name: "Coffees", values: [2, 4] },
      ],
      labels: ["Mon", "Tue"],
    };
    const at = boxesOf({ id: "n", type: "LineChart", props });
    expect(at("n#drawing")).toMatchObject({ y: 0, h: 220 });
    const own = at("n")?.paint;
    expect(Math.max(...(own?.texts ?? []).map((t) => t.y))).toBeLessThan(220 - 16 + 1);
    expect(Math.max(...(own?.lines ?? []).flatMap((l) => [l.y1, l.y2]))).toBeLessThan(220);
    const [first, second] = dots(at("n"));
    expect([first?.fill, second?.fill]).toEqual([roleColor(paint, "primary"), roleColor(paint, "tertiary")]);
    // 10 of dot and 6 of space before the name, on its middle, 8 below the drawing.
    expect(first?.x).toBe((at("n#p0")?.x ?? 0) - 16);
    expect((first?.y ?? 0) + 5).toBeCloseTo(middle(at("n#p0")), 3);
    expect(at("n#p0")?.y).toBe(228);
  });

  test("a pie chart's stands below the pie, which is 176 across in its 180 high box", () => {
    const slices = [
      { label: "A", value: 1 },
      { label: "B", value: 3 },
    ];
    const at = boxesOf({ id: "n", type: "PieChart", props: { slices } });
    const wedges = (at("n")?.paint?.boxes ?? []).filter((b) => b.arc !== undefined);
    expect(wedges).toHaveLength(2);
    expect(wedges[0]).toMatchObject({ x: 92, y: 2, w: 176, h: 176 });
    expect(dots(at("n")).map((d) => d.fill)).toEqual([roleColor(paint, "primary"), roleColor(paint, "tertiary")]);
    expect(at("n#p0")?.y).toBe(188);
  });

  test("a pie of nothing is a ring in outlineVariant", () => {
    const at = boxesOf({ id: "n", type: "PieChart", props: { slices: [{ label: "A", value: 0 }] } });
    expect(at("n")?.paint?.boxes[0]).toMatchObject({
      oval: true,
      border: { kind: "all", side: { color: roleColor(paint, "outlineVariant"), width: 2 } },
    });
  });
});

describe("[STU-005] a StatusTimeline's markers", () => {
  const steps = [
    { label: "Ordered", state: "done", detail: "9:41" },
    { label: "Baking", state: "current" },
    { label: "Paid", state: "failed" },
    { label: "Ready", state: "pending" },
  ];

  test("a circle of 24 in the colour of each step's state with its icon, and a line to the next step", () => {
    const at = boxesOf({ id: "n", type: "StatusTimeline", props: { steps } });
    const own = at("n")?.paint;
    const circles = (own?.boxes ?? []).filter((b) => b.oval === true);
    const color = (role: Parameters<typeof roleColor>[1]) => roleColor(paint, role);
    expect(circles.map((c) => c.fill)).toEqual([
      color("primary"),
      color("primary"),
      color("error"),
      color("outlineVariant"),
    ]);
    expect(circles[0]).toMatchObject({ x: 8, y: 0, w: 24, h: 24 });
    expect((own?.glyphs ?? []).map((g) => [g.name, g.size, g.color])).toEqual([
      ["check", 16, color("onPrimary")],
      ["circle", 8, color("onPrimary")],
      ["close", 16, color("onError")],
    ]);
    const lines = (own?.boxes ?? []).filter((b) => b.w === 2);
    expect(lines.map((l) => l.fill)).toEqual([color("primary"), color("outlineVariant"), color("outlineVariant")]);
    expect(lines[0]).toMatchObject({ x: 19, y: 24 });
    expect((lines[0]?.y ?? 0) + (lines[0]?.h ?? 0)).toBeCloseTo(circles[1]?.y ?? 0, 3);
  });

  test("stands at the end of a right-to-left page's row; the current step's label is bold", () => {
    const at = boxesOf({ id: "n", type: "StatusTimeline", props: { steps } }, true);
    expect(at("n")?.paint?.boxes[0]?.x).toBe(328);
    // Ordered, 9:41, Baking, Paid, Ready.
    expect(at("n#p2")?.textStyle).toMatchObject({ weight: 700 });
    expect(at("n#p0")?.textStyle).toMatchObject({ weight: 500 });
  });
});
