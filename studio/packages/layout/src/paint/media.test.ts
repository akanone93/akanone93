// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import { controlPainters } from "./controls.ts";
import { mediaPaint } from "./media.ts";
import { assetOf } from "./media-source.ts";
import { argbToRgba, type PaintTheme } from "./paint.ts";

const scheme = colorSchemeFromSeed(0xff6750a4, false);
const theme: PaintTheme = { scheme };
const role = (r: keyof typeof scheme) => argbToRgba(scheme[r] as number);
const r = { x: 0, y: 0, w: 216, h: 120 };

describe("[WGT-021] [WGT-031] charts from their data, previews of what the device shows", () => {
  test("a bar chart: a bar per value in its series' colour, on the zero line of its axis", () => {
    const paint = mediaPaint(
      { type: "BarChart", props: { series: [{ values: [1, 2] }, { values: [2, 4] }], labels: ["a", "b"] } },
      r,
      theme,
    );
    // The axis: 0 to 4 by 1, a grid line and a number each; then the bars.
    const bars = paint?.boxes.slice(5) ?? [];
    expect(bars.map((b) => b.fill)).toEqual([role("primary"), role("primary"), role("tertiary"), role("tertiary")]);
    // The plot: 120 high, half a number (11 at 1.45) and 2 above, a label and 8 below, as the runtime's painter has it.
    const plot = 120 - (15.95 / 2 + 2) - (15.95 + 8);
    expect(bars[3]?.h).toBeCloseTo(plot, 5);
    expect(bars[0]?.h).toBeCloseTo(plot / 4, 5);
    expect(paint?.texts.map((t) => t.text)).toEqual(["0", "1", "2", "3", "4", "a", "b"]);
  });

  test("a chart without the room for its axes draws nothing, as the runtime's", () => {
    const props = { series: [{ values: [1, 2] }], labels: ["a", "b"] };
    for (const type of ["BarChart", "LineChart"]) {
      const paint = mediaPaint({ type, props }, { x: 0, y: 0, w: 216, h: 30 }, theme);
      expect(paint).toEqual({ boxes: [], texts: [], glyphs: [], lines: [] });
    }
  });

  test("a line chart joins its values, a dot at each", () => {
    const line = mediaPaint({ type: "LineChart", props: { series: [{ values: [1, 3, 2] }] } }, r, theme);
    expect(line?.lines).toHaveLength(2);
    expect(line?.boxes.filter((b) => b.oval === true)).toHaveLength(3);
  });

  test("a sparkline goes from its lowest to its highest value, 3 inside its box, with a dot at its last", () => {
    // SparklinePainter (packages/plux_charts/lib/src/painters.dart), in a box that is not at the origin.
    const at = { x: 10, y: 20, w: 206, h: 32 };
    const spark = (values: unknown) => mediaPaint({ type: "Sparkline", props: { values } }, at, theme);
    const rising = spark([20, 25, 30]);
    const color = role("primary");
    expect(rising?.lines).toEqual([
      { x1: 13, y1: 49, x2: 113, y2: 36, color, width: 2 },
      { x1: 113, y1: 36, x2: 213, y2: 23, color, width: 2 },
    ]);
    expect(rising?.boxes).toEqual([{ x: 210, y: 20, w: 6, h: 6, oval: true, fill: color }]);
    // Values below zero are scaled no other way.
    expect(spark([-2, -4])?.lines).toEqual([{ x1: 13, y1: 23, x2: 213, y2: 49, color, width: 2 }]);
    // Equal values are a flat line in the middle, one value its dot alone in the middle, none nothing.
    expect(spark([5, 5])?.lines).toEqual([{ x1: 13, y1: 36, x2: 213, y2: 36, color, width: 2 }]);
    expect(spark([5])).toMatchObject({ lines: [], boxes: [{ x: 110, y: 33, w: 6, h: 6, oval: true }] });
    expect(spark([])).toEqual({ boxes: [], texts: [], glyphs: [], lines: [] });
    expect(spark(undefined)).toEqual({ boxes: [], texts: [], glyphs: [], lines: [] });
  });

  test("a pie chart's wedges sweep the whole circle from 12 o'clock", () => {
    const pie = mediaPaint({ type: "PieChart", props: { slices: [{ value: 1 }, { value: 3 }] } }, r, theme);
    expect(pie?.boxes.map((b) => b.arc)).toEqual([
      { start: -90, sweep: 90 },
      { start: 0, sweep: 270 },
    ]);
  });

  test("a scanner's viewfinder, a video's play glyph, a native slot's outline; a progress value's arc", () => {
    expect(mediaPaint({ type: "QrScanner", props: { overlayHint: "Scan" } }, r, theme)?.texts[0]?.text).toBe("Scan");
    expect(mediaPaint({ type: "VideoPlayer", props: {} }, r, theme)?.glyphs[0]?.name).toBe("play_circle");
    // An empty url, as for an asset: key the plugin does not list, is the players' error state [AST-005].
    expect(mediaPaint({ type: "VideoPlayer", props: { url: "" } }, r, theme)?.glyphs[0]?.name).toBe("error_outline");
    expect(mediaPaint({ type: "AudioPlayer", props: { url: "" } }, r, theme)?.glyphs[0]?.name).toBe("error_outline");
    expect(mediaPaint({ type: "AudioPlayer", props: { url: "asset:a" } }, r, theme)?.glyphs[0]?.name).toBe(
      "play_arrow",
    );
    expect(mediaPaint({ type: "NativeSlot", props: {} }, r, theme)?.glyphs[0]?.name).toBe("extension");
    expect(mediaPaint({ type: "Text" }, r, theme)).toBeUndefined();
    const progress = controlPainters.get("CircularProgressIndicator")?.({ props: { value: 0.5 } }, r, theme);
    expect(progress?.[0]?.arc).toEqual({ start: -90, sweep: 180, width: 4 });
    expect(assetOf({ asset: { $asset: "a" } })).toBe("a");
    expect(assetOf({ url: "https://x" })).toBeUndefined();
  });
});
