// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { colorSchemeFromSeed, defaultScreenTheme, type WidgetNode } from "@plux/layout";
import type { CanvasKit } from "canvaskit-wasm";
import { fontBytes, loadCanvasKit, TestEnvironment, tick } from "../test-support/canvaskit.ts";
import { type RangeConfig, type ScreenStyle, PROTOCOL_VERSION as v, type WorkerMessage } from "./protocol.ts";
import { adaptsToSizeClass, RangeChecker } from "./range.ts";
import { atTextScale, textScaledValue } from "./text-scaled.ts";
import { CanvasWorkerCore, canvasParagraphEngine, type DisposableEngine } from "./worker.ts";

let ck: CanvasKit;
let engine: DisposableEngine;

beforeAll(async () => {
  ck = await loadCanvasKit();
  engine = canvasParagraphEngine(ck, { fonts: [fontBytes()], fontFamily: "Noto Sans" } as never);
});

afterAll(() => {
  engine.dispose();
});

const style: ScreenStyle = {
  deviceHeight: 800,
  theme: { ...defaultScreenTheme, fontFamilies: ["Noto Sans"] },
  frame: 0xffffffff,
  frameStroke: 0x11,
  box: 0x22,
  boxStroke: 0x33,
  placeholder: 0x44,
  text: 0x55,
  overflowFill: 0x66,
  overflowBox: 0x77,
  overflowText: 0x88,
  overflowStroke: 0x99,
  paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) },
};

const none = { top: 0, right: 0, bottom: 0, left: 0 };
/** Three phones, at text scale 1 and 2. */
const devices = [
  { device: "small", width: 360, height: 800 },
  { device: "se", width: 375, height: 667 },
  { device: "pixel", width: 412, height: 915 },
];
const configs: RangeConfig[] = devices.flatMap((d) => [1, 2].map((textScale) => ({ ...d, padding: none, textScale })));

const sized = (id: string, props: Record<string, number>): WidgetNode => ({ id, type: "SizedBox", props });
/** A Row of two 185-wide boxes: 370 wide, cut on a screen narrower than that. */
const row: WidgetNode = {
  id: "top",
  type: "Column",
  children: [{ id: "row", type: "Row", children: [sized("a", { width: 185 }), sized("b", { width: 185 })] }],
};
/** A Row of a 300-wide box and a text: fits at the default text size, cut with large text on narrow screens. */
const label: WidgetNode = {
  id: "top",
  type: "Column",
  children: [
    {
      id: "line",
      type: "Row",
      children: [sized("gap", { width: 300 }), { id: "t", type: "Text", props: { data: "Hello" } }],
    },
  ],
};
/** A Column of three 100-high boxes in a 200-high box: cut on every device. */
const column: WidgetNode = {
  id: "top",
  type: "Column",
  children: [
    {
      id: "box",
      type: "SizedBox",
      props: { height: 200 },
      slots: {
        child: { id: "col", type: "Column", children: [0, 1, 2].map((i) => sized(`c${i}`, { height: 100 })) },
      },
    },
  ],
};

