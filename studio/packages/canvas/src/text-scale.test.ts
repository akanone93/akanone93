// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * A screen previewed at another text scale draws its texts at the size they were measured at (build log row 514):
 * every text the layout scales, each at the scale it was laid out with, and none it does not.
 */

import { beforeAll, describe, expect, test } from "bun:test";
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
  material: { star: 0xe838 },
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

/** The paragraph the renderer draws `spec` with: its height, lines and whether lines were cut. */
function drawn(spec: TextSpec): { height: number; lines: number; cut: boolean } {
  const families = [...(spec.families ?? ["Noto Sans"])];
  const builder = ck.ParagraphBuilder.Make(new ck.ParagraphStyle(paragraphStyleOf(ck, spec, families)), fonts);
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
  paragraph.layout(textLayoutWidth(spec.w));
  const out = {
    height: paragraph.getHeight(),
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

  test("what the layout does not scale is not drawn larger: an icon, a search bar's hint in its fixed bar", () => {
    const root = column(
      { id: "i", type: "Icon", props: { icon: { name: "star", set: "material" }, size: 24 } },
      { id: "sb", type: "SearchBar", props: { hintText: "Search" } },
    );
    for (const id of ["s/i#paintglyph", "s/sb#paintt0"]) {
      expect(textAt(root, id, 2)).toEqual(textAt(root, id));
    }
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
    // The number in the circle is not laid out, so it is drawn as it was.
    expect(texts.find((t) => t.text === "1")?.size).toBe(12);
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
