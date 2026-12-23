// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { readdirSync } from "node:fs";
import { join } from "node:path";
import { loadCanvasKit, testParagraphEngine } from "../../test-support/canvaskit.ts";
import { TextDirection } from "../flutter/geometry.ts";
import { RenderParagraph } from "../flutter/paragraph.ts";
import type { TextStyle } from "../flutter/text-style.ts";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import { argbToRgba } from "../paint/paint.ts";
import type { CanvasKitParagraphEngine } from "../text/canvaskit-engine.ts";
import { TextAlign } from "../text/paragraph-engine.ts";
import { cupertinoWidgetBuilders } from "./cupertino.ts";
import { ROUTE_TYPE } from "./page-route.ts";
import { phoneRegionLabel } from "./phone-region.ts";
import {
  defaultScreenTheme,
  defaultWidgetBuilders,
  layoutScreen,
  type ScreenTheme,
  type WidgetContext,
  type WidgetNode,
} from "./screen.ts";

let engine: CanvasKitParagraphEngine;
const theme: ScreenTheme = { ...defaultScreenTheme, fontFamilies: ["NotoSans", "NotoNaskhArabic"] };
const text = (id: string, data: string): WidgetNode => ({ id, type: "Text", props: { data } });

beforeAll(async () => {
  engine = testParagraphEngine(await loadCanvasKit());
});

afterAll(() => {
  engine.dispose();
});

/** The width and height of `data` as one unconstrained paragraph in `families`. */
function measure(data: string, families: readonly string[]): { w: number; h: number } {
  const layout = layoutScreen(text("t", data), { engine, theme: { ...theme, fontFamilies: families } });
  const box = layout.boxes.find((b) => b.id === "t");
  return { w: box?.w ?? -1, h: box?.h ?? -1 };
}