describe("the device range check (build log row 453) [STU-005] [STU-057]", () => {
  test("a Row cut on the narrowest phone only is one finding, below the width searched to the logical pixel", async () => {
    const found = await new RangeChecker().check([{ id: "s", root: row }], style, configs, engine);
    expect(found).toEqual([
      {
        screen: "s",
        id: "row",
        type: "Row",
        side: "right",
        pixels: 10,
        devices: ["small"],
        where: "narrow",
        limit: 370,
      },
    ]);
  });

  test("a cut only with larger text names the smallest text scale it starts at, in tenths", async () => {
    const checker = new RangeChecker();
    const found = await checker.check([{ id: "s", root: label }], style, configs, engine);
    expect(found).toHaveLength(1);
    const f = found?.[0];
    expect(f).toMatchObject({ screen: "s", id: "line", type: "Row", side: "right" });
    const from = f?.scaleFrom ?? 0;
    expect(from).toBeGreaterThan(1);
    expect(from).toBeLessThan(2);
    // It is cut from that scale on the narrowest phone, and nowhere a tenth below it.
    const at = async (textScale: number, width: number) =>
      (await new RangeChecker().check(
        [{ id: "s", root: label }],
        style,
        [{ device: "x", width, height: 800, padding: none, textScale }],
        engine,
      )) ?? [];
    expect(await at(from, 360)).toHaveLength(1);
    expect(await at(Math.round((from - 0.1) * 10) / 10, 360)).toHaveLength(0);
    expect(await at(Math.round((from - 0.1) * 10) / 10, 375)).toHaveLength(0);
  });

  test("a cut on every device says so, with the largest overflow", async () => {
    const found = await new RangeChecker().check([{ id: "s", root: column }], style, configs, engine);
    expect(found).toEqual([
      {
        screen: "s",
        id: "col",
        type: "Column",
        side: "bottom",
        pixels: 100,
        devices: ["small", "se", "pixel"],
        where: "every",
      },
    ]);
  });

  test("a check after an edit lays out again only the screen that changed", async () => {
    const checker = new RangeChecker();
    await checker.check(
      [
        { id: "a", root: row },
        { id: "b", root: column },
      ],
      style,
      configs,
      engine,
    );
    const first = checker.laidOut;
    await checker.check(
      [
        { id: "a", root: row },
        { id: "b", root: column },
      ],
      style,
      configs,
      engine,
    );
    expect(checker.laidOut).toBe(first);
    const edited: WidgetNode = { ...column, children: [sized("only", { height: 10 })] };
    const found = await checker.check(
      [
        { id: "a", root: row },
        { id: "b", root: edited },
      ],
      style,
      configs,
      engine,
    );
    expect(checker.laidOut).toBe(first + configs.length);
    expect(found?.map((f) => f.screen)).toEqual(["a"]);
  });

  test("a tablet is laid out only for a screen that changes with the window's size class", async () => {
    const wide: RangeConfig = {
      device: "tablet",
      width: 820,
      height: 1180,
      padding: none,
      textScale: 1,
      adaptiveOnly: true,
    };
    const plain = new RangeChecker();
    await plain.check([{ id: "s", root: row }], style, [wide], engine);
    expect(plain.laidOut).toBe(0);
    const responsive: WidgetNode = { ...row, responsive: { medium: { mainAxisAlignment: "center" } } } as WidgetNode;
    expect(adaptsToSizeClass(responsive)).toBe(true);
    expect(adaptsToSizeClass(row)).toBe(false);
    const adaptive = new RangeChecker();
    await adaptive.check([{ id: "s", root: responsive }], style, [wide], engine);
    expect(adaptive.laidOut).toBe(1);
  });

  test("a size the content scales with the text is worked out again at each scale checked (build log row 488)", async () => {
    // A box 70 high, as the canvas drew `70.0 * device.textScale` at scale 1, holding a 40-high box and a line.
    const boxed: WidgetNode = {
      id: "top",
      type: "Column",
      children: [
        {
          id: "box",
          type: "SizedBox",
          props: { height: 70 },
          slots: {
            child: {
              id: "col",
              type: "Column",
              children: [sized("icon", { height: 40 }), { id: "t", type: "Text", props: { data: "Hello" } }],
            },
          },
        },
      ],
    };
    const frozen = await new RangeChecker().check([{ id: "s", root: boxed }], style, configs, engine);
    expect(frozen?.map((f) => [f.id, f.side])).toEqual([["col", "bottom"]]);
    const scaled = [{ id: "box", path: ["props", "height"], expr: "70.0 * device.textScale" }];
    const found = await new RangeChecker().check([{ id: "s", root: boxed, scaled }], style, configs, engine);
    expect(found).toEqual([]);
  });

  test("a text-scaled value is the arithmetic of numbers and device.textScale; anything else is left as drawn", () => {
    expect(textScaledValue("160.0 * device.textScale", 2)).toBe(320);
    expect(textScaledValue("64.0 + 36.0 * device?.textScale", 1.5)).toBe(118);
    expect(textScaledValue("112.0 * max(1.0, device.textScale)", 0.85)).toBe(112);
    expect(textScaledValue("(10 - 2) / 4 * -device.textScale", 2)).toBe(-4);
    expect(textScaledValue("min(40, 30 * device.textScale)", 2)).toBe(40);
    for (const other of ["format.percent(device.textScale)", "page.w * device.textScale", "1 +", "2 / 0", ""]) {
      expect(textScaledValue(other, 2)).toBeUndefined();
    }
    const root: WidgetNode = {
      id: "a",
      type: "Padding",
      props: { padding: { all: 8 } },
      slots: { child: { id: "b", type: "SizedBox", props: { height: 10 } } },
    };
    const at2 = atTextScale(
      root,
      [
        { id: "a", path: ["props", "padding", "all"], expr: "8 * device.textScale" },
        { id: "b", path: ["props", "height"], expr: "page.h" },
      ],
      2,
    );
    expect(at2?.props).toEqual({ padding: { all: 16 } });
    expect(at2?.slots?.["child"]?.props).toEqual({ height: 10 });
    expect(root.props).toEqual({ padding: { all: 8 } });
    expect(atTextScale(root, [], 2)).toBe(root);
  });

  test("a superseded check stops and answers nothing", async () => {
    const found = await new RangeChecker().check([{ id: "s", root: row }], style, configs, engine, {
      next: () => Promise.resolve(false),
    });
    expect(found).toBeUndefined();
  });

  test("the canvas worker answers a range message between its frames, the newest request only", async () => {
    const env = new TestEnvironment(ck);
    const posted: WorkerMessage[] = [];
    const core = new CanvasWorkerCore((m) => posted.push(m), env.deps());
    await core.receive({
      v,
      type: "init",
      canvas: { width: 0, height: 0 },
      width: 320,
      height: 200,
      dpr: 1,
      options: {
        renderer: "raster",
        tileSize: 256,
        background: 0xffffffff,
        fonts: [fontBytes()],
        fontFamilies: ["Noto Sans"],
        fontFamily: "Noto Sans",
        measureFrames: false,
      },
    });
    const screens = [{ id: "s", root: row }];
    await core.receive({ v, type: "range", requestId: 1, screens, style, configs });
    await core.receive({ v, type: "range", requestId: 2, screens, style, configs });
    for (let i = 0; i < 200 && !posted.some((m) => m.type === "range"); i++) {
      env.drain();
      await tick();
    }
    const answers = posted.filter((m) => m.type === "range");
    expect(answers.map((m) => (m.type === "range" ? m.requestId : 0))).toEqual([2]);
    expect(answers[0]?.type === "range" ? answers[0].findings.map((f) => f.id) : []).toEqual(["row"]);
  });
});
