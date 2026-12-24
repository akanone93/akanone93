// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The canvas draws a screen's texts as they were measured: at another text scale at the size they were laid out with
 * (build log rows 514 and 516), and at any scale cut where the device cuts them (row 516), in the weight they are
 * drawn in (row 521).
 */

import { beforeAll, describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";
import {
  argbToRgba,
  colorSchemeFromSeed,
  defaultScreenTheme,
  layoutScreen,
  type ParagraphEngine,
  type Placed,
  ROUTE_TYPE,
  type WidgetNode,
} from "@plux/layout";
import type { CanvasKit, FontMgr } from "canvaskit-wasm";
import { fontBytes, loadCanvasKit } from "../test-support/canvaskit.ts";
import { paragraphStyleOf, runStyleOf } from "./painted.ts";
import type { IconNames, ItemSpec, ScreenStyle, TextSpec } from "./protocol.ts";
import { textLayoutWidth } from "./renderer.ts";
import { ScreenLayouts } from "./screens.ts";
import { canvasParagraphEngine } from "./worker.ts";

let ck: CanvasKit;
let fonts: FontMgr;
let engine: ParagraphEngine;
beforeAll(async () => {
  ck = await loadCanvasKit();
  fonts = ck.FontMgr.FromData(fontBytes()) as FontMgr;
  engine = canvasParagraphEngine(ck, { fonts: [fontBytes()], fontFamily: "Noto Sans" } as never);
});

const scheme = colorSchemeFromSeed(0xff6750a4, false);
const theme = { ...defaultScreenTheme, fontFamilies: ["Noto Sans"] };
const plain: ScreenStyle = {
  deviceHeight: 844,
  theme,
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
};
const icons: IconNames = {
  material: { star: 0xe838, search: 0xe8b6, check: 0xe5ca, backspace: 0xe14a },
  cupertino: {},
  families: { material: ["M"], cupertino: ["C"] },
  mirrored: [],
};
const painted: ScreenStyle = { ...plain, paint: { scheme } };

const text = (id: string, data: string, props: Record<string, unknown> = {}): WidgetNode => ({
  id,
  type: "Text",
  props: { data, ...props },
});
const column = (...children: WidgetNode[]): WidgetNode => ({
  id: "col",
  type: "Column",
  props: { crossAxisAlignment: "start" },
  children,
});

/** The items of `root`'s screen at `textScale`, by scene id. */
function itemsOf(root: WidgetNode, textScale?: number, style = painted): Map<string, ItemSpec> {
  const at = textScale === undefined ? style : { ...style, textScale };
  const { ops } = new ScreenLayouts(icons).replaceAll([{ id: "s", title: "S", x: 0, y: 0, root }], at, engine);
  return new Map(ops.flatMap((op) => (op.op === "add" ? [[op.item.id, op.item] as const] : [])));
}

/** The text item `id` of `root` at `textScale`. */
function textAt(root: WidgetNode, id: string, textScale?: number, style = painted): TextSpec {
  const item = itemsOf(root, textScale, style).get(id);
  if (item?.kind !== "text") {
    throw new Error(`no text item ${id}`);
  }
  return item;
}

/** The box `root`'s layout measured for `id` at `textScale`. */
function measured(root: WidgetNode, id: string, textScale: number): Placed {
  const { boxes } = layoutScreen(root, { engine, theme, deviceHeight: 844, textScale, paint: { scheme } });
  const box = boxes.find((b) => b.id === id);
  if (box === undefined) {
    throw new Error(`no box ${id}`);
  }
  return box;
}

/** The paragraph the renderer draws `spec` with: its height, longest line, lines and whether lines were cut. */
function drawn(
  spec: TextSpec,
  manager: FontMgr = fonts,
): { height: number; width: number; lines: number; cut: boolean } {
  const families = [...(spec.families ?? ["Noto Sans"])];
  const builder = ck.ParagraphBuilder.Make(new ck.ParagraphStyle(paragraphStyleOf(ck, spec, families)), manager);
  if (spec.spans === undefined) {
    builder.addText(spec.text);
  }
  for (const run of spec.spans ?? []) {
    builder.pushStyle(new ck.TextStyle(runStyleOf(ck, spec, run, families)));
    builder.addText(run.text);
    builder.pop();
  }
  const paragraph = builder.build();
  builder.delete();
  paragraph.layout(textLayoutWidth(spec.w, spec.softWrap));
  const out = {
    height: paragraph.getHeight(),
    width: paragraph.getLongestLine(),
    lines: paragraph.getNumberOfLines(),
    cut: paragraph.didExceedMaxLines(),
  };
  paragraph.delete();
  return out;
}

const LONG = "Approve the pending registration requests of every organisation before the end of the working week";

describe("a painted text is drawn at the size it was measured at [A11Y-005] [STU-058] [STU-006]", () => {
  test("a text at scale 2 takes its measured size; its tracking stays, as Flutter's TextScaler leaves it", () => {
    const root = column(text("t", "Launch"), text("long", LONG));
    expect(textAt(root, "s/t")).toMatchObject({ size: 14, letterSpacing: 0.25 });
    const twice = textAt(root, "s/t", 2);
    expect(twice).toMatchObject({ size: 28, letterSpacing: 0.25, height: 1.43 });
    for (const id of ["t", "long"]) {
      expect(drawn(textAt(root, `s/${id}`, 2)).height).toBeCloseTo(measured(root, id, 2).h, 1);
    }
    expect(drawn(textAt(root, "s/long", 2)).lines).toBeGreaterThan(drawn(textAt(root, "s/long")).lines);
  });

  test("a rich text scales each run's own size", () => {
    const root = column({
      id: "r",
      type: "RichText",
      props: {
        textSpan: { text: "Total ", children: [{ text: "12.50", style: { fontSize: 24 } }, { text: " EUR" }] },
      },
    });
    const twice = textAt(root, "s/r", 2);
    expect(twice.size).toBe(28);
    expect(twice.spans?.map((r) => r.size)).toEqual([28, 48, 28]);
    expect(drawn(twice).height).toBeCloseTo(measured(root, "r", 2).h, 1);
  });

  test("a text with an ellipsis is cut where the measured text is cut", () => {
    const root = column(text("two", LONG, { maxLines: 2, overflow: "ellipsis" }));
    const two = textAt(root, "s/two", 2);
    expect(two).toMatchObject({ size: 28, maxLines: 2, overflow: "ellipsis" });
    const paragraph = drawn(two);
    expect(paragraph).toMatchObject({ lines: 2, cut: true });
    expect(paragraph.height).toBeCloseTo(measured(root, "two", 2).h, 1);
  });

  test("an app bar title takes its own limit of 1.34 and stays on its one line", () => {
    const root: WidgetNode = {
      id: "sc",
      type: "Scaffold",
      slots: {
        appBar: { id: "bar", type: "AppBar", slots: { title: text("title", LONG) } },
        body: text("body", "Body"),
      },
    };
    const title = textAt(root, "s/title", 2);
    expect(title.size).toBeCloseTo(22 * 1.34, 5);
    expect(title).toMatchObject({ maxLines: 1, overflow: "ellipsis" });
    expect(drawn(title).height).toBeCloseTo(measured(root, "title", 2).h, 1);
    expect(textAt(root, "s/body", 2).size).toBe(28);
  });

  test("what the layout does not scale is not drawn larger: an icon", () => {
    const root = column({ id: "i", type: "Icon", props: { icon: { name: "star", set: "material" }, size: 24 } });
    expect(textAt(root, "s/i#paintglyph", 2)).toEqual(textAt(root, "s/i#paintglyph"));
  });

  test("an icon that asks for text scaling is drawn at the size its box was scaled to, as the runtime draws it", () => {
    const icon = (id: string, applyTextScaling: boolean, size?: number): WidgetNode => ({
      id,
      type: "Icon",
      props: { icon: { name: "star", set: "material" }, applyTextScaling, ...(size === undefined ? {} : { size }) },
    });
    const root = column(icon("on", true, 20), icon("theme", true), icon("off", false, 20));
    const sizes: [string, number, number][] = [
      ["on", 20, 40],
      ["theme", 24, 48],
      ["off", 20, 20],
    ];
    for (const [id, once, twice] of sizes) {
      expect([id, textAt(root, `s/${id}#paintglyph`).size]).toEqual([id, once]);
      const glyph = textAt(root, `s/${id}#paintglyph`, 2);
      const box = measured(root, id, 2);
      expect([id, glyph.size, glyph.w, box.w, box.h]).toEqual([id, twice, twice, twice, twice]);
      expect([glyph.x, glyph.y]).toEqual([box.x, box.y]);
    }
  });

  test("a Cupertino bar's title stops at the limit its bar measured it at", () => {
    const page: WidgetNode = {
      id: "page",
      type: "CupertinoPageScaffold",
      slots: {
        navigationBar: { id: "nav", type: "CupertinoNavigationBar", slots: { middle: text("mid", "Inbox") } },
        child: text("body", "Body"),
      },
    };
    const at = (id: string, scale?: number) => textAt(page, `s/${id}`, scale);
    expect(at("mid", 2).size).toBeGreaterThan(at("mid").size);
    expect(at("mid", 2).size).toBeLessThan(at("mid").size * 1.5);
    expect(drawn(at("mid", 2)).height).toBeCloseTo(measured(page, "mid", 2).h, 1);
    expect(at("body", 2).size).toBe(at("body").size * 2);
  });

  test("texts in buttons, chips, tiles and dialogs are drawn at their measured size", () => {
    const root = column(
      { id: "b", type: "FilledButton", slots: { child: text("label", "Save") } },
      { id: "c", type: "Chip", slots: { label: text("chip", "Open") } },
      {
        id: "tile",
        type: "ListTile",
        slots: { title: text("title", "Inbox"), subtitle: text("sub", "3 requests") },
      },
    );
    const dialog: WidgetNode = {
      id: "route",
      type: ROUTE_TYPE,
      props: { kind: "dialog" },
      slots: { page: column(text("ask", "Delete this card?")) },
    };
    const sizes: [WidgetNode, string, number][] = [
      [root, "label", 14],
      [root, "chip", 14],
      [root, "title", 16],
      [root, "sub", 14],
      [dialog, "ask", 14],
    ];
    for (const [page, id, size] of sizes) {
      expect([id, textAt(page, `s/${id}`).size]).toEqual([id, size]);
      expect([id, textAt(page, `s/${id}`, 2).size]).toEqual([id, size * 2]);
      expect(drawn(textAt(page, `s/${id}`, 2)).height).toBeCloseTo(measured(page, id, 2).h, 1);
    }
  });

  test("the texts a widget places itself follow the scale their part was laid out with", () => {
    const field: WidgetNode = {
      id: "f",
      type: "TextField",
      props: { value: "Ada", decoration: { labelText: "Name", helperText: "As in your passport" } },
    };
    const hint: WidgetNode = { id: "h", type: "TextField", props: { decoration: { hintText: "Search" } } };
    const cupertino: WidgetNode = { id: "ct", type: "CupertinoTextField", props: { placeholder: "Search" } };
    const sizesOf = (root: WidgetNode, scale?: number) =>
      [...itemsOf(root, scale).values()].flatMap((i) =>
        i.kind === "text" && i.id.includes("#paintt") ? [i.size] : [],
      );
    for (const node of [field, hint, cupertino]) {
      const once = sizesOf(column(node));
      expect(once.length).toBeGreaterThan(0);
      expect(sizesOf(column(node), 2)).toEqual(once.map((s) => s * 2));
    }
    const nav: WidgetNode = {
      id: "n",
      type: "NavigationBar",
      props: {
        selectedIndex: 0,
        destinations: [
          { label: "Home", icon: { name: "star", set: "material" } },
          { label: "Inbox", icon: { name: "star", set: "material" } },
        ],
      },
    };
    // A navigation bar's labels stop at 1.3 (`_kMaxLabelTextScaleFactor`).
    for (const size of sizesOf(column(nav), 2)) {
      expect(size).toBeCloseTo(12 * 1.3, 5);
    }
    expect(sizesOf(column(nav), 2)).toHaveLength(2);
  });

  test("a segmented button's labels fit the segments their scaled measure sized", () => {
    const root = column({
      id: "seg",
      type: "SegmentedButton",
      props: {
        segments: [
          { value: "a", label: "Requests" },
          { value: "b", label: "Archive" },
        ],
        selected: ["a"],
      },
    });
    const label = textAt(root, "s/seg#paintt0", 2);
    expect(label.size).toBe(28);
    expect(drawn(label)).toMatchObject({ lines: 1, cut: false });
  });

  test("a stepper's titles are drawn where they were laid out, its headers grown with them", () => {
    const root = column({
      id: "st",
      type: "Stepper",
      props: {
        currentStep: 0,
        controls: "none",
        steps: [
          { title: "Details", subtitle: "Who applies" },
          { title: "Review", subtitle: "Before sending" },
        ],
      },
    });
    const texts = [...itemsOf(root, 2).values()].filter(
      (i): i is TextSpec => i.kind === "text" && i.id.startsWith("s/st#paintt"),
    );
    const review = texts.find((t) => t.text === "Review");
    const at = measured(root, "st#title1", 2);
    expect(review?.size).toBe(32);
    expect(review?.y).toBeCloseTo(at.y, 5);
    expect(texts.find((t) => t.text === "Who applies")?.size).toBe(24);
  });

  // The numbers of the four tests below are what the runtime's widgets measured on Flutter 3.47.5 (build log row 516).
  test("a stepper's numbers are drawn as the device draws them in their circles, cut where the circle ends", () => {
    const steps = Array.from({ length: 10 }, (_, i) => ({ title: `Step ${i}` }));
    for (const type of ["vertical", "horizontal"]) {
      const root = column({ id: "st", type: "Stepper", props: { type, currentStep: 0, controls: "none", steps } });
      const number = (label: string, scale?: number) =>
        [...itemsOf(root, scale).values()].find(
          (i): i is TextSpec => i.kind === "text" && i.id.startsWith("s/st#paintt") && i.text === label,
        ) as TextSpec;
      const [once, twice] = [number("1"), number("1", 2)];
      expect([once.size, twice.size]).toEqual([12, 24]);
      // A 34-high line from the top of the 24-high circle, so the digit's foot is cut.
      expect(drawn(twice).height).toBeCloseTo(24 * (20 / 14), 0);
      expect(twice.clips?.at(-1)).toMatchObject({ x: twice.x, y: twice.y, w: 24, h: 24 });
      // Two digits are too wide for the circle: the second is on a line below it, and no ellipsis stands for it.
      expect(number("10", 2)).toMatchObject({ size: 24, maxLines: 1, overflow: "clip" });
    }
  });

  test("a chart's labels are as large as the device draws them, apart from each other and inside the chart", () => {
    const labels = ["January", "February", "March", "April", "May", "June"];
    const series = [{ name: "a", values: [3, 5, 2, 4, 6, 1] }];
    for (const type of ["BarChart", "LineChart"]) {
      for (const title of [undefined, "Requests"]) {
        const root = column({
          id: "c",
          type,
          props: { series, labels, ...(title === undefined ? {} : { title }) },
        });
        const axisOf = (scale?: number) =>
          [...itemsOf(root, scale).values()].filter(
            (i): i is TextSpec => i.kind === "text" && i.id.startsWith("s/c#paintt") && labels.includes(i.text),
          );
        expect(axisOf().map((t) => [t.text, t.size])).toEqual(labels.map((l) => [l, 11]));
        const axis = axisOf(2);
        // As the runtime's painter does, every second label is left out where they would not fit side by side.
        expect(axis.map((t) => [t.text, t.size])).toEqual([
          ["January", 22],
          ["March", 22],
          ["May", 22],
        ]);
        const numbers = [...itemsOf(root, 2).values()].filter(
          (i): i is TextSpec => i.kind === "text" && i.id.startsWith("s/c#paintt") && !labels.includes(i.text),
        );
        expect(numbers.map((t) => [t.text, t.size, drawn(t).lines])).toEqual(
          ["0", "2", "4", "6"].map((n) => [n, 22, 1]),
        );
        const box = measured(root, "c", 2);
        const marks = [...itemsOf(root, 2).values()].flatMap((i) =>
          i.kind === "rect" && /^s\/c#paint\d/.test(i.id) ? [i.y + i.h] : [],
        );
        for (const [i, label] of axis.entries()) {
          const { width, height, lines, cut } = drawn(label);
          expect({ lines, cut }).toEqual({ lines: 1, cut: false });
          expect(label.x + width).toBeLessThan(axis[i + 1]?.x ?? box.x + box.w);
          expect(label.y + height).toBeLessThanOrEqual(box.y + box.h + 0.1);
          // The bars, or the line's dots, stand above the labels.
          expect(label.y).toBeGreaterThanOrEqual(Math.max(...marks) - 3);
        }
      }
    }
  });

  test("a search bar's hint is as large as the device draws it, in a bar that grows where its line passes 56", () => {
    const root = column({ id: "sb", type: "SearchBar", props: { hintText: "Search" } });
    const bar = measured(root, "sb", 2);
    const hint = textAt(root, "s/sb#paintt0", 2);
    expect([textAt(root, "s/sb#paintt0").size, hint.size, bar.h]).toEqual([16, 32, 56]);
    expect(hint.y - bar.y).toBeCloseTo(4, 5);
    expect(measured(root, "sb", 3).h).toBe(72);
    const anchor = column({ id: "sa", type: "SearchAnchor", props: { hintText: "Search", suggestions: [] } });
    expect(textAt(anchor, "s/sa#paintt0", 2).size).toBe(32);
  });

  test("a PIN pad's digits and its delete key are as large as the device draws them in their fixed keys", () => {
    const root = column({ id: "pin", type: "SecurePinPad", props: { length: 4 } });
    const pad = measured(root, "pin", 2);
    expect([pad.w, pad.h]).toEqual([measured(root, "pin", 1).w, 282]);
    const one = textAt(root, "s/pin#paintt0", 2);
    expect([textAt(root, "s/pin#paintt0").size, one.text, one.size]).toEqual([24, "1", 48]);
    // The digit's 64-high line starts at the top of its 60-high key, below the dots and their gap.
    expect(one.y - pad.y).toBeCloseTo(26 + 16, 5);
    expect([textAt(root, "s/pin#paintg0").size, textAt(root, "s/pin#paintg0", 2).size]).toEqual([24, 48]);
  });

  test("a picker's rows and search field are as large as the device draws them, as many as fit its fixed box", () => {
    const props = { currencies: ["CHF", "EUR", "GBP"], value: "EUR", searchHint: "Find" };
    for (const [type, codes] of [
      ["CurrencyPicker", ["GBP", "EUR"]],
      ["CountryPicker", ["AT", "FR"]],
    ] as const) {
      const root = column({ id: "p", type, props });
      const box = measured(root, "p", 2);
      expect(box.h).toBe(360);
      const texts = [...itemsOf(root, 2).values()].filter(
        (i): i is TextSpec => i.kind === "text" && i.id.startsWith("s/p#paintt"),
      );
      // The hint in a field 64 high; then two rows 104 high, each its lead, its name and under it its code.
      expect(texts.map((t) => [t.size, Math.round(t.y - box.y)])).toEqual([
        [32, 16],
        [22, 116],
        [32, 88],
        [28, 136],
        [22, 220],
        [32, 192],
        [28, 240],
      ]);
      expect([texts[1]?.text, texts[4]?.text]).toEqual([...codes]);
      const lead = texts[1] as TextSpec;
      expect(texts[2]?.x).toBeCloseTo(16 + drawn(lead).width + 16, 0);
      for (const t of texts) {
        expect(drawn(t)).toMatchObject({ lines: 1, cut: false });
      }
    }
    const checked = column({ id: "p", type: "CurrencyPicker", props });
    // The search icon, then the check in the middle of the selected row, both as large as ever.
    expect(textAt(checked, "s/p#paintg0", 2)).toMatchObject({ size: 24, x: 20, y: 28 });
    expect(textAt(checked, "s/p#paintg1", 2)).toMatchObject({ size: 24, x: 342, y: 224 });
  });

  test("a Layer 2 component's texts scale and keep the colours of their role", () => {
    const root = column({ id: "cc", type: "ConsentCheckbox", props: { label: "I agree to the terms" } });
    const [once, twice] = [textAt(root, "s/cc#p0"), textAt(root, "s/cc#p0", 2)];
    expect([once.size, twice.size]).toEqual([14, 28]);
    expect(twice.color).toBe(once.color);
    expect(drawn(twice).height).toBeCloseTo(measured(root, "cc#p0", 2).h, 1);
    const chart = column({
      id: "bc",
      type: "BarChart",
      props: { title: "Requests", series: [{ values: [1, 2] }], labels: ["A", "B"] },
    });
    const title = textAt(chart, "s/bc#p0", 2);
    expect(title.size).toBe(32);
    const tops = [...itemsOf(chart, 2).values()].flatMap((i) =>
      i.kind === "rect" && /^s\/bc#paint\d/.test(i.id) ? [i.y] : [],
    );
    // The bars start below the title, however large it is drawn.
    expect(Math.min(...tops)).toBeGreaterThanOrEqual(title.y + measured(chart, "bc#p0", 2).h);
  });

  test("a screen drawn without a theme, and a placeholder's name, scale too", () => {
    const root = column(text("t", "Launch"), { id: "u", type: "NotAWidget" });
    expect(textAt(root, "s/t", undefined, plain).size).toBe(theme.fontSize);
    expect(textAt(root, "s/t", 2, plain).size).toBe(theme.fontSize * 2);
    expect(textAt(root, "s/u#label", 2).size).toBe(textAt(root, "s/u#label").size * 2);
  });

  test("a change of the scale replaces the text's item, so its cached paragraph and tiles are drawn again", () => {
    const layouts = new ScreenLayouts();
    const screen = { id: "s", title: "S", x: 0, y: 0, root: column(text("t", "Launch")) };
    layouts.replaceAll([screen], painted, engine);
    const { ops } = layouts.update([screen], [], { ...painted, textScale: 2 }, engine);
    const item = ops.flatMap((op) => (op.op === "replace" && op.item.id === "s/t" ? [op.item] : []))[0];
    expect(item).toMatchObject({ kind: "text", size: 28, color: argbToRgba(scheme.onSurface) });
  });

  test("at scale 1 every item is what it is without a scale", () => {
    const root = column(
      text("t", LONG, { maxLines: 2 }),
      { id: "b", type: "FilledButton", slots: { child: text("label", "Save") } },
      { id: "f", type: "TextField", props: { decoration: { labelText: "Name", helperText: "Help" } } },
      { id: "cc", type: "ConsentCheckbox", props: { label: "I agree" } },
    );
    expect([...itemsOf(root, 1)]).toEqual([...itemsOf(root)]);
  });
});

describe("a text past a limit its component sets is cut where the device cuts it [STU-006] [STU-005]", () => {
  const page = (title: string): WidgetNode => ({
    id: "page",
    type: "Scaffold",
    slots: {
      appBar: { id: "bar", type: "AppBar", slots: { title: text("title", title) } },
      body: column({ id: "c", type: "Chip", slots: { label: text("chip", title) } }),
    },
  });

  test("an app bar's title too long for its bar ends in an ellipsis on its one line", () => {
    const title = textAt(page(LONG), "s/title");
    expect(title).toMatchObject({ size: 22, maxLines: 1, overflow: "ellipsis" });
    expect(drawn(title)).toMatchObject({ lines: 1, cut: true });
    expect(drawn(title).height).toBeCloseTo(measured(page(LONG), "title", 1).h, 1);
  });

  test("a chip's label too long for its chip runs on to the label's edge and is cut there, not at a word", () => {
    for (const scale of [1, 2]) {
      const label = textAt(page(LONG), "s/chip", scale);
      const box = measured(page(LONG), "chip", scale);
      expect(label).toMatchObject({ maxLines: 1, overflow: "fade", softWrap: false });
      expect(label.clips?.at(-1)).toEqual({ x: box.x, y: box.y, w: box.w, h: box.h });
      expect(drawn(label).lines).toBe(1);
      expect(drawn(label).width).toBeGreaterThan(box.w);
      expect(drawn(label).height).toBeCloseTo(box.h, 1);
    }
  });

  test("a text's own softWrap and ellipsis reach the canvas in the same way; a visible one runs past its box", () => {
    const root = column(
      text("cut", LONG, { softWrap: false }),
      text("dots", LONG, { overflow: "ellipsis" }),
      text("runs", LONG, { softWrap: false, overflow: "visible" }),
    );
    expect(textAt(root, "s/cut")).toMatchObject({ maxLines: 1, softWrap: false });
    expect(textAt(root, "s/cut").clips).toHaveLength(1);
    expect(textAt(root, "s/dots")).toMatchObject({ maxLines: 1, overflow: "ellipsis" });
    expect(textAt(root, "s/runs")).toMatchObject({ maxLines: 1, softWrap: false, overflow: "visible" });
    expect(textAt(root, "s/runs").clips).toBeUndefined();
    for (const id of ["cut", "dots", "runs"]) {
      expect([id, drawn(textAt(root, `s/${id}`)).height]).toEqual([id, measured(root, id, 1).h]);
    }
  });

  test("a text within its limits is drawn as it was: a short title and label, a text that wraps, one with maxLines", () => {
    const short = page("Inbox");
    const root = column(text("wraps", LONG), text("two", LONG, { maxLines: 2 }));
    for (const item of [textAt(short, "s/title"), textAt(short, "s/chip"), textAt(root, "s/wraps")]) {
      expect(Object.keys(item)).not.toContain("maxLines");
      expect(Object.keys(item)).not.toContain("softWrap");
      expect(Object.keys(item)).not.toContain("overflow");
    }
    expect(Object.keys(textAt(root, "s/two"))).not.toContain("overflow");
    expect(textAt(root, "s/two").maxLines).toBe(2);
  });

  test("a cut text that crosses the edge of a list keeps its faded copy, cut at its own box too [STU-056]", () => {
    const card = (i: number): WidgetNode => ({
      id: `card${i}`,
      type: "SizedBox",
      props: { width: 200, height: 40 },
      slots: { child: text(`t${i}`, LONG, { softWrap: false }) },
    });
    const strip: WidgetNode = {
      id: "strip",
      type: "SingleChildScrollView",
      props: { scrollDirection: "horizontal" },
      slots: { child: { id: "row", type: "Row", children: [card(0), card(1), card(2)] } },
    };
    const own = textAt(strip, "s/t1");
    const copy = textAt(strip, "s/t1~ghost0");
    expect([own.clips?.length, copy.clips?.length]).toEqual([2, 2]);
    expect(copy.clips?.[1]).toEqual(own.clips?.[1] as never);
    expect(copy.clips?.[0]?.x).toBeGreaterThan(own.clips?.[0]?.x ?? 0);
  });
});

/** Inter as one variable font file, the form an app's own font has; the web app ships it. */
function variableFontBytes(): ArrayBuffer {
  const web = createRequire(join(import.meta.dir, "../../../apps/web/package.json"));
  const bytes = readFileSync(web.resolve("@fontsource-variable/inter/files/inter-latin-wght-normal.woff2"));
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
}

describe("a text in a variable font is measured at the weight it is drawn in [STU-006] (row 521)", () => {
  const family = "Inter";
  const inter: ScreenStyle = { ...painted, theme: { ...theme, fontFamilies: [family] } };
  let measuring: ParagraphEngine;
  let drawing: FontMgr;
  beforeAll(() => {
    drawing = ck.FontMgr.FromData(variableFontBytes()) as FontMgr;
    measuring = canvasParagraphEngine(ck, { fonts: [variableFontBytes()], fontFamily: family } as never);
  });
  const title = (fontWeight: number) =>
    column(text("t", "What's new", { style: { fontSize: 24, height: 1.333, fontWeight } }));
  /** The text item of `root`, measured in the variable font. */
  const itemOf = (root: WidgetNode): TextSpec => {
    const { ops } = new ScreenLayouts(icons).replaceAll([{ id: "s", title: "S", x: 0, y: 0, root }], inter, measuring);
    const item = ops.flatMap((op) => (op.op === "add" && op.item.id === "s/t" ? [op.item] : []))[0];
    if (item?.kind !== "text") {
      throw new Error("no text item s/t");
    }
    return { ...item, families: [family] };
  };

  test("the font has a weight axis: heavier is wider", () => {
    expect(drawing.getFamilyName(0)).toBe(family);
    expect(itemOf(title(700)).w).toBeGreaterThan(itemOf(title(400)).w);
  });

  test.each([400, 500, 600, 700])("at weight %d the box holds the drawn title on one line", (weight) => {
    const spec = itemOf(title(weight));
    const paint = drawn(spec, drawing);
    expect(paint.lines).toBe(1);
    expect(Math.abs(spec.w - paint.width)).toBeLessThan(1);
  });
});
