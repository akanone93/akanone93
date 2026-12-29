// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// The axes and keys of the charts and the markers of a timeline, where the runtime's
// widgets put them (packages/plux_charts/lib/src/charts.dart, painters.dart,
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

function boxesOf(node: WidgetNode, rtl = false, locale?: string): (id: string) => Placed | undefined {
  const { boxes } = layoutScreen(node, {
    engine,
    theme: { ...defaultScreenTheme, width: 360, fontFamilies: ["NotoSans"] },
    textScale: 1,
    textDirection: rtl ? TextDirection.rtl : TextDirection.ltr,
    deviceHeight: 640,
    locale,
    paint: { ...paint, rtl },
  });
  return (id) => boxes.find((b) => b.id === id);
}

const middle = (b: Placed | undefined) => (b === undefined ? Number.NaN : b.y + b.h / 2);

describe("[STU-005] a chart's key", () => {
  const dots = (at: Placed | undefined) => (at?.paint?.boxes ?? []).filter((b) => b.w === 10 && b.oval === true);

  for (const type of ["LineChart", "BarChart"]) {
    test(`a ${type}'s stands below its 220 high drawing, a dot in each series' colour before its name`, () => {
      const props = {
        series: [
          { name: "Teas", values: [3, 5] },
          { name: "Coffees", values: [2, 4] },
        ],
        labels: ["Mon", "Tue"],
      };
      const at = boxesOf({ id: "n", type, props });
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
      expect([at("n#p0")?.text, at("n#p1")?.text]).toEqual(["Teas", "Coffees"]);
      // The chart is as much higher: 8 and a line of `bodySmall`; one series has no key.
      expect(at("n")?.h).toBe(228 + (at("n#p0")?.h ?? 0));
      const one = boxesOf({ id: "n", type, props: { ...props, series: props.series.slice(1) } });
      expect(one("n")?.h).toBe(220);
      expect(dots(one("n"))).toEqual([]);
    });
  }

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

// CartesianPainter (packages/plux_charts/lib/src/painters.dart) in a drawing 360 by 220: numbers and labels 16 high in
// labelSmall, the plot from half a number and 2 below the top to 8 above the labels, 8 from the end.
describe("[STU-005] a line or bar chart's value axis", () => {
  const [top, bottom] = [10, 220 - 16 - 8];
  const chart = (type: string, props: Record<string, unknown>, locale?: string) => {
    const own = boxesOf({ id: "n", type, props }, false, locale)("n")?.paint;
    const outline = roleColor(paint, "outlineVariant");
    const boxes = own?.boxes ?? [];
    return {
      lines: own?.lines ?? [],
      texts: own?.texts ?? [],
      grid: boxes.filter((b) => b.fill === outline && b.h === 1),
      marks: boxes.filter((b) => b.fill !== outline),
    };
  };

  test("a grid line at each tick across the plot, its number 6 left of it and on its middle", () => {
    const props = { series: [{ values: [3000, 12000] }], labels: ["A", "B"] };
    for (const type of ["BarChart", "LineChart"]) {
      const { grid, texts } = chart(type, props, "de-DE");
      const ticks = texts.slice(0, 4);
      expect(texts.map((t) => t.text)).toEqual(["0", "5.000", "10.000", "15.000", "A", "B"]);
      const left = Math.max(...ticks.map((t) => t.w)) + 6;
      expect(left).toBeGreaterThan(30);
      expect(grid).toHaveLength(4);
      grid.forEach((line, i) => {
        const y = bottom - ((bottom - top) * i) / 3;
        expect(line.x).toBeCloseTo(left, 5);
        expect(line.x + line.w).toBeCloseTo(352, 5);
        expect(line.y + 0.5).toBeCloseTo(y, 5);
        const number = ticks[i];
        expect((number?.x ?? 0) + (number?.w ?? 0)).toBeCloseTo(left - 6, 5);
        expect((number?.y ?? 0) + 8).toBeCloseTo(y, 5);
        expect(number?.color).toBe(roleColor(paint, "onSurfaceVariant"));
      });
      expect(texts.slice(4).map((t) => t.y)).toEqual([bottom + 4, bottom + 4]);
    }
  });

  test("the numbers are the locale's with up to two fraction digits, plain ones without a locale", () => {
    const numbers = (values: number[], locale?: string) =>
      chart("LineChart", { series: [{ values }] }, locale).texts.map((t) => t.text);
    expect(numbers([1200, 4000], "en")).toEqual(["0", "1,000", "2,000", "3,000", "4,000"]);
    expect(numbers([1200, 4000])).toEqual(["0", "1000", "2000", "3000", "4000"]);
    expect(numbers([0.12, -0.05], "de")).toEqual(["-0,05", "0", "0,05", "0,1", "0,15"]);
    expect(numbers([0.12, -0.05], "not a locale")).toEqual(["-0.05", "0", "0.05", "0.1", "0.15"]);
    // Without a value the axis goes from 0 to 1.
    expect(numbers([])).toEqual(["0", "0.5", "1"]);
  });

  test("bars take 0.8 of their slot side by side, square, and stand on or hang from the zero line", () => {
    const { grid, marks } = chart("BarChart", {
      series: [{ values: [4, -2] }, { values: [2, 1] }],
      labels: ["A", "B"],
    });
    // -2, 0, 2, 4.
    expect(grid).toHaveLength(4);
    const [left, slot] = [grid[0]?.x ?? 0, (grid[0]?.w ?? 0) / 2];
    const unit = (bottom - top) / 6;
    const zero = bottom - 2 * unit;
    const bars = marks.filter((b) => b.oval !== true);
    const expected = [
      [0, 0, zero - 4 * unit, 4 * unit],
      [1, 0, zero, 2 * unit],
      [0, 1, zero - 2 * unit, 2 * unit],
      [1, 1, zero - unit, unit],
    ];
    expect(bars).toHaveLength(4);
    bars.forEach((bar, k) => {
      const [i = 0, s = 0, y = 0, h = 0] = expected[k] ?? [];
      expect(bar.x).toBeCloseTo(left + slot * (i + 0.1) + slot * 0.4 * s, 5);
      expect([bar.w, bar.y, bar.h].map((v) => Math.round(v * 1e4))).toEqual(
        [slot * 0.4, y, h].map((v) => Math.round(v * 1e4)),
      );
      expect(bar.radii).toBeUndefined();
    });
  });

  test("a line runs from the plot's start to its end, its labels centred under its points but inside the chart", () => {
    const labels = ["January", "February", "March"];
    const { grid, lines, texts } = chart("LineChart", { series: [{ values: [0, 2, 4] }], labels });
    const [left, right] = [grid[0]?.x ?? 0, 352];
    expect(lines).toHaveLength(2);
    expect([lines[0]?.x1, lines[0]?.y1, lines[1]?.x2, lines[1]?.y2].map((v) => Math.round(v ?? 0))).toEqual(
      [left, bottom, right, top].map(Math.round),
    );
    const [first, middleOne, last] = texts.slice(-3);
    expect((middleOne?.x ?? 0) + (middleOne?.w ?? 0) / 2).toBeCloseTo((left + right) / 2, 5);
    expect(first?.x).toBe(Math.max(0, left - (first?.w ?? 0) / 2));
    expect((last?.x ?? 0) + (last?.w ?? 0)).toBeCloseTo(360, 5);
  });

  test("labels that would run into each other are left out evenly; without labels the plot ends 6 above the foot", () => {
    const labels = Array.from({ length: 24 }, (_, i) => `Month ${i + 1}`);
    const values = labels.map((_, i) => i);
    const { texts } = chart("BarChart", { series: [{ values }], labels });
    const shown = texts.filter((t) => t.text.startsWith("Month"));
    expect(shown.length).toBeLessThan(12);
    shown.slice(1).forEach((t, i) => {
      expect(t.x).toBeGreaterThan((shown[i]?.x ?? 0) + (shown[i]?.w ?? 0));
    });
    const { grid } = chart("LineChart", { series: [{ values: [1] }] });
    expect((grid[0]?.y ?? 0) + 0.5).toBeCloseTo(214, 5);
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