describe("layoutScreen [STU-005] [STU-006]", () => {
  test("lays a column of text and a button out with the engine's text sizes", () => {
    const root: WidgetNode = {
      id: "scaffold",
      type: "Scaffold",
      slots: {
        body: {
          id: "col",
          type: "Column",
          children: [text("title", "Welcome"), { id: "go", type: "FilledButton", slots: { child: text("l", "Go") } }],
        },
      },
    };
    const layout = layoutScreen(root, { engine, theme });
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    const title = byId.get("title");
    const go = byId.get("go");
    expect(title).toMatchObject({ kind: "text", text: "Welcome", x: 16, y: 16 });
    // A 16-px Noto Sans line is not the old estimate (7 chars × 8.8 px × 1.4 lines).
    expect(title?.h).toBeCloseTo(measure("Welcome", theme.fontFamilies).h, 5);
    expect(title?.w).toBeGreaterThan(0);
    expect(title?.w).not.toBeCloseTo(7 * 16 * 0.55, 1);
    expect(go).toMatchObject({ kind: "box", text: "Go", h: 48, y: 16 + (title?.h ?? 0) + 8 });
    // A Material 3 button: its label (14 px, w500) between 24-px paddings, at least 64 px wide (S4.3).
    expect(go?.w).toBeGreaterThanOrEqual(64);
    expect(go?.w).toBeCloseTo(66.86, 1);
    expect(byId.has("l")).toBe(false);
    expect(layout.contentHeight).toBeCloseTo(16 + (title?.h ?? 0) + 8 + 48 + 16, 5);
  });

  test("an unknown widget type becomes a labelled placeholder, not an error", () => {
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: [{ id: "x", type: "FancyChart", children: [text("inner", "hidden")] }],
    };
    const layout = layoutScreen(root, { engine, theme });
    const x = layout.boxes.find((b) => b.id === "x");
    expect(x).toMatchObject({ kind: "placeholder", text: "FancyChart", h: 48 });
    expect(layout.boxes.some((b) => b.id === "inner")).toBe(false);
  });

  test("a row shares its width, so long text wraps", () => {
    const long = "word ".repeat(40).trim();
    const root: WidgetNode = { id: "row", type: "Row", children: [text("a", long), text("b", "b")] };
    const layout = layoutScreen(root, { engine, theme });
    const a = layout.boxes.find((b) => b.id === "a");
    expect(a?.w).toBeLessThanOrEqual((390 - 32 - 8) / 2);
    expect(a?.h).toBeGreaterThan(measure("word", theme.fontFamilies).h * 3);
  });

  test("an app bar slot adds the bar above the padded body", () => {
    const root: WidgetNode = {
      id: "s",
      type: "Scaffold",
      slots: { appBar: { id: "bar", type: "AppBar" }, body: text("t", "Hi") },
    };
    const layout = layoutScreen(root, { engine, theme, title: "Home" });
    expect(layout.boxes.find((b) => b.id === "appBar")).toMatchObject({
      kind: "box",
      text: "Home",
      y: 0,
      w: 390,
      h: 56,
    });
    expect(layout.boxes.find((b) => b.id === "t")?.y).toBe(56 + 16);
  });

  test("glyphs missing from the first family fall back to the next (mixed script)", () => {
    const arabic = "مرحبا";
    expect(measure(arabic, ["NotoSans", "NotoNaskhArabic"]).w).toBeCloseTo(measure(arabic, ["NotoNaskhArabic"]).w, 5);
    expect(measure(`Hello ${arabic}`, ["NotoSans", "NotoNaskhArabic"]).w).toBeGreaterThan(
      measure("Hello ", ["NotoSans"]).w,
    );
  });

  test("tall content reports its real height beyond the device [STU-056]", () => {
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: Array.from({ length: 40 }, (_, i) => text(`t${i}`, `Line ${i}`)),
    };
    const layout = layoutScreen(root, { engine, theme });
    const last = layout.boxes.find((b) => b.id === "t39");
    expect(layout.contentHeight).toBeCloseTo((last?.y ?? 0) + (last?.h ?? 0) + 16, 5);
    expect(layout.contentHeight).toBeGreaterThan(844);
  });

  test("a painted app bar measures an Arabic title in the theme's fallback face, on one line (PC-32) [STU-006]", () => {
    const title = "سلة التسوق";
    const root: WidgetNode = {
      id: "s",
      type: "Scaffold",
      slots: { appBar: { id: "bar", type: "AppBar", slots: { title: text("title", title) } } },
    };
    const painted = layoutScreen(root, {
      engine,
      theme,
      paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) },
      textDirection: TextDirection.rtl,
    });
    const box = painted.boxes.find((b) => b.id === "title");
    const alone = measure(title, theme.fontFamilies);
    expect(box?.w).toBeCloseTo((alone.w * 22) / 16, 0);
    expect(box?.h ?? 0).toBeLessThan(alone.h * 2);
  });

  test("a SliverAppBar with a title, actions and a flexible space draws, with its scroll view (#79)", () => {
    const icon = (id: string): WidgetNode => ({ id, type: "Icon", props: { icon: { name: "search" } } });
    const root: WidgetNode = {
      id: "s",
      type: "Scaffold",
      slots: {
        body: {
          id: "scroll",
          type: "CustomScrollView",
          slots: {
            slivers: [
              {
                id: "bar",
                type: "SliverAppBar",
                props: { pinned: true, expandedHeight: 200 },
                slots: {
                  title: text("title", "Apply Register"),
                  actions: [{ id: "act", type: "IconButton", slots: { icon: icon("ic") } }],
                  flexibleSpace: { id: "space", type: "Container", props: { color: "#4f46e5" } },
                },
              },
              { id: "box", type: "SliverToBoxAdapter", slots: { child: text("below", "Below") } },
            ],
          },
        },
      },
      // A list slot (`slivers`, `actions`) holds an array, which the node type does not spell out.
    } as unknown as WidgetNode;
    const painted = layoutScreen(root, { engine, theme, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } });
    // Before, the scene refused a SliverAppBar with more than one part and the whole scroll view was a placeholder.
    expect(painted.boxes.filter((b) => b.kind === "placeholder")).toEqual([]);
    expect(painted.boxes.find((b) => b.id === "title")).toBeDefined();
    const below = painted.boxes.find((b) => b.id === "below");
    // The text under the bar starts below its 200 px expanded height.
    expect(below?.y ?? 0).toBeGreaterThanOrEqual(200);
  });

  describe("a SliverAppBar's header is as high as the device's, its `bottom` included [STU-005]", () => {
    const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
    const tabs: WidgetNode = {
      id: "tabs",
      type: "TabBar",
      props: { tabs: [{ label: "Active" }, { label: "Past" }] },
    };
    const painted = (props: Record<string, unknown>, slots: Record<string, unknown>, top = 0) =>
      layoutScreen(
        {
          id: "s",
          type: "Scaffold",
          slots: {
            body: {
              id: "scroll",
              type: "CustomScrollView",
              slots: {
                slivers: [
                  { id: "bar", type: "SliverAppBar", props, slots: { title: text("title", "Passes"), ...slots } },
                  { id: "box", type: "SliverToBoxAdapter", slots: { child: text("below", "Below") } },
                ],
              },
            },
          },
          // A list slot (`slivers`) holds an array, which the node type does not spell out.
        } as unknown as WidgetNode,
        { engine, theme, paint, viewPadding: { left: 0, top, right: 0, bottom: 0 } },
      );
    const y = (of: ReturnType<typeof painted>, id: string) => of.boxes.find((b) => b.id === id)?.y;

    test("the tabs stand at the end of a header one toolbar taller, over a flexible space too (E-A-c3-01)", () => {
      // `SliverAppBar.build`: the toolbar's 56 and the bottom's, which the runtime's `preferredSizeSlot` makes 56.
      for (const slots of [
        { bottom: tabs },
        { bottom: tabs, flexibleSpace: { id: "space", type: "Container", props: { color: "#4f46e5" } } },
      ]) {
        const page = painted({ pinned: true }, slots);
        expect(page.unbuilt).toBeUndefined();
        expect(y(page, "below")).toBe(56 + 56);
        // `AppBar` puts the space between the toolbar and the bottom, so the 48 of the tabs end with the header.
        expect(y(page, "tabs")).toBe(56 + 56 - 48);
      }
    });

    test("an expanded height holds the bottom, a collapsed height is added to it", () => {
      expect(y(painted({ expandedHeight: 200 }, { bottom: tabs }), "below")).toBe(200);
      expect(y(painted({ collapsedHeight: 80 }, { bottom: tabs }), "below")).toBe(80 + 56);
      // Pinned and floating, the toolbar scrolls away over the bottom: only a given collapsed height counts.
      expect(y(painted({ pinned: true, floating: true }, { bottom: tabs }), "below")).toBe(56 + 56);
    });

    test("a primary bar's header is higher by the status bar, a bar that is not primary is not", () => {
      expect(y(painted({}, {}, 24), "below")).toBe(24 + 56);
      expect(y(painted({}, { bottom: tabs }, 24), "below")).toBe(24 + 56 + 56);
      expect(y(painted({ expandedHeight: 200 }, {}, 24), "below")).toBe(24 + 200);
      expect(y(painted({ primary: false }, {}, 24), "below")).toBe(56);
    });
  });

  describe("a value that is not evaluated yet leaves the widget at its default, not undrawn [ADR-0112] (row 520)", () => {
    const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
    const layoutOf = (root: WidgetNode) => layoutScreen(root, { engine, theme, paint });
    const expr = (src: string) => ({ $expr: src });
    /** A home page: a collapsing bar over a text and a grid of two tiles, its sizes as given. */
    const home = (expandedHeight: unknown, mainAxisExtent: unknown): WidgetNode =>
      ({
        id: "scroll",
        type: "CustomScrollView",
        slots: {
          slivers: [
            {
              id: "bar",
              type: "SliverAppBar",
              props: { pinned: true, expandedHeight },
              slots: { title: text("title", "Apply Register") },
            },
            { id: "box", type: "SliverToBoxAdapter", slots: { child: text("search", "Search") } },
            {
              id: "grid",
              type: "SliverGrid",
              props: { crossAxisCount: 2, mainAxisExtent },
              children: [text("one", "Education"), text("two", "Finance")],
            },
          ],
        },
        // A list slot (`slivers`) holds an array, which the node type does not spell out.
      }) as unknown as WidgetNode;
    const at = (root: WidgetNode, id: string) => layoutOf(root).boxes.find((b) => b.id === id);

    test("a sliver app bar and a grid sized by the device's text scale draw before the engine answers", () => {
      const pending = home(expr("120.0 + 80.0 * device.textScale"), expr("64.0 + 36.0 * device.textScale"));
      expect(layoutOf(pending).unbuilt).toBeUndefined();
      for (const id of ["title", "search", "one", "two"]) {
        expect(at(pending, id)?.text).toBeDefined();
      }
      // The bar is as high as its toolbar, as a SliverAppBar without an expandedHeight is; answered, it is 200.
      expect(at(pending, "search")?.y).toBe(at(home(undefined, undefined), "search")?.y ?? -1);
      const answered = home(200, 100);
      expect((at(answered, "search")?.y ?? 0) - (at(pending, "search")?.y ?? 0)).toBe(200 - 56);
    });

    test("so do a grid view, an animated opacity and an alignment", () => {
      const grid: WidgetNode = {
        id: "grid",
        type: "GridView",
        props: { crossAxisCount: 2, mainAxisExtent: expr("112.0 * max(1.0, device.textScale)") },
        children: [text("one", "Education")],
      };
      const faded: WidgetNode = {
        id: "faded",
        type: "AnimatedOpacity",
        props: { opacity: expr("data.status.value.open ? 1.0 : 0.6"), duration: 200 },
        slots: { child: text("status", "Open") },
      };
      const placed: WidgetNode = {
        id: "stack",
        type: "Stack",
        children: [
          {
            id: "runner",
            type: "AnimatedAlign",
            props: { alignment: { start: expr("plugin.distance / 42.2 * 2.0 - 1.0"), y: 0 }, duration: 200 },
            slots: { child: text("distance", "10k") },
          },
        ],
      };
      for (const [root, id] of [
        [grid, "one"],
        [faded, "status"],
        [placed, "distance"],
      ] as const) {
        expect(layoutOf(root).unbuilt).toBeUndefined();
        expect(at(root, id)?.text).toBeDefined();
      }
    });

    test.each(["GridView", "SliverGrid"])(
      "a %s whose columns are an expression is drawn in two until answered",
      (type) => {
        const root = (props: Record<string, unknown>, responsive?: unknown): WidgetNode => {
          const grid = { id: "grid", type, props, responsive, children: [text("one", "A"), text("two", "B")] };
          return (type === "GridView"
            ? grid
            : { id: "scroll", type: "CustomScrollView", slots: { slivers: [grid] } }) as unknown as WidgetNode;
        };
        const second = (node: WidgetNode) => {
          const page = layoutOf(node);
          expect(page.unbuilt).toBeUndefined();
          const box = page.boxes.find((b) => b.id === "two");
          return { x: box?.x, y: box?.y };
        };
        const two = second(root({ crossAxisCount: 2 }));
        const extent = expr("96.0 * device.textScale");
        expect(second(root({ maxCrossAxisExtent: extent }))).toEqual(two);
        expect(second(root({ crossAxisCount: expr("app.columns") }))).toEqual(two);
        // The same from a `responsive` layer, at a width it applies to.
        const wide = layoutScreen(root({}, { medium: { maxCrossAxisExtent: extent } }), {
          engine,
          theme: { ...theme, width: 700 },
          paint,
        });
        expect(wide.unbuilt).toBeUndefined();
        // Answered, the answer's own columns are drawn.
        expect(second(root({ maxCrossAxisExtent: 96 }))).not.toEqual(two);
        // A column count that is known stands while the width is not.
        expect(second(root({ crossAxisCount: 3, maxCrossAxisExtent: extent }))).toEqual(
          second(root({ crossAxisCount: 3 })),
        );
        // A grid that states neither is still refused and named.
        expect(layoutOf(root({ crossAxisCount: null })).unbuilt).toBeDefined();
        expect(layoutOf(root({})).unbuilt).toBeDefined();
      },
    );

    test("a button's label without its words yet takes no room for them", () => {
      const button: WidgetNode = {
        id: "go",
        type: "FilledButton",
        slots: { child: text("l", expr("string(app.unreadCount)") as never) },
      };
      // It was measured as the words "[object Object]".
      expect(at(button, "l")).toMatchObject({ text: "", w: 0 });
    });

    test("a literal the widget cannot take is still refused by name", () => {
      const [refused] = layoutOf(home("tall", 100)).unbuilt ?? [];
      expect(refused?.reason).toBe('expandedHeight: expected a number or "infinity", got "tall"');
    });
  });

  test("list tiles draw their checkbox, switch and radio, and close and back buttons their glyph (#69, #70)", () => {
    const tile = (id: string, type: string, props: Record<string, unknown>): WidgetNode => ({
      id,
      type,
      props: { onChanged: { steps: [] }, ...props },
      slots: { title: text(`${id}t`, id) },
    });
    const root = {
      id: "col",
      type: "Column",
      children: [
        tile("check", "CheckboxListTile", { value: true }),
        tile("toggle", "SwitchListTile", { value: false }),
        tile("radio", "RadioListTile", { value: 1, groupValue: 1 }),
        { id: "close", type: "CloseButton", props: {} },
        { id: "back", type: "BackButton", props: {} },
      ],
    } as unknown as WidgetNode;
    const painted = layoutScreen(root, { engine, theme, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } });
    const paintOf = (id: string) => painted.boxes.find((b) => b.id === id)?.paint;
    const controlBox = (id: string) => painted.boxes.find((b) => b.id === `${id}#control`);
    for (const id of ["check", "toggle", "radio"]) {
      const box = controlBox(id);
      expect(box).toBeDefined();
      // The box is a part the tile draws in, not a widget of its own: no placeholder is drawn for it.
      expect(box?.kind).not.toBe("placeholder");
      expect(paintOf(id)?.role).toBe("paint");
      // Each control is drawn inside the box the tile keeps for it.
      for (const b of paintOf(id)?.boxes ?? []) {
        expect(b.x).toBeGreaterThanOrEqual(box?.x ?? Number.NaN);
        expect(b.x + b.w).toBeLessThanOrEqual((box?.x ?? 0) + (box?.w ?? 0));
      }
    }
    // A checked checkbox: its filled box and its tick; a selected radio: its ring and its dot; a switch: track and thumb.
    expect(paintOf("check")?.boxes).toHaveLength(1);
    expect(paintOf("check")?.glyphs?.map((g) => g.name)).toEqual(["check"]);
    expect(paintOf("radio")?.boxes).toHaveLength(2);
    expect(paintOf("toggle")?.boxes.length).toBeGreaterThanOrEqual(2);
    // The radio leads its tile; the checkbox and the switch trail theirs.
    expect(controlBox("radio")?.x ?? 0).toBeLessThan(painted.boxes.find((b) => b.id === "radiot")?.x ?? 0);
    expect(controlBox("check")?.x ?? 0).toBeGreaterThan(painted.boxes.find((b) => b.id === "checkt")?.x ?? 0);
    for (const [id, glyph] of [
      ["close", "close"],
      ["back", "arrow_back"],
    ] as const) {
      expect(painted.boxes.find((b) => b.id === id)?.kind).not.toBe("placeholder");
      expect(paintOf(id)?.role).toBe("paint");
      expect(paintOf(id)?.icon).toMatchObject({ name: glyph, size: 24 });
    }
  });

  test("a Match shows the branch its value names, else otherwise, else its first branch — from its branches slot (#128)", () => {
    const match = (value: unknown, otherwise: boolean): WidgetNode =>
      ({
        id: "m",
        type: "Match",
        props: { cases: ["a", "b"], value },
        slots: {
          branches: [text("ba", "Branch A"), text("bb", "Branch B")],
          ...(otherwise ? { otherwise: text("bo", "Otherwise") } : {}),
        },
      }) as unknown as WidgetNode;
    const shown = (root: WidgetNode) =>
      layoutScreen(root, { engine, theme })
        .boxes.filter((b) => b.kind === "text")
        .map((b) => b.text);
    expect(shown(match("b", true))).toEqual(["Branch B"]);
    // A value the canvas cannot know (an expression) shows otherwise, as the device does for no match.
    expect(shown(match({ $expr: "params.slug" }, true))).toEqual(["Otherwise"]);
    expect(shown(match({ $expr: "params.slug" }, false))).toEqual(["Branch A"]);
  });

  test("a Variant shows the arm the canvas drew into its child slot, else its control (build log row 304)", () => {
    const control = text("c", "Welcome");
    const wide = text("w", "Welcome back");
    const shown = (root: WidgetNode) =>
      layoutScreen(root, { engine, theme })
        .boxes.filter((b) => b.kind === "text")
        .map((b) => b.text);
    const raw = { id: "v", type: "Variant", experiment: "hero", control, variants: { wide } } as unknown as WidgetNode;
    expect(shown(raw)).toEqual(["Welcome"]);
    expect(shown({ id: "v", type: "Variant", slots: { child: wide } })).toEqual(["Welcome back"]);
    expect(layoutScreen(raw, { engine, theme }).boxes.some((b) => b.kind === "placeholder")).toBe(false);
  });

  test("an empty AmountInput shows its label where the amount goes, and no currency or stand-in text (#122)", () => {
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: [{ id: "amt", type: "AmountInput", props: { label: "Amount", currency: "EUR" } }],
    };
    const painted = layoutScreen(root, { engine, theme, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } });
    const texts = painted.boxes.filter((b) => b.id.startsWith("amt#") && b.kind === "text").map((b) => b.text);
    expect(texts).toEqual(["Amount"]);
  });

  test("money draws from a literal and from a money value's JSON form, a bound expression's design-time value (row 138)", () => {
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: [
        { id: "lit", type: "MoneyText", props: { value: { $expr: 'money("1234.5", "EUR")' } } },
        { id: "val", type: "MoneyText", props: { value: { amount: "0", currency: "EUR" } } },
        { id: "num", type: "MoneyText", props: { value: { amount: 12, currency: "USD" } } },
        { id: "bad", type: "MoneyText", props: { value: { amount: "1e9", currency: "EUR" } } },
      ],
    };
    const painted = layoutScreen(root, { engine, theme, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } });
    const textOf = (id: string) =>
      painted.boxes
        .filter((b) => b.id.startsWith(`${id}#`) && b.kind === "text")
        .map((b) => b.text)
        .join("");
    expect(["lit", "val", "num", "bad"].map(textOf)).toEqual(["€1,234.50", "€0.00", "$12.00", ""]);
  });

  test("a TermsViewer shows its terms from the top, as far as whole paragraphs fit, above its hint and button (#124)", () => {
    const source = Array.from({ length: 40 }, (_, i) => `Clause ${i + 1}: the holder agrees to the terms.`).join(
      "\n\n",
    );
    const viewer = (src: string): WidgetNode => ({
      id: "tv",
      type: "TermsViewer",
      props: { source: src, version: "1", acceptLabel: "Accept", scrollHint: "Scroll to the end" },
    });
    const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
    const parts = (src: string) =>
      layoutScreen(viewer(src), { engine, theme, paint }).boxes.filter(
        (b) => b.id.startsWith("tv#p") && b.kind === "text",
      );
    const drawn = parts(source);
    const texts = drawn.map((b) => b.text ?? "");
    expect(texts[0]).toBe("Clause 1: the holder agrees to the terms.");
    const clauses = texts.filter((t) => t.startsWith("Clause"));
    // Some clauses, not all forty: the rest are past the area.
    expect(clauses.length).toBeGreaterThan(1);
    expect(clauses.length).toBeLessThan(40);
    const hint = drawn.find((b) => b.text === "Scroll to the end");
    expect(hint).toBeDefined();
    for (const c of drawn.filter((b) => b.text?.startsWith("Clause"))) {
      expect(c.y + c.h).toBeLessThanOrEqual((hint?.y ?? 0) + 0.5);
    }
    // The hint and the button stand where they stood with no terms.
    const empty = parts("");
    expect(empty.find((b) => b.text === "Scroll to the end")?.y).toBeCloseTo(hint?.y ?? Number.NaN, 5);
  });

  test("a SegmentedButton draws its segments, the selected one filled with a check, not a placeholder (#127)", () => {
    const root: WidgetNode = {
      id: "seg",
      type: "SegmentedButton",
      props: {
        segments: [
          { value: "d", label: "Day" },
          { value: "w", label: "Week" },
          { value: "m", label: "Month" },
        ],
        selected: ["w"],
      },
    };
    const scheme = colorSchemeFromSeed(0xff6750a4, false);
    const box = layoutScreen(root, { engine, theme, paint: { scheme } }).boxes.find((b) => b.id === "seg");
    expect(box?.kind).not.toBe("placeholder");
    expect(box?.paint?.role).toBe("paint");
    expect(box?.paint?.texts?.map((t) => t.text)).toEqual(["Day", "Week", "Month"]);
    expect(box?.paint?.glyphs?.map((g) => g.name)).toEqual(["check"]);
    // The selected segment is the middle third, filled; the track is outlined, 40 high in the 48 of the tap target.
    const fill = box?.paint?.boxes.find((b) => b.fill === argbToRgba(scheme.secondaryContainer));
    expect(fill?.x).toBeCloseTo((box?.x ?? 0) + (box?.w ?? 0) / 3, 5);
    const track = box?.paint?.boxes.at(-1);
    expect(track?.h).toBe(40);
    expect(track?.border).toBeDefined();
  });

  test("a Stepper draws its steps: numbered, checked or in error, joined by lines, its titles beside (row 123)", () => {
    const root: WidgetNode = {
      id: "st",
      type: "Stepper",
      props: {
        currentStep: 1,
        steps: [
          { title: "About you", state: "complete", isActive: true },
          { title: "Your education", subtitle: "Two schools", state: "indexed", isActive: true },
          { title: "Your essay", state: "error", isActive: true },
        ],
      },
    };
    const scheme = colorSchemeFromSeed(0xff6750a4, false);
    const box = layoutScreen(root, { engine, theme, paint: { scheme } }).boxes.find((b) => b.id === "st");
    expect(box?.kind).not.toBe("placeholder");
    expect(box?.paint?.texts?.map((t) => t.text)).toEqual([
      "About you",
      "2",
      "Your education",
      "Two schools",
      "Your essay",
    ]);
    expect(box?.paint?.glyphs?.map((g) => g.name)).toEqual(["check", "warning"]);
    const x = box?.x ?? 0;
    const y = box?.y ?? 0;
    // Circles 24 across, 24 from the start, centred in 72-high headers; the current step's 88 of content follow it.
    const circles = box?.paint?.boxes.filter((b) => b.w === 24) ?? [];
    expect(circles.map((c) => [c.x - x, c.y - y])).toEqual([
      [24, 24],
      [24, 96],
    ]);
    expect(box?.paint?.glyphs?.[1]).toMatchObject({ x: x + 24, y: y + 72 + 72 + 88 + 24, color: 0xf44336ff });
    // A title stands 60 from the start; a step in error has its title in red.
    expect(box?.paint?.texts?.[0]?.x).toBe(x + 60);
    expect(box?.paint?.texts?.at(-1)?.color).toBe(0xf44336ff);
    // Lines join the circles: below the first, above and below the second (and down its content), above the last.
    expect(box?.paint?.boxes.filter((b) => b.w === 1).length).toBe(5);
  });

  test("a widget the scene cannot build is named, with why, instead of failing in silence (#80)", () => {
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: [
        // A chip needs its label: the scene refuses one without, and the canvas draws its placeholder.
        { id: "chip", type: "Chip", props: {} },
        { id: "fine", type: "Chip", slots: { label: text("finet", "Label") } },
      ],
    };
    const painted = layoutScreen(root, { engine, theme, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } });
    expect(painted.unbuilt?.map((u) => [u.id, u.type])).toEqual([["chip", "Chip"]]);
    expect(painted.unbuilt?.[0]?.reason).toContain("label");
    expect(layoutScreen({ id: "ok", type: "Column", children: [] }, { engine, theme }).unbuilt).toBeUndefined();
  });

  test("flexible children under an unbounded height name their column, which a debug device cannot lay out (build log row 391)", () => {
    const card = (id: string) => ({ id, type: "Text", props: { data: id } });
    const root: WidgetNode = {
      id: "scroll",
      type: "SingleChildScrollView",
      slots: {
        child: {
          id: "plans",
          type: "Column",
          children: [
            { id: "f1", type: "Flexible", props: { fit: "tight" }, slots: { child: card("basic") } },
            { id: "f2", type: "Flexible", props: { fit: "tight" }, slots: { child: card("plus") } },
          ],
        },
      },
    };
    const painted = layoutScreen(root, { engine, theme, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } });
    expect(painted.unbuilt).toEqual([
      { id: "plans", type: "Column", reason: "flexible children under an unbounded main axis", failsInDebug: true },
    ]);
    // The canvas still draws them, as a release build does.
    expect(painted.boxes.some((b) => b.id === "basic" && b.h > 0)).toBe(true);
  });

  describe("an app bar with a bottom is laid out at the height its scaffold gives it (build log row 455)", () => {
    const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
    const viewPadding = { top: 24, right: 0, bottom: 0, left: 0 };
    const page = (bottom: WidgetNode): WidgetNode => ({
      id: "s",
      type: "Scaffold",
      slots: {
        appBar: { id: "bar", type: "AppBar", slots: { title: text("title", "Passes"), bottom } },
        body: text("t", "Body"),
      },
    });
    const tabs: WidgetNode = {
      id: "tabs",
      type: "TabBar",
      props: { tabs: [{ label: "Active" }, { label: "Past" }, { label: "All" }] },
    };
    const search: WidgetNode = {
      id: "pad",
      type: "Padding",
      props: { padding: { bottom: 8, start: 16, end: 16 } },
      slots: { child: { id: "search", type: "SearchAnchor", props: { hintText: "Search" } } },
    };

    test.each([
      ["a TabBar", tabs],
      ["a Padding › SearchAnchor", search],
    ])("%s as its bottom is not flagged as flexible children under an unbounded height [STU-005]", (_, bottom) => {
      const painted = layoutScreen(page(bottom), { engine, theme, paint, viewPadding });
      expect(painted.unbuilt).toBeUndefined();
      // Flutter's Scaffold gives its app bar at most its preferred height and the status bar: the toolbar's 56 and the
      // bottom's, which the runtime makes 56 for a widget that is not a PreferredSizeWidget (its PreferredSize slot).
      const bar = painted.boxes.find((b) => b.id === "bar");
      expect(bar?.h).toBe(24 + 56 + 56);
      expect(painted.boxes.find((b) => b.id === "t")?.y).toBeGreaterThanOrEqual(24 + 56 + 56);
    });

    test("a CupertinoNavigationBar as the app bar keeps its content below the status bar [STU-005]", () => {
      const nav: WidgetNode = {
        id: "s",
        type: "Scaffold",
        slots: {
          appBar: { id: "bar", type: "CupertinoNavigationBar", slots: { middle: text("title", "Old Town") } },
          body: text("t", "Body"),
        },
      };
      const painted = layoutScreen(nav, { engine, theme, paint, viewPadding });
      const box = (id: string) => painted.boxes.find((b) => b.id === id);
      expect(box("bar")?.h).toBe(24 + 44);
      expect(box("title")?.y).toBeGreaterThanOrEqual(24);
      expect(box("t")?.y).toBeGreaterThanOrEqual(24 + 44);
    });

    test("a bottom that is itself a Column with an Expanded child is still named: the bar's column lays it out at any height [STU-005]", () => {
      const column: WidgetNode = {
        id: "col",
        type: "Column",
        children: [{ id: "grow", type: "Expanded", slots: { child: text("in", "Inside") } }],
      };
      const painted = layoutScreen(page(column), { engine, theme, paint, viewPadding });
      expect(painted.unbuilt).toEqual([
        { id: "col", type: "Column", reason: "flexible children under an unbounded main axis", failsInDebug: true },
      ]);
    });
  });

  describe("a Row or Column that overflows its box is named, with the side it is cut at and by how much (build log row 423)", () => {
    const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
    const sized = (id: string, props: Record<string, number>): WidgetNode => ({ id, type: "SizedBox", props });
    // The screen holds its root at its own size: the box under test sits in a column that lets it keep its size.
    const top = (child: WidgetNode): WidgetNode => ({ id: "top", type: "Column", children: [child] });
    const column = (n: number): WidgetNode =>
      top({
        id: "box",
        type: "SizedBox",
        props: { height: 200 },
        slots: {
          child: {
            id: "col",
            type: "Column",
            children: Array.from({ length: n }, (_, i) => sized(`c${i}`, { height: 100 })),
          },
        },
      });

    test("a Column of fixed-height children in a box shorter than them is cut at the bottom by the rest", () => {
      expect(layoutScreen(column(3), { engine, theme, paint }).flexOverflows).toEqual([
        { id: "col", type: "Column", side: "bottom", pixels: 100 },
      ]);
      expect(layoutScreen(column(5), { engine, theme, paint }).flexOverflows).toEqual([
        { id: "col", type: "Column", side: "bottom", pixels: 300 },
      ]);
    });

    test("laid out for its findings only, a screen reports the same cuts without placing a box (build log row 453)", () => {
      const full = layoutScreen(column(3), { engine, theme, paint });
      const only = layoutScreen(column(3), { engine, theme, paint, findingsOnly: true });
      expect(only.flexOverflows).toEqual(full.flexOverflows);
      expect(full.boxes.length).toBeGreaterThan(0);
      expect(only.boxes).toEqual([]);
    });

    test("a Row is cut at the right, in a right-to-left page as well, as Flutter reports it; pixels are whole", () => {
      const row = top({
        id: "strip",
        type: "SizedBox",
        props: { width: 300 },
        slots: {
          child: { id: "row", type: "Row", children: ["a", "b"].map((id) => sized(id, { width: 200.4, height: 10 })) },
        },
      });
      const found = { id: "row", type: "Row", side: "right" as const, pixels: 101 };
      expect(layoutScreen(row, { engine, theme, paint }).flexOverflows).toEqual([found]);
      expect(layoutScreen(row, { engine, theme, paint, textDirection: TextDirection.rtl }).flexOverflows).toEqual([
        found,
      ]);
    });

    test("a nested Column is measured against its own box, inside its parent's padding", () => {
      // The Column has 80 of the box's 100 inside a padding of 10: its 120-high child is 40 too many.
      const root = top({
        id: "box",
        type: "SizedBox",
        props: { height: 100 },
        slots: {
          child: {
            id: "pad",
            type: "Padding",
            props: { padding: { all: 10 } },
            slots: { child: { id: "col", type: "Column", children: [sized("a", { height: 120 })] } },
          },
        },
      });
      expect(layoutScreen(root, { engine, theme, paint }).flexOverflows?.map((f) => [f.id, f.pixels])).toEqual([
        ["col", 40],
      ]);
    });

    test("a Column that fits, or overflows by less than Flutter's tolerance, reports nothing", () => {
      expect(layoutScreen(column(2), { engine, theme, paint }).flexOverflows).toBeUndefined();
      const edge = top({
        id: "box",
        type: "SizedBox",
        props: { height: 100 },
        slots: { child: { id: "col", type: "Column", children: [sized("a", { height: 100 + 1e-12 })] } },
      });
      expect(layoutScreen(edge, { engine, theme, paint }).flexOverflows).toBeUndefined();
    });

    test("the page's own scroll view still grows the screen and is no overflow [STU-056]", () => {
      const page: WidgetNode = {
        id: "scaffold",
        type: "Scaffold",
        slots: {
          body: {
            id: "scroll",
            type: "SingleChildScrollView",
            slots: {
              child: {
                id: "long",
                type: "Column",
                children: Array.from({ length: 12 }, (_, i) => sized(`l${i}`, { height: 100 })),
              },
            },
          },
        },
      };
      const laid = layoutScreen(page, { engine, theme, paint, deviceHeight: 800 });
      expect(laid.frameHeight).toBeGreaterThan(800);
      expect(laid.flexOverflows).toBeUndefined();
    });

    test("a Column in a scroll view held to a lower height scrolls there, as on the device: laid out whole, not cut (build log row 488)", () => {
      // Flutter's SingleChildScrollView gives its child no height limit, wherever it stands: an Expanded, a dialog, a
      // box. Laid out as a padding, it squeezed the Column into its box, and the range check reported a cut.
      const root = top({
        id: "box",
        type: "SizedBox",
        props: { height: 200 },
        slots: {
          child: {
            id: "scroll",
            type: "SingleChildScrollView",
            props: { padding: { all: 8 } },
            slots: {
              child: { id: "col", type: "Column", children: [0, 1, 2].map((i) => sized(`c${i}`, { height: 100 })) },
            },
          },
        },
      });
      const laid = layoutScreen(root, { engine, theme, paint });
      expect(laid.flexOverflows).toBeUndefined();
      const box = (id: string) => laid.boxes.find((b) => b.id === id);
      expect(box("scroll")?.h).toBe(200);
      expect(box("col")?.h).toBe(300);
      expect(box("col")?.y).toBe((box("scroll")?.y ?? 0) + 8);
    });

    test("a page body that does not scroll and is taller than the device is cut at the bottom, as on the device", () => {
      const page: WidgetNode = {
        id: "scaffold",
        type: "Scaffold",
        slots: {
          body: {
            id: "body",
            type: "Column",
            children: Array.from({ length: 12 }, (_, i) => sized(`l${i}`, { height: 100 })),
          },
        },
      };
      const laid = layoutScreen(page, { engine, theme, paint, deviceHeight: 800 });
      expect(laid.frameHeight).toBe(800);
      expect(laid.flexOverflows).toEqual([{ id: "body", type: "Column", side: "bottom", pixels: 400 }]);
    });
  });

  test("a scroll view that runs across lays its content out whole, from its start edge (#92)", () => {
    const strip: WidgetNode = {
      id: "sv",
      type: "SingleChildScrollView",
      props: { scrollDirection: "horizontal" },
      slots: {
        child: {
          id: "row",
          type: "Row",
          children: ["a", "b", "c"].map((id) => ({ id, type: "SizedBox", props: { width: 200, height: 50 } })),
        },
      },
    };
    const boxes = (textDirection: TextDirection) => {
      const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
      const layout = layoutScreen(strip, { engine, theme, paint, textDirection });
      return (id: string) => layout.boxes.find((b) => b.id === id);
    };
    const ltr = boxes(TextDirection.ltr);
    // The row is as wide as its three boxes, wider than the screen; the scroll view keeps the screen's width.
    expect(ltr("row")?.w).toBe(600);
    expect(ltr("sv")?.w).toBeLessThanOrEqual(390);
    expect(ltr("a")?.x).toBe(ltr("sv")?.x ?? Number.NaN);
    expect(ltr("b")?.x).toBe((ltr("a")?.x ?? 0) + 200);
    // Right to left, the first box is at the scroll view's right edge, the others to its left.
    const rtl = boxes(TextDirection.rtl);
    const edge = (rtl("sv")?.x ?? 0) + (rtl("sv")?.w ?? 0);
    expect((rtl("a")?.x ?? 0) + 200).toBeCloseTo(edge, 5);
    expect(rtl("b")?.x).toBeCloseTo((rtl("a")?.x ?? 0) - 200, 5);
  });

  test("a PositionedDirectional places its child by its start edge, the left in English and the right in Arabic (#148)", () => {
    const stack: WidgetNode = {
      id: "frame",
      type: "SizedBox",
      props: { height: 100 },
      slots: {
        child: {
          id: "stack",
          type: "Stack",
          children: [
            {
              id: "pin",
              type: "PositionedDirectional",
              props: { start: 10, top: 5 },
              slots: { child: { id: "badge", type: "SizedBox", props: { width: 40, height: 20 } } },
            },
          ],
        },
      },
    };
    const boxes = (textDirection: TextDirection) => {
      const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
      const layout = layoutScreen(stack, { engine, theme, paint, textDirection });
      return (id: string) => layout.boxes.find((b) => b.id === id);
    };
    const ltr = boxes(TextDirection.ltr);
    expect(ltr("badge")?.x).toBeCloseTo((ltr("stack")?.x ?? 0) + 10, 5);
    expect(ltr("badge")?.y).toBeCloseTo((ltr("stack")?.y ?? 0) + 5, 5);
    const rtl = boxes(TextDirection.rtl);
    const end = (rtl("stack")?.x ?? 0) + (rtl("stack")?.w ?? 0);
    expect((rtl("badge")?.x ?? 0) + 40).toBeCloseTo(end - 10, 5);
  });

  test("sizes Material buttons, the FAB and list tiles as Flutter does (S4.3)", () => {
    const button = (id: string, type: string, props: Record<string, unknown>): WidgetNode => ({
      id,
      type,
      props: { data: undefined, ...props },
      slots: { child: text(`${id}t`, "Save") },
    });
    const tile = (id: string, props: Record<string, unknown>, parts: readonly string[]): WidgetNode => ({
      id,
      type: "ListTile",
      props,
      slots: Object.fromEntries(parts.map((p) => [p, text(`${id}${p}`, p)])),
    });
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: [
        button("padded", "TextButton", {}),
        button("wrap", "OutlinedButton", { tapTargetSize: "shrinkWrap" }),
        button("compact", "ElevatedButton", { density: "compact", tapTargetSize: "shrinkWrap" }),
        button("tonal", "FilledTonalButton", {}),
        button("icon", "IconButton", { tapTargetSize: "shrinkWrap" }),
        { id: "fab", type: "FloatingActionButton", props: {}, slots: { child: text("fabt", "+") } },
        { id: "small", type: "FloatingActionButton", props: { kind: "small" } },
        { id: "unknown", type: "FloatingActionButton", props: { kind: "huge" } },
        { id: "chip", type: "Chip", slots: { label: text("chipt", "Label") } },
        { id: "field", type: "TextField", props: { border: "outline", labelText: "Name" } },
        { id: "helped", type: "TextField", props: { helperText: "Help" } },
        tile("one", {}, ["title"]),
        tile("two", {}, ["title", "subtitle"]),
        tile("lead", { dense: true }, ["title", "leading", "trailing"]),
        tile("three", { isThreeLine: true, density: "compact" }, ["title", "subtitle"]),
        { id: "bare", type: "ListTile", props: {} },
      ],
    };
    const byId = new Map(layoutScreen(root, { engine, theme }).boxes.map((b) => [b.id, b]));
    expect(byId.get("padded")?.h).toBe(48);
    expect(byId.get("wrap")?.h).toBe(40);
    expect(byId.get("compact")?.h).toBe(32);
    expect(byId.get("tonal")?.h).toBe(48);
    expect(byId.get("icon")).toMatchObject({ w: 40, h: 40 });
    expect(byId.get("fab")).toMatchObject({ w: 56, h: 56 });
    expect(byId.get("small")).toMatchObject({ w: 48, h: 48 });
    expect(byId.get("unknown")).toMatchObject({ w: 56, h: 56 });
    expect(byId.get("chip")?.h).toBe(48);
    expect(byId.get("field")?.h).toBe(56);
    expect(byId.get("helped")?.h).toBeGreaterThan(56);
    expect(byId.get("one")?.h).toBe(56);
    expect(byId.get("two")?.h).toBe(72);
    expect(byId.get("lead")?.h).toBe(48);
    // Short lines cannot keep the three-line spec position, so the tile hugs 8 + title + subtitle + 8 ("compat mode").
    expect(byId.get("three")?.h).toBe(60);
    expect(byId.get("bare")?.h).toBe(56);
  });
});

