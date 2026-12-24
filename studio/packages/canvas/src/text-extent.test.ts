// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { beforeAll, describe, expect, test } from "bun:test";
import { colorSchemeFromSeed, defaultScreenTheme, type WidgetNode } from "@plux/layout";
import type { CanvasKit } from "canvaskit-wasm";
import { fontBytes, loadCanvasKit, text } from "../test-support/canvaskit.ts";
import { type A11yDocumentLike, type A11yElementLike, AccessibleTree } from "./a11y.ts";
import { makeRect } from "./geometry.ts";
import { HitIndex } from "./hit.ts";
import type { ItemSpec, ScreenStyle, TextSpec } from "./protocol.ts";
import { boundsOf, Scene, type SceneItem, TEXT_HEIGHT_FACTOR } from "./scene.ts";
import { layoutScreens } from "./screens.ts";
import { canvasParagraphEngine } from "./worker.ts";

let ck: CanvasKit;
beforeAll(async () => {
  ck = await loadCanvasKit();
});

const plain: ScreenStyle = {
  deviceHeight: 844,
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
};
const painted: ScreenStyle = { ...plain, paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) } };

const LONG = "Pay your bills, send money to friends and family, and keep an eye on what you spend. ".repeat(4).trim();

function lay(root: WidgetNode, style: ScreenStyle): Map<string, ItemSpec> {
  const engine = canvasParagraphEngine(ck, { fonts: [fontBytes()], fontFamily: "Noto Sans" } as never);
  try {
    const { ops } = layoutScreens([{ id: "s", title: "S", x: 0, y: 0, root }], style, engine);
    return new Map(ops.flatMap((op) => (op.op === "add" ? [[op.item.id, op.item] as const] : [])));
  } finally {
    engine.dispose();
  }
}

const node = (id: string, data: string, props: Record<string, unknown> = {}): WidgetNode => ({
  id,
  type: "Text",
  props: { data, ...props },
});

/** An element that keeps its style only. */
class Element implements A11yElementLike {
  readonly style = { position: "", left: "", top: "", width: "", height: "", transform: "", transformOrigin: "" };
  setAttribute(): void {}
  removeAttribute(): void {}
  appendChild(): void {}
  remove(): void {}
}
const elements: A11yDocumentLike = { createElement: () => new Element() };

describe("[STU-003] a text of several lines is as high as its lines", () => {
  // Six lines of 20, as a layout measured them.
  const lines: TextSpec = { ...text("t", 0, 100, LONG), h: 120 };

  test("its lower lines are inside its bounds, and drawn by a tile that holds only them", () => {
    expect(boundsOf(lines, makeRect(0, 0, 0, 0))).toEqual({ l: 0, t: 100, r: 120, b: 220 });
    const scene = new Scene();
    scene.apply([{ op: "add", item: lines }]);
    const found: SceneItem[] = [];
    expect(scene.query(makeRect(0, 164, 64, 228), found, false).map((i) => i.spec.id)).toEqual(["t"]);
    // One line without a measured height, and never less than one: a tight line's letters reach past its box.
    expect(boundsOf(text("one", 0, 0), makeRect(0, 0, 0, 0)).b).toBeCloseTo(14 * TEXT_HEIGHT_FACTOR, 9);
    expect(boundsOf({ ...text("one", 0, 0), h: 14 }, makeRect(0, 0, 0, 0)).b).toBeCloseTo(14 * TEXT_HEIGHT_FACTOR, 9);
  });

  test("a change of it redraws every line, also those it no longer has", () => {
    const scene = new Scene();
    scene.apply([{ op: "add", item: lines }]);
    scene.drainDirty(() => undefined);
    scene.apply([{ op: "replace", item: { ...lines, text: "Pay", h: 20 } }]);
    let foot = 0;
    scene.drainDirty((r) => {
      foot = Math.max(foot, r.b);
    });
    expect(foot).toBe(220);
  });

  test("a click on a lower line hits it, turned or upright", () => {
    const hits = new HitIndex();
    hits.apply([{ op: "add", item: lines }]);
    expect(hits.hitPoint(60, 210)).toEqual(["t"]);
    expect(hits.hitPoint(60, 230)).toEqual([]);
    // Upside down about (60, 160): the same box, its lines from the foot up.
    hits.apply([{ op: "replace", item: { ...lines, turn: [-1, 0, 0, -1, 120, 320] } }]);
    expect(hits.hitPoint(60, 110)).toEqual(["t"]);
  });

  test("assistive technology is given the height it measured", () => {
    const tree = new AccessibleTree(elements, new Element());
    tree.apply([{ op: "add", item: lines }]);
    expect(tree.element("t")?.style.height).toBe("120px");
    tree.apply([{ op: "replace", item: { ...lines, h: 16 } }]);
    expect(tree.element("t")?.style.height).toBe("16px");
  });
});

describe("[STU-005] a screen's text has the height its layout measured", () => {
  // A plain screen sets its texts apart by the theme's spacing.
  for (const [name, style, gap] of [
    ["plain", plain, plain.theme.spacing],
    ["painted", painted, 0],
  ] as const) {
    test(`a paragraph that wraps, ${name}`, () => {
      const items = lay(
        {
          id: "col",
          type: "Column",
          props: { crossAxisAlignment: "start" },
          children: [node("long", LONG), node("next", "Next")],
        },
        style,
      );
      const long = items.get("s/long") as TextSpec;
      const next = items.get("s/next") as TextSpec;
      expect(long.h).toBeGreaterThan(60);
      // The next text starts where the paragraph ends.
      expect(long.y + (long.h ?? 0) + gap).toBeCloseTo(next.y, 6);
      expect(boundsOf(long, makeRect(0, 0, 0, 0)).b + gap).toBeCloseTo(next.y, 6);
    });
  }

  test("a text a widget places itself on two lines has the height of both", () => {
    const items = lay(
      { id: "f", type: "TextField", props: { maxLines: 3, decoration: { hintText: LONG } } } as WidgetNode,
      { ...painted, textScale: 1.5 },
    );
    const parts = [...items.values()].filter((i): i is TextSpec => i.kind === "text" && i.text === LONG);
    expect(parts).toHaveLength(1);
    for (const part of parts) {
      expect(part.maxLines).toBeGreaterThan(1);
      expect(part.h).toBeCloseTo((part.maxLines ?? 0) * part.size * (part.height ?? 0), 6);
    }
  });

  test("[STU-056] the lower lines of a text fade at the foot of a list of a fixed height", () => {
    const items = lay(
      {
        id: "col",
        type: "Column",
        children: [
          {
            id: "box",
            type: "SizedBox",
            props: { height: 80 },
            slots: { child: { id: "list", type: "ListView", children: [node("long", LONG)] } },
          },
        ],
      },
      painted,
    );
    expect(items.get("s/long")).toMatchObject({ kind: "text" });
    expect(items.has("s/long~ghost0")).toBe(true);
    expect(items.has("s/long~ghost1")).toBe(true);
  });
});