describe("Cupertino widgets in a screen ([STU-005], S4.4)", () => {
  const node = (id: string, type: string, extra: Partial<WidgetNode> = {}): WidgetNode => ({ id, type, ...extra });
  const col = (...children: WidgetNode[]): WidgetNode => ({ id: "col", type: "Column", children });

  test("controls take Flutter's sizes and a button keeps its 44-pt tap target", () => {
    const layout = layoutScreen(
      col(
        node("button", "CupertinoButton", { children: [text("b", "Go")] }),
        node("small", "CupertinoButton", { props: { data: { sizeStyle: "small" } }, children: [text("s", "")] }),
        node("switch", "CupertinoSwitch"),
        node("slider", "CupertinoSlider"),
        node("field", "CupertinoTextField", { props: { data: { placeholder: "Search" } } }),
      ),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    expect(byId.get("button")?.h).toBeCloseTo(32 + measure("Go", theme.fontFamilies).h, 5);
    expect(byId.get("small")?.h).toBeGreaterThanOrEqual(28);
    expect(byId.get("switch")).toMatchObject({ w: 59, h: 39 });
    expect(byId.get("slider")).toMatchObject({ w: 176, h: 44 });
    expect(byId.get("field")?.h).toBeGreaterThan(14);
    expect(byId.get("field")?.w).toBe(theme.width - 2 * theme.pagePadding);
  });

  test("bars, tiles and segmented controls span the available width", () => {
    const layout = layoutScreen(
      col(
        node("nav", "CupertinoNavigationBar", {
          props: { data: { title: "Title", leading: "Back", trailing: "Edit" } },
        }),
        node("tabs", "CupertinoTabBar", { children: [text("a", "Home"), text("b", "Search")] }),
        node("tile", "CupertinoListTile", { children: [text("t", "Wi-Fi")] }),
        node("seg", "CupertinoSegmentedControl", { children: [text("x", "Day"), text("y", "Week")] }),
        node("bare", "CupertinoNavigationBar"),
      ),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    const width = theme.width - 2 * theme.pagePadding;
    expect(byId.get("nav")).toMatchObject({ w: width, h: 44, text: "Title" });
    expect(byId.get("tabs")).toMatchObject({ w: width, h: 50 });
    expect(byId.get("tile")).toMatchObject({ w: width, h: 44, text: "Wi-Fi" });
    expect(byId.get("seg")?.h).toBe(28);
    expect(byId.get("bare")?.h).toBe(44);
  });

  test("a picker is a 216-pt wheel across the available width", () => {
    const layout = layoutScreen(
      col(node("picker", "CupertinoPicker", { children: [text("a", "One"), text("b", "Two")] })),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    expect(byId.get("picker")).toMatchObject({ w: theme.width - 2 * theme.pagePadding, h: 216 });
  });

  test("a date picker is a 216-pt row of wheels across the available width in each mode", () => {
    const layout = layoutScreen(
      col(
        node("time", "CupertinoDatePicker", { props: { data: { mode: "time" } } }),
        node("date", "CupertinoDatePicker", { props: { data: { mode: "date" } } }),
        node("both", "CupertinoDatePicker"),
      ),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    for (const id of ["time", "date", "both"]) {
      expect(byId.get(id)).toMatchObject({ w: theme.width - 2 * theme.pagePadding, h: 216 });
    }
  });

  test("a closed context menu is its child, and an action is a 43-pt row", () => {
    const layout = layoutScreen(
      col(
        node("menu", "CupertinoContextMenu", { children: [text("preview", "Preview")] }),
        node("action", "CupertinoContextMenuAction", { children: [text("label", "Share")] }),
      ),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    expect(byId.get("menu")).toMatchObject({ h: byId.get("preview")?.h ?? -1 });
    expect(byId.get("action")).toMatchObject({ w: theme.width - 2 * theme.pagePadding, h: 43 });
  });

  test("a sliding segmented control is as tall as its content and spans the available width", () => {
    const layout = layoutScreen(
      col(node("sliding", "CupertinoSlidingSegmentedControl", { children: [text("x", "Day"), text("y", "Week")] })),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    expect(byId.get("sliding")?.w).toBe(theme.width - 2 * theme.pagePadding);
    expect(byId.get("sliding")?.h).toBeGreaterThanOrEqual(32);
  });

  test("[STU-005] a sliding segmented control takes a padding by reading direction, as the inspector writes it", () => {
    const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
    const left = (textDirection: TextDirection, padding: unknown): number => {
      const day = node("x", "Text", { props: { data: "Day" } });
      const sliding = node("sliding", "CupertinoSlidingSegmentedControl", { props: { padding }, children: [day] });
      const layout = layoutScreen(col(sliding), { engine, theme, textDirection, paint });
      const box = (id: string) => layout.boxes.find((b) => b.id === id)?.x ?? Number.NaN;
      return box("x") - box("sliding");
    };
    const plain = { start: 3, end: 3 };
    const wide = { start: 23, end: 3 };
    expect(left(TextDirection.ltr, wide) - left(TextDirection.ltr, plain)).toBeCloseTo(20, 3);
    expect(left(TextDirection.rtl, wide) - left(TextDirection.rtl, plain)).toBeCloseTo(0, 3);
  });

  test("a sliver navigation bar is shown expanded: toolbar and large title", () => {
    const layout = layoutScreen(
      col(node("large", "CupertinoSliverNavigationBar", { props: { data: { title: "Settings" } } })),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    expect(byId.get("large")).toMatchObject({ w: theme.width - 2 * theme.pagePadding, h: 96, text: "Settings" });
  });

  test("an alert dialog fills the width with its actions side by side, and stacks three", () => {
    const action = (id: string, label: string): WidgetNode =>
      node(id, "CupertinoDialogAction", { children: [text(`${id}-t`, label)] });
    const layout = layoutScreen(
      col(
        node("two", "CupertinoAlertDialog", {
          props: { data: { title: "Allow?", content: "Location helps." } },
          children: [action("no", "No"), action("yes", "Yes")],
        }),
        node("three", "CupertinoAlertDialog", {
          props: { data: { title: "Delete" } },
          children: [action("a", "Delete"), action("b", "Keep"), action("c", "Cancel")],
        }),
      ),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    expect(byId.get("two")?.w).toBe(theme.width - 2 * theme.pagePadding);
    expect(byId.get("two")?.h).toBeGreaterThan(67.8);
    // Two short actions share one row (45 pt); three stack into 3 x 45 pt and two rules.
    expect(byId.get("three")?.h).toBeGreaterThan(3 * 45 + 2 * 0.3);
  });

  test("an alert dialog centres its title and content text as CupertinoAlertDialog does", () => {
    const made: { text: string; paragraph: RenderParagraph }[] = [];
    const ctx = {
      engine,
      theme,
      build: () => {
        throw new Error("unexpected child build");
      },
      available: () => theme.width,
      paragraph: (text: string, style?: TextStyle) => {
        const paragraph = new RenderParagraph({
          text: { text, ...(style === undefined ? {} : { style }) },
          textDirection: TextDirection.ltr,
          engine,
        });
        made.push({ text, paragraph });
        return paragraph;
      },
      mark: () => undefined,
    } as unknown as WidgetContext;
    const builder = cupertinoWidgetBuilders.get("CupertinoAlertDialog");
    builder?.(
      node("dialog", "CupertinoAlertDialog", { props: { data: { title: "Allow?", content: "Location helps." } } }),
      ctx,
    );
    const centred = (text: string): TextAlign | undefined => made.find((m) => m.text === text)?.paragraph.textAlign;
    expect(centred("Allow?")).toBe(TextAlign.center);
    expect(centred("Location helps.")).toBe(TextAlign.center);
    for (const { paragraph } of made) {
      paragraph.dispose();
    }
  });

  test("a picker shows its own items, and a date picker its columns", () => {
    const layout = layoutScreen(
      col(node("picker", "CupertinoPicker", { props: { data: { items: ["Red", "Green", "Blue"], selectedItem: 1 } } })),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    expect(byId.get("picker")).toMatchObject({ w: theme.width - 2 * theme.pagePadding, h: 216 });
  });

  test("an action sheet spans the screen with its cancel button below the main sheet", () => {
    const action = (id: string, label: string): WidgetNode =>
      node(id, "CupertinoActionSheetAction", { children: [text(`${id}-t`, label)] });
    const layout = layoutScreen(
      col(
        node("sheet", "CupertinoActionSheet", {
          props: { data: { title: "Photo", message: "Pick one.", cancel: "Cancel" } },
          children: [action("a", "Take"), action("b", "Choose")],
        }),
      ),
      { engine, theme },
    );
    const byId = new Map(layout.boxes.map((b) => [b.id, b]));
    // Two 57.17-pt actions, the 0.3-pt rule, the content, a cancel button of 57.17 pt and 8 pt between, and the 8-pt bottom margin.
    expect(byId.get("sheet")?.h).toBeGreaterThan(2 * 57.17 + 57.17 + 8 + 8);
  });

  test("scaffolds and sections lay their content out", () => {
    const layout = layoutScreen(
      node("scaffold", "CupertinoPageScaffold", {
        children: [node("section", "CupertinoListSection", { children: [text("row", "Row")] })],
      }),
      { engine, theme },
    );
    expect(layout.boxes.some((b) => b.id === "row")).toBe(true);
  });
});

describe("Material composites in a screen ([STU-005], S4.3)", () => {
  const tab = (id: string, props: Record<string, unknown>, icon = false): WidgetNode => ({
    id,
    type: "Tab",
    props,
    ...(icon ? { slots: { icon: { id: `${id}i`, type: "Icon" } } } : {}),
  });

  test("a tab bar is 48 high with text or icon tabs and 74 with text and icon tabs", () => {
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: [
        { id: "text", type: "TabBar", children: [tab("a", { text: "One" }), tab("b", { text: "Two" })] },
        { id: "icons", type: "TabBar", children: [tab("c", {}, true), tab("d", {}, true)] },
        { id: "both", type: "TabBar", children: [tab("e", { text: "One" }, true), tab("f", { text: "Two" })] },
        { id: "scroll", type: "TabBar", props: { isScrollable: true }, children: [tab("g", { text: "One" })] },
      ],
    };
    const byId = new Map(layoutScreen(root, { engine, theme }).boxes.map((b) => [b.id, b]));
    expect(byId.get("text")).toMatchObject({ w: 358, h: 48 });
    expect(byId.get("a")?.h).toBe(46);
    expect(byId.get("icons")?.h).toBe(48);
    expect(byId.get("both")?.h).toBe(74);
    expect(byId.get("f")?.h).toBe(46);
    expect(byId.get("scroll")?.h).toBe(48);
  });

  test("an alert dialog is at least 280 wide, with 24 around its title and its actions at the end", () => {
    const root: WidgetNode = {
      id: "dialog",
      type: "AlertDialog",
      slots: { title: text("title", "Discard?"), content: text("body", "Your draft will be lost.") },
      children: [
        { id: "cancel", type: "TextButton", slots: { child: text("c", "Cancel") } },
        { id: "ok", type: "TextButton", slots: { child: text("o", "Discard") } },
      ],
    };
    const byId = new Map(layoutScreen(root, { engine, theme }).boxes.map((b) => [b.id, b]));
    const dialog = byId.get("dialog");
    expect(dialog?.w).toBe(358);
    const cancel = byId.get("cancel");
    const ok = byId.get("ok");
    expect(cancel?.h).toBe(48);
    expect((ok?.x ?? 0) + (ok?.w ?? 0)).toBeCloseTo(358 - 40 - 24 + 16, 0);
    expect((ok?.x ?? 0) - ((cancel?.x ?? 0) + (cancel?.w ?? 0))).toBeCloseTo(8, 5);
  });

  test("a bottom sheet is as wide as the screen and a handle adds 48; a popup menu steps its width by 56", () => {
    const sheet = (id: string, props: Record<string, unknown>): WidgetNode => ({
      id,
      type: "BottomSheet",
      props,
      slots: { child: { id: `${id}c`, type: "SizedBox", props: { height: 100 } } },
    });
    const item = (id: string, label: string): WidgetNode => ({
      id,
      type: "PopupMenuItem",
      slots: { child: text(`${id}t`, label) },
    });
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: [
        sheet("plain", {}),
        sheet("handle", { showDragHandle: true }),
        {
          id: "menu",
          type: "PopupMenu",
          children: [item("a", "Cut"), { id: "div", type: "PopupMenuDivider" }, item("b", "Copy")],
        },
      ],
    };
    const byId = new Map(layoutScreen(root, { engine, theme }).boxes.map((b) => [b.id, b]));
    expect(byId.get("plain")).toMatchObject({ w: 358 });
    expect(byId.get("handle")?.h).toBe((byId.get("plain")?.h ?? 0) + 48);
    expect(byId.get("a")?.h).toBe(48);
    expect(byId.get("menu")?.w).toBe(112);
    expect(byId.get("menu")?.h).toBe(8 + 48 + 16 + 48 + 8);
  });
});

describe("an extended floating button's own text style [STU-005]", () => {
  test("its label is measured at the weight a document writes, in place of the default style", () => {
    const width = (extendedTextStyle: Record<string, unknown>) => {
      const root: WidgetNode = {
        id: "fab",
        type: "FloatingActionButton",
        props: { extendedTextStyle },
        slots: { label: text("label", "Book a table") },
      };
      const page: WidgetNode = { id: "row", type: "Row", children: [root] };
      const { boxes } = layoutScreen(page, {
        engine,
        theme,
        paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) },
      });
      return boxes.find((b) => b.id === "fab")?.w ?? 0;
    };
    const normal = width({ fontSize: 14, fontWeight: "w400" });
    expect(normal).toBeGreaterThan(56);
    expect(width({ fontSize: 14, fontWeight: "w700" })).toBeGreaterThan(normal);
  });
});

describe("MenuAnchor, NavigationRail and TermsViewer on a screen ([STU-005], S4.6)", () => {
  const boxesOf = (root: WidgetNode, options: { deviceHeight?: number } = {}): Map<string, { w: number; h: number }> =>
    new Map(layoutScreen(root, { engine, theme, ...options }).boxes.map((b) => [b.id, { w: b.w, h: b.h }]));
  const items = [
    { value: "a", label: "Edit" },
    { value: "b", label: "Delete" },
  ];

  test("a menu anchor is its child in a tap target of at least 48 by 48, or a 48-px more-vert icon", () => {
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: [
        { id: "plain", type: "MenuAnchor", props: { items } },
        { id: "named", type: "MenuAnchor", props: { items }, slots: { child: text("label", "Account menu") } },
      ],
    };
    const byId = boxesOf(root);
    expect(byId.get("plain")).toEqual({ w: 48, h: 48 });
    const label = byId.get("label");
    expect(byId.get("named")?.w).toBeCloseTo(label?.w ?? 0, 5);
    expect(byId.get("named")?.h).toBe(48);
    expect(byId.get("named")?.w).toBeGreaterThan(48);
  });

  test("a navigation rail is the viewport high and 80 wide beside its page, and 256 wide when extended", () => {
    const rail = (id: string, props: Record<string, unknown>): WidgetNode => ({
      id,
      type: "NavigationRail",
      props: {
        destinations: [
          { label: "Home", icon: "home" },
          { label: "Search", icon: "search" },
        ],
        ...props,
      },
    });
    const root: WidgetNode = {
      id: "row",
      type: "Row",
      children: [rail("rail", {}), text("page", "Hello")],
    };
    const byId = boxesOf({ id: "col", type: "Column", children: [root, rail("wide", { extended: true })] });
    expect(byId.get("rail")).toEqual({ w: 80, h: theme.viewportHeight });
    expect(byId.get("wide")).toEqual({ w: 256, h: theme.viewportHeight });
    expect(byId.get("page")?.h).toBeGreaterThan(0);
  });

  test("a terms viewer without a bounded parent is 0.6 of the device height of its frame", () => {
    const viewer: WidgetNode = { id: "terms", type: "TermsViewer", props: { source: "# Terms" } };
    const root: WidgetNode = { id: "col", type: "Column", children: [viewer] };
    expect(boxesOf(root, { deviceHeight: 844 }).get("terms")?.h).toBeCloseTo(0.6 * 844, 5);
    expect(boxesOf(root, { deviceHeight: 1000 }).get("terms")?.h).toBeCloseTo(600, 5);
    expect(boxesOf(root, { deviceHeight: 667 }).get("terms")?.h).toBeCloseTo(0.6 * 667, 5);
  });
});

describe("Layer 2 components checked as a box only ([STU-005], S4.5)", () => {
  // Maintainer decision (S4.5): the scanner package cannot be built into the runtime's golden writer (its build hook
  // would make a cycle), so `QrCodeView`, `QrScanner` and `BarcodeScanner` have no conformance scene. Studio lays out
  // the box the runtime gives them and this test pins it.
  const boxes = (): Map<string, { w: number; h: number }> => {
    const root: WidgetNode = {
      id: "col",
      type: "Column",
      children: [
        { id: "qr", type: "QrCodeView", props: { data: "https://example.com", semanticLabel: "Pay" } },
        { id: "big", type: "QrCodeView", props: { data: "x", semanticLabel: "Pay", size: 120 } },
        { id: "tiny", type: "QrCodeView", props: { data: "x", semanticLabel: "Pay", size: 4 } },
        { id: "scan", type: "QrScanner", props: {} },
        { id: "bar", type: "BarcodeScanner", props: { formats: ["ean13"] } },
      ],
    };
    return new Map(layoutScreen(root, { engine, theme }).boxes.map((b) => [b.id, { w: b.w, h: b.h }]));
  };

  test("a QR code is a square of size, 200 by default and at least 16", () => {
    const byId = boxes();
    expect(byId.get("qr")).toEqual({ w: 200, h: 200 });
    expect(byId.get("big")).toEqual({ w: 120, h: 120 });
    expect(byId.get("tiny")).toEqual({ w: 16, h: 16 });
  });

  test("a scanner is a square as wide as the screen's content", () => {
    const content = theme.width - 2 * theme.pagePadding;
    const byId = boxes();
    expect(byId.get("scan")).toEqual({ w: content, h: content });
    expect(byId.get("bar")).toEqual({ w: content, h: content });
  });
});

/** Widget types of `schema/widgets` (Layer 1 and Layer 2): the descriptor file names. */
function schemaWidgetTypes(): string[] {
  const root = join(import.meta.dir, "../../../../../schema/widgets");
  return ["layer1", "layer2"].flatMap((layer) =>
    readdirSync(join(root, layer))
      .filter((file) => file.endsWith(".json"))
      .map((file) => file.slice(0, -".json".length)),
  );
}

/**
 * The widget types still drawn as labelled placeholders (S4.6). A type leaves
 * this list when it gains a builder, and the test fails until it does.
 */
const placeholderTypes: readonly string[] = [];

describe("builder coverage [STU-005]", () => {
  test("every widget type has a builder except the listed placeholders", () => {
    const types = schemaWidgetTypes();
    expect(types.length).toBeGreaterThan(200);
    const missing = types.filter((type) => !defaultWidgetBuilders.has(type)).sort();
    expect(missing).toEqual([...placeholderTypes].sort());
  });

  test("a type with a builder is not listed as a placeholder", () => {
    for (const type of placeholderTypes) {
      expect(defaultWidgetBuilders.has(type)).toBe(false);
    }
  });

  test("the builders name no type the schema lacks, besides the screen's own", () => {
    // The route node is the canvas's own: it presents a dialog or sheet page and is never in a document (PC-13).
    // `Variant` is a reserved document node of experiments (ABT-001), not a registry widget.
    const own = ["FilledTonalButton", "AlertDialog", "BottomSheet", "PopupMenu", ROUTE_TYPE, "Variant"];
    const known = new Set([...schemaWidgetTypes(), ...own]);
    const extra = [...defaultWidgetBuilders.keys()].filter((type) => !known.has(type) && !type.startsWith("Cupertino"));
    expect(extra).toEqual([]);
  });
});

describe("[#212] a widget the canvas cannot size", () => {
  test("is kept at its smallest size and named, and every box and the screen's height stay finite", () => {
    // A horizontal list under an unbounded height: Flutter refuses it; on the canvas it used to make every box NaN.
    const root = {
      id: "scroll",
      type: "SingleChildScrollView",
      slots: {
        child: {
          id: "column",
          type: "Column",
          children: [
            { id: "list", type: "ListView", props: { scrollDirection: "horizontal", items: ["one", "two"] } },
            { id: "after", type: "Text", props: { data: "After" } },
          ],
        },
      },
    };
    const layout = layoutScreen(root, { engine, theme, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } });
    expect(Number.isFinite(layout.contentHeight)).toBe(true);
    expect(layout.boxes.every((b) => [b.x, b.y, b.w, b.h].every(Number.isFinite))).toBe(true);
    expect(layout.unbounded).toContain("list");
    expect(layout.boxes.some((b) => b.id === "after")).toBe(true);
    // The device refuses the page, so the widget is among the ones Studio's Problems list explains (E-A-L18).
    expect(layout.unbuilt).toEqual([{ id: "list", type: "ListView", reason: "no limit on its size", unsized: true }]);
  });

  test("a stack with only positioned children in a scroll view is one a device cannot lay out (E-A-L18)", () => {
    const page = (stack: WidgetNode): WidgetNode => ({
      id: "scroll",
      type: "SingleChildScrollView",
      slots: { child: { id: "column", type: "Column", children: [stack] } },
    });
    const badge = { id: "badge", type: "Text", props: { data: "Gold badge" } };
    const floating: WidgetNode = {
      id: "stack",
      type: "Stack",
      children: [{ id: "at", type: "Positioned", props: { left: 8, top: 4 }, slots: { child: badge } }],
    };
    const options = { engine, theme, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } };
    expect(layoutScreen(page(floating), options).unbuilt).toEqual([
      { id: "stack", type: "Stack", reason: "no limit on its size", unsized: true },
    ]);
    const sized: WidgetNode = { id: "box", type: "SizedBox", props: { height: 32 }, slots: { child: floating } };
    expect(layoutScreen(page(sized), options).unbuilt).toBeUndefined();
    expect(layoutScreen(page({ id: "stack", type: "Stack", children: [badge] }), options).unbuilt).toBeUndefined();
  });

  test("a screen that lays out normally names none", () => {
    const layout = layoutScreen(
      { id: "c", type: "Column", children: [{ id: "t", type: "Text", props: { data: "Hi" } }] },
      { engine, theme, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } },
    );
    expect(layout.unbounded).toBeUndefined();
  });
});

describe("bound content on painted screens (build log row 138) [STU-005]", () => {
  const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
  const textsOf = (layout: ReturnType<typeof layoutScreen>, id: string): string[] =>
    layout.boxes
      .filter((b) => (b.id === id || b.id.startsWith(`${id}#`) || b.id.startsWith(`${id}.`)) && b.kind === "text")
      .map((b) => b.text ?? "");
  const column = (...children: WidgetNode[]): WidgetNode => ({ id: "col", type: "Column", children });

  test("a Layer 2 component inside a card draws its texts, and a calendar heads its days S M T W T F S", () => {
    const picker: WidgetNode = {
      id: "pk",
      type: "DualCalendarDatePicker",
      props: { calendar: "gregorian", firstDate: "1940-01-01", lastDate: "2011-12-31" },
    };
    const layout = layoutScreen(column({ id: "card", type: "Card", slots: { child: picker } }), {
      engine,
      theme,
      paint,
    });
    expect(textsOf(layout, "pk").slice(0, 8)).toEqual(["January 1940", "S", "M", "T", "W", "T", "F", "S"]);
  });

  test("a badge without a child is the badge alone, its label in it; a decorating AnimatedContainer lays out", () => {
    const layout = layoutScreen(
      column(
        { id: "badge", type: "Badge", props: { largeSize: 22 }, slots: { label: text("n", "3 left") } },
        {
          id: "anim",
          type: "AnimatedContainer",
          props: { duration: 200, decoration: { borderRadius: { all: 8 } } },
          slots: { child: text("inside", "Inside") },
        },
      ),
      { engine, theme, paint },
    );
    expect(layout.unbuilt).toBeUndefined();
    const badge = layout.boxes.find((b) => b.id === "badge");
    expect(badge?.h).toBe(22);
    expect(textsOf(layout, "n")).toEqual(["3 left"]);
    expect(textsOf(layout, "inside")).toEqual(["Inside"]);
  });

  test("a CupertinoListSection draws the rows of its children slot; a CupertinoContextMenu its child", () => {
    const layout = layoutScreen(
      column(
        {
          id: "section",
          type: "CupertinoListSection",
          slots: { children: [text("a", "General practice"), text("b", "Vaccinations")] } as unknown as Record<
            string,
            WidgetNode
          >,
        },
        {
          id: "menu",
          type: "CupertinoContextMenu",
          props: { actions: [] },
          slots: { child: text("card", "Your visit") },
        },
      ),
      { engine, theme, paint },
    );
    expect(textsOf(layout, "a")).toEqual(["General practice"]);
    expect(textsOf(layout, "b")).toEqual(["Vaccinations"]);
    expect(textsOf(layout, "card")).toEqual(["Your visit"]);
  });

  test("a CupertinoTabBar lays its items out and paints their icons and labels, the current one active", () => {
    const layout = layoutScreen(
      column({
        id: "tabs",
        type: "CupertinoTabBar",
        props: {
          currentIndex: 1,
          items: [
            { icon: { name: "people" }, label: "Queue" },
            { icon: { name: "map" }, label: "Directions" },
          ],
        },
      }),
      { engine, theme, paint },
    );
    const ids = layout.boxes.map((b) => b.id);
    expect(ids).toEqual(expect.arrayContaining(["tabs.0.icon", "tabs.0#label", "tabs.1.icon", "tabs.1#label"]));
    expect(layout.boxes.find((b) => b.id === "tabs.0.icon")?.w).toBe(30);
    const painted = layout.boxes.find((b) => b.id === "tabs")?.paint;
    expect(painted?.texts?.map((t) => t.text)).toEqual(["Queue", "Directions"]);
    expect(painted?.glyphs?.map((g) => g.name)).toEqual(["people", "map"]);
    const [queue, directions] = painted?.texts ?? [];
    expect(directions?.color).toBe(argbToRgba(paint.scheme.primary));
    expect(queue?.color).not.toBe(directions?.color);
  });

  test("a Table takes the document's column widths ({kind, value}), intrinsic among them", () => {
    const cells = ["Mo", "Tu", "We", "Th"].map((d) => text(`c${d}`, d));
    const layout = layoutScreen(
      column(
        { id: "t1", type: "Table", props: { columns: 2, defaultColumnWidth: { kind: "intrinsic" } }, children: cells },
        {
          id: "t2",
          type: "Table",
          props: {
            columns: 2,
            columnWidths: [
              { kind: "fixed", value: 60 },
              { kind: "flex", value: 1 },
            ],
          },
          children: cells.map((c) => ({ ...c, id: `${c.id}2` })),
        },
      ),
      { engine, theme, paint },
    );
    expect(layout.unbuilt).toBeUndefined();
    expect(layout.boxes.find((b) => b.id === "t1")?.w).toBeLessThan(100);
    expect(layout.boxes.find((b) => b.id === "cMo2")?.x).toBe(layout.boxes.find((b) => b.id === "t2")?.x);
    expect(layout.boxes.find((b) => b.id === "cTu2")?.x).toBe((layout.boxes.find((b) => b.id === "t2")?.x ?? 0) + 60);
  });

  test("empty phone and secure fields show their labels, never a stand-in letter", () => {
    const layout = layoutScreen(
      column(
        { id: "phone", type: "PhoneInput", props: { label: "Phone", value: "" } },
        { id: "secret", type: "SecureTextField", props: { label: "Password" } },
        { id: "shown", type: "SecureTextField", props: { label: "Password", value: "abc" } },
      ),
      { engine, theme, paint },
    );
    expect(textsOf(layout, "phone")).toEqual(["+", "Phone"]);
    expect(textsOf(layout, "secret")).toEqual(["Password"]);
    expect(textsOf(layout, "shown")).toEqual(["•••"]);
  });

  test("a decorated Container and AnimatedContainer inset their child by the border's width, as Flutter does (row 295)", () => {
    const decoration = { border: { all: { color: "#000000", width: 3 } } };
    const layout = layoutScreen(
      column(
        {
          id: "box",
          type: "Container",
          props: { decoration, padding: { all: 4 } },
          slots: { child: { id: "inner", type: "SizedBox", props: { width: 20, height: 20 } } },
        },
        {
          id: "anim",
          type: "AnimatedContainer",
          props: { decoration: { border: { top: { width: 2 } } }, duration: 200 },
          slots: { child: { id: "inner2", type: "SizedBox", props: { width: 20, height: 20 } } },
        },
      ),
      { engine, theme, paint },
    );
    const at = (id: string) => layout.boxes.find((b) => b.id === id);
    expect((at("inner")?.x ?? 0) - (at("box")?.x ?? 0)).toBe(7);
    expect((at("inner")?.y ?? 0) - (at("box")?.y ?? 0)).toBe(7);
    expect(at("box")?.h).toBe(34);
    expect((at("inner2")?.y ?? 0) - (at("anim")?.y ?? 0)).toBe(2);
    expect(at("anim")?.h).toBe(22);
  });

  test("a PhoneInput shows its region and calling code, from its region or the preview's locale (row 295)", () => {
    const layout = layoutScreen(
      column(
        { id: "local", type: "PhoneInput", props: { label: "Phone" } },
        { id: "set", type: "PhoneInput", props: { label: "Phone", region: "et" } },
      ),
      { engine, theme, paint, locale: "de-DE" },
    );
    expect(textsOf(layout, "local")).toEqual(["DE +49", "Phone"]);
    expect(textsOf(layout, "set")).toEqual(["ET +251", "Phone"]);
    expect(phoneRegionLabel(undefined, "en")).toBe("+");
    expect(phoneRegionLabel("XX", undefined)).toBe("+");
    expect(phoneRegionLabel(undefined, "sr-Latn-RS")).toBe("RS +381");
  });

  test("an InfiniteList lays out the canvas's copies of its item template, one per item", () => {
    const layout = layoutScreen(
      column({
        id: "list",
        type: "InfiniteList",
        props: { items: [{ name: "Nordvia Bank" }, { name: "Aster University" }], status: "ready" },
        children: [text("list~item0", "Nordvia Bank"), text("list~item1", "Aster University")],
      }),
      { engine, theme, paint },
    );
    expect(textsOf(layout, "list~item0")).toEqual(["Nordvia Bank"]);
    expect(textsOf(layout, "list~item1")).toEqual(["Aster University"]);
  });

  test("a DropdownMenu with a label lays out as an outlined, labelled field and shows its selected entry (row 295)", () => {
    const layout = layoutScreen(
      column({
        id: "dd",
        type: "DropdownMenu",
        props: {
          dropdownMenuEntries: [
            { value: "salary", label: "Salary" },
            { value: "other", label: "Other" },
          ],
          initialSelection: "other",
        },
        slots: { label: text("ddl", "Source of funds") },
      }),
      { engine, theme, paint },
    );
    expect(layout.unbuilt).toBeUndefined();
    const painted = layout.boxes.find((b) => b.id === "dd")?.paint;
    expect(painted?.texts?.map((t) => t.text)).toEqual(expect.arrayContaining(["Source of funds", "Other"]));
    expect(painted?.boxes?.[0]?.border).toMatchObject({ kind: "all" });
  });

  test("a NestedScrollView takes its header slivers and its body from the document's slots (row 295)", () => {
    const layout = layoutScreen(
      {
        id: "nested",
        type: "NestedScrollView",
        slots: {
          headerSlivers: { id: "bar", type: "SliverAppBar", slots: { title: text("title", "Education") } },
          body: { id: "list", type: "Column", children: [text("row", "Nordvia Bank")] },
        },
      },
      { engine, theme, paint },
    );
    expect(layout.unbuilt).toBeUndefined();
    expect(textsOf(layout, "title")).toEqual(["Education"]);
    expect(textsOf(layout, "row")).toEqual(["Nordvia Bank"]);
    const bar = layout.boxes.find((b) => b.id === "title");
    const row = layout.boxes.find((b) => b.id === "row");
    expect((row?.y ?? 0) > (bar?.y ?? 0)).toBe(true);
  });

  test("a horizontal Stepper lays its steps out in a row, joined by connectors, and paints them (row 295)", () => {
    const layout = layoutScreen(
      column({
        id: "steps",
        type: "Stepper",
        props: {
          type: "horizontal",
          currentStep: 1,
          steps: [
            { title: "ID", state: "complete", isActive: true },
            { title: "Selfie", isActive: true },
            { title: "Address" },
          ],
        },
      }),
      { engine, theme, paint },
    );
    expect(layout.unbuilt).toBeUndefined();
    const rect = (name: string) => layout.boxes.find((b) => b.id === `steps#${name}`);
    const circles = [0, 1, 2].map((i) => rect(`hcircle${i}`));
    expect(circles.every((c) => c?.w === 24 && c.h === 72)).toBe(true);
    // In a row, start to end, with a connector between each pair that shares the rest of the row.
    expect((circles[0]?.x ?? 0) < (circles[1]?.x ?? 0) && (circles[1]?.x ?? 0) < (circles[2]?.x ?? 0)).toBe(true);
    expect(rect("hline0")?.h).toBe(1);
    expect(rect("hline1")?.w).toBeCloseTo(rect("hline0")?.w ?? 0, 0);
    const painted = layout.boxes.find((b) => b.id === "steps")?.paint;
    expect(painted?.texts?.map((t) => t.text)).toEqual(["ID", "2", "Selfie", "3", "Address"]);
    expect(painted?.glyphs?.map((g) => g.name)).toEqual(["check"]);
  });

  test("a Stepper with controls none keeps no room for Continue and Cancel (row 489)", () => {
    const steps = [
      { title: "ID", state: "complete", isActive: true },
      { title: "Selfie", state: "error", isActive: true },
    ];
    const height = (props: Record<string, unknown>) => {
      const laid = layoutScreen(column({ id: "st", type: "Stepper", props: { currentStep: 0, steps, ...props } }), {
        engine,
        theme,
        paint,
      });
      const box = laid.boxes.find((b) => b.id === "st");
      return { h: box?.h, y: box?.y ?? 0, glyphs: box?.paint?.glyphs };
    };
    // Vertical: two 72-high headers and the open step's room, 24 below it plus the controls' 16 + 48.
    expect(height({}).h).toBe(72 + 72 + 88);
    expect(height({ controls: "default" }).h).toBe(72 + 72 + 88);
    const none = height({ controls: "none" });
    expect(none.h).toBe(72 + 72 + 24);
    // The step after the open one is drawn where its header now is.
    expect(none.glyphs?.find((g) => g.name === "warning")?.y).toBe(none.y + 72 + 24 + 24);
    // Across: the 72-high header and the room padded 24 all round, with or without the controls.
    expect(height({ type: "horizontal" }).h).toBe(72 + 24 + 64 + 24);
    expect(height({ type: "horizontal", controls: "none" }).h).toBe(72 + 24 + 24);
  });

  test("a Table's border is drawn around it and between its cells, over them (row 295)", () => {
    const cell = (id: string) => ({ id, type: "SizedBox", props: { height: 40 } });
    const layout = layoutScreen(
      column({
        id: "grid",
        type: "Table",
        props: { columns: 2, border: { color: "#ff0000", width: 2 } },
        children: [cell("a"), cell("b"), cell("c"), cell("d")],
      }),
      { engine, theme, paint },
    );
    expect(layout.unbuilt).toBeUndefined();
    const table = layout.boxes.find((b) => b.id === "grid");
    const boxes = table?.paint?.boxes ?? [];
    // One line between the two columns, one between the two rows, then the outline: all over the cells.
    expect(boxes).toHaveLength(3);
    expect(boxes.every((b) => b.foreground === true)).toBe(true);
    const [column1, row1, outline] = boxes;
    expect(column1?.w).toBe(2);
    expect(column1?.x).toBeCloseTo((table?.x ?? 0) + (table?.w ?? 0) / 2 - 1);
    expect(column1?.h).toBe(80);
    expect(row1?.h).toBe(2);
    expect(row1?.y).toBeCloseTo((table?.y ?? 0) + 40 - 1);
    expect(outline?.border).toEqual({ kind: "all", side: { color: 0xff0000ff, width: 2 } });
  });

  test("a RangeSlider paints its track, the range between its values and a thumb at each end", () => {
    const layout = layoutScreen(
      column({
        id: "range",
        type: "RangeSlider",
        props: { min: 0, max: 100, values: { start: 25, end: 75 } },
        events: { onChanged: { steps: [] } },
      }),
      { engine, theme, paint },
    );
    const range = layout.boxes.find((b) => b.id === "range");
    const boxes = range?.paint?.boxes ?? [];
    expect(boxes).toHaveLength(4);
    const [track, active, from, to] = boxes;
    expect(active?.x).toBeCloseTo((track?.x ?? 0) + (track?.w ?? 0) * 0.25);
    expect(active?.w).toBeCloseTo((track?.w ?? 0) * 0.5);
    expect([from?.oval, to?.oval]).toEqual([true, true]);
  });
});

describe("a dialog or sheet page's opener is a backdrop at the device's size (build log row 400) [STU-056]", () => {
  const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
  const device = 844;
  const texts = (prefix: string, n: number): WidgetNode[] =>
    Array.from({ length: n }, (_, i) => text(`${prefix}${i}`, `Line ${i + 1}`));
  // The opener: a long scroll page, its content far past the device's height on the canvas (ADR-0111).
  const opener: WidgetNode = {
    id: "under:scroll",
    type: "SingleChildScrollView",
    slots: { child: { id: "under:col", type: "Column", children: texts("under:t", 80) } },
  };
  const sheet = (page: WidgetNode): WidgetNode => ({
    id: "route",
    type: ROUTE_TYPE,
    props: { kind: "bottomSheet" },
    slots: { below: opener, page },
  });

  test("a short sheet over a long scroll page reaches no further than the device, the opener's boxes inside it [STU-056] (build log row 400)", () => {
    const page: WidgetNode = { id: "ln", type: "Column", props: { mainAxisSize: "min" }, children: texts("opt", 4) };
    const layout = layoutScreen(sheet(page), { engine, theme, paint, deviceHeight: device });
    expect(layout.frameHeight).toBe(device);
    expect(layout.contentHeight).toBe(device);
    const below = layout.boxes.filter((b) => b.id.startsWith("under:"));
    expect(below.length).toBeGreaterThan(0);
    expect(below.filter((b) => b.y >= device).map((b) => b.id)).toEqual([]);
    const options = layout.boxes.filter((b) => b.id.startsWith("opt"));
    expect(options).toHaveLength(4);
    expect(options.every((b) => b.y + b.h <= device)).toBe(true);
  });

  test("a sheet page taller than the device still reports content beyond it [STU-056] (build log row 400)", () => {
    const page: WidgetNode = { id: "ln", type: "Column", props: { mainAxisSize: "min" }, children: texts("opt", 80) };
    const layout = layoutScreen(sheet(page), { engine, theme, paint, deviceHeight: device });
    expect(layout.frameHeight).toBe(device);
    expect(layout.contentHeight).toBeGreaterThan(device);
    expect(layout.boxes.some((b) => b.id.startsWith("opt") && b.y >= device)).toBe(true);
  });
});

describe("a laid-out text says the scale it was measured at (build log row 514) [A11Y-005] [STU-006]", () => {
  const paint = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
  const root: WidgetNode = {
    id: "page",
    type: "Scaffold",
    slots: {
      appBar: { id: "bar", type: "AppBar", slots: { title: text("title", "Registrations of the whole organisation") } },
      body: {
        id: "col",
        type: "Column",
        children: [
          text("t", "Launch"),
          { id: "i", type: "Icon", props: { icon: { name: "star" } } },
          {
            id: "st",
            type: "Stepper",
            props: { steps: [{ title: "Everything about the person who applies for the registration" }] },
          },
        ],
      },
    },
  };
  const boxesAt = (textScale: number) =>
    new Map(layoutScreen(root, { engine, theme, paint, deviceHeight: 844, textScale }).boxes.map((b) => [b.id, b]));

  test("each text carries its paragraph's own scale and the line its component keeps it on; an icon has none", () => {
    const boxes = boxesAt(2);
    expect(boxes.get("t")).toMatchObject({ textScale: 2, textStyle: { size: 14 } });
    expect(boxes.get("t")?.textStyle).not.toHaveProperty("maxLines");
    expect(boxes.get("title")).toMatchObject({
      textScale: 1.34,
      textStyle: { size: 22, maxLines: 1, overflow: "ellipsis" },
    });
    expect(boxes.get("i")).not.toHaveProperty("textScale");
  });

  test("a title a widget places itself is drawn on as many lines as its measure took", () => {
    const boxes = boxesAt(2);
    const at = boxes.get("st#title0");
    const drawn = boxes.get("st")?.paint?.texts?.find((t) => t.text.startsWith("Everything"));
    expect(drawn?.style.size).toBe(32);
    expect(drawn?.lines).toBeGreaterThan(1);
    expect((drawn?.lines ?? 0) * 32 * (drawn?.style.height ?? 0)).toBeCloseTo(at?.h ?? 0, 0);
  });

  test("at scale 1 no box carries a scale", () => {
    expect([...boxesAt(1).values()].filter((b) => "textScale" in b)).toEqual([]);
  });
});

describe("SettingsList [STU-006] [CMPN-010]", () => {
  test("draws its rows under their section headers, and rows beyond the counts after them", () => {
    const root: WidgetNode = {
      id: "list",
      type: "SettingsList",
      props: {
        sections: [
          { title: "Reading", count: 1 },
          { title: "Account", count: 1 },
        ],
      },
      children: [text("digest", "Morning digest"), text("out", "Sign out"), text("extra", "Version")],
    };
    const { boxes } = layoutScreen(root, { engine, theme });
    const top = (id: string) => boxes.find((b) => b.id === id)?.y ?? Number.NaN;
    expect(top("digest")).toBeGreaterThan(0);
    expect(top("out")).toBeGreaterThan(top("digest") + 16);
    expect(top("extra")).toBeGreaterThan(top("out"));
  });
});
