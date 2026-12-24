// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// A rotated widget on the canvas (STU-005): its boxes and texts are drawn
// turned as Flutter paints them, and a click or a marquee finds it where it
// is drawn, not at the upright box it was laid out in.

import { beforeAll, describe, expect, test } from "bun:test";
import { colorSchemeFromSeed, defaultScreenTheme, type Placed, type WidgetNode } from "@plux/layout";
import type { CanvasKit, Surface } from "canvaskit-wasm";
import { fontBytes, loadCanvasKit } from "../test-support/canvaskit.ts";
import { backdropAt } from "./chrome.ts";
import { makeRect, type Rect } from "./geometry.ts";
import { HitIndex } from "./hit.ts";
import type { ItemSpec, SceneOp, ScreenStyle } from "./protocol.ts";
import { SceneRenderer } from "./renderer.ts";
import { boundsOf, moveSpec, Scene } from "./scene.ts";
import { ScreenLayouts } from "./screens.ts";
import { Viewport } from "./viewport.ts";
import { canvasParagraphEngine } from "./worker.ts";

let ck: CanvasKit;
beforeAll(async () => {
  ck = await loadCanvasKit();
});

const SIZE = 200;
const RED = "#FF0000";

const style: ScreenStyle = {
  deviceHeight: SIZE,
  theme: { ...defaultScreenTheme, width: SIZE, fontFamilies: ["Noto Sans"] },
  frame: 0xffffffff,
  frameStroke: 0xffffffff,
  box: 0x22,
  boxStroke: 0x33,
  placeholder: 0x44,
  text: 0x000000ff,
  overflowFill: 0x66,
  overflowBox: 0x77,
  overflowText: 0x88,
  overflowStroke: 0x99,
  paint: { scheme: colorSchemeFromSeed(0xff6750a4, false) },
};

/** A red box of 100 by 40 in the middle of the screen, under a widget of `type`: upright it covers 50–150, 80–120. */
function boxUnder(type: string, props: Record<string, unknown>, child?: WidgetNode): WidgetNode {
  const card: WidgetNode = {
    id: "c",
    type: "Container",
    props: { width: 100, height: 40, color: RED },
    ...(child === undefined ? {} : { slots: { child } }),
  };
  return { id: "r", type: "Center", slots: { child: { id: "n", type, props, slots: { child: card } } } };
}

/** The ops that lay `root` out on a screen at (`x`, `y`). */
function opsOf(root: WidgetNode, x = 0, y = 0): readonly SceneOp[] {
  const engine = canvasParagraphEngine(ck, {
    renderer: "raster",
    tileSize: 256,
    background: 0xffffffff,
    fonts: [fontBytes()],
    fontFamilies: ["Noto Sans"],
    fontFamily: "Noto Sans",
    measureFrames: false,
  });
  try {
    return new ScreenLayouts().replaceAll([{ id: "s", title: "", x, y, root }], style, engine).ops;
  } finally {
    engine.dispose();
  }
}

const itemsOf = (ops: readonly SceneOp[]): ReadonlyMap<string, ItemSpec> =>
  new Map(ops.flatMap((op) => (op.op === "add" ? [[op.item.id, op.item] as const] : [])));

/** The pixels of the scene drawn at `zoom` with the view's corner at the world's origin. */
function render(ops: readonly SceneOp[], zoom = 1, tiles = false): (x: number, y: number) => readonly number[] {
  const surface = ck.MakeSurface(SIZE, SIZE) as Surface;
  const scene = new Scene();
  const viewport = new Viewport(SIZE, SIZE);
  viewport.apply({ op: "set", x: 0, y: 0, zoom });
  const renderer = new SceneRenderer(
    ck,
    scene,
    viewport,
    surface,
    1,
    { tiles, tileSize: 64, background: 0xffffffff, fontFamily: "Noto Sans", measureFrames: true },
    () => performance.now(),
    ck.FontMgr.FromData(fontBytes()),
  );
  scene.apply(ops);
  renderer.frame();
  const image = surface.makeImageSnapshot();
  const pixels = image.readPixels(0, 0, {
    width: SIZE,
    height: SIZE,
    colorType: ck.ColorType.RGBA_8888,
    alphaType: ck.AlphaType.Unpremul,
    colorSpace: ck.ColorSpace.SRGB,
  }) as Uint8Array;
  image.delete();
  renderer.dispose();
  return (x, y) => Array.from(pixels.slice((y * SIZE + x) * 4, (y * SIZE + x) * 4 + 3));
}

const isRed = (rgb: readonly number[]) => (rgb[0] ?? 0) > 200 && (rgb[1] ?? 255) < 60;
const isDark = (rgb: readonly number[]) => (rgb[0] ?? 255) < 100;

describe("[STU-005] a rotated widget on the canvas", () => {
  test("its box is drawn turned about its middle, in and out of tiles", () => {
    const ops = opsOf(boxUnder("Transform", { angle: Math.PI / 2 }));
    for (const tiles of [false, true]) {
      const at = render(ops, 1, tiles);
      // A quarter turn: 40 wide and 100 high now.
      expect([at(100, 55), at(100, 145), at(85, 100), at(115, 100)].map(isRed)).toEqual([true, true, true, true]);
      expect([at(55, 100), at(145, 100), at(100, 45), at(75, 60)].map(isRed)).toEqual([false, false, false, false]);
    }
    // At an angle between: the corners the upright box would fill stay empty.
    const tilted = render(opsOf(boxUnder("Transform", { angle: 0.5 })));
    expect([tilted(100, 100), tilted(136, 117), tilted(64, 83)].map(isRed)).toEqual([true, true, true]);
    expect([tilted(64, 117), tilted(136, 83)].map(isRed)).toEqual([false, false]);
  });

  test("its text is drawn turned with it, also where the canvas draws texts as bars", () => {
    const label: WidgetNode = { id: "t", type: "Text", props: { data: "IIIIIIIIIIII", style: { fontSize: 16 } } };
    const ops = opsOf(boxUnder("AnimatedRotation", { turns: 0.25 }, label));
    // Upright the word starts at the box's top left (50, 80); turned it runs down from (120, 50).
    const at = render(ops);
    const inkIn = (l: number, t: number, r: number, b: number, zoom = 1, look = at): number => {
      let ink = 0;
      for (let y = Math.floor(t * zoom); y < b * zoom; y++) {
        for (let x = Math.floor(l * zoom); x < r * zoom; x++) {
          ink += isDark(look(x, y)) ? 1 : 0;
        }
      }
      return ink;
    };
    expect(inkIn(98, 52, 120, 100)).toBeGreaterThan(30);
    expect(inkIn(50, 80, 79, 120)).toBe(0);
    const far = render(ops, 0.2);
    const upright = Array.from({ length: 5 }, (_, i) => far(10 + i, 17)).filter((rgb) => (rgb[1] ?? 255) < 240);
    expect(upright).toEqual([]);
  });

  test("a flipped widget is drawn mirrored", () => {
    const half: WidgetNode = {
      id: "row",
      type: "Row",
      children: [{ id: "k", type: "Container", props: { width: 30, height: 40, color: "#0000FF" } }],
    };
    const isBlue = (rgb: readonly number[]) => (rgb[2] ?? 0) > 200 && (rgb[0] ?? 255) < 60;
    const at = render(opsOf(boxUnder("Transform", { flipX: true }, half)));
    expect([at(140, 100), at(60, 100)].map(isBlue)).toEqual([true, false]);
  });

  test("the clip of a widget above the rotation stays upright; one below it turns", () => {
    const turned: WidgetNode = {
      id: "n",
      type: "Transform",
      props: { angle: Math.PI / 2 },
      slots: { child: { id: "c", type: "Container", props: { width: 100, height: 40, color: RED } } },
    };
    const clip: WidgetNode = {
      id: "r",
      type: "Center",
      slots: { child: { id: "k", type: "ClipRRect", props: { borderRadius: 0 }, slots: { child: turned } } },
    };
    const at = render(opsOf(clip));
    // The clip is the upright 100 by 40; the turned box crosses it in its middle 40 by 40.
    expect([at(100, 100), at(100, 85), at(100, 60), at(60, 100)].map(isRed)).toEqual([true, true, false, false]);
    const inner = render(
      opsOf({
        id: "r",
        type: "Center",
        slots: {
          child: {
            id: "n",
            type: "Transform",
            props: { angle: Math.PI / 2 },
            slots: {
              child: {
                id: "k",
                type: "ClipRRect",
                props: { borderRadius: 0 },
                slots: { child: { id: "c", type: "Container", props: { width: 100, height: 40, color: RED } } },
              },
            },
          },
        },
      }),
    );
    expect([inner(100, 60), inner(100, 140), inner(60, 100)].map(isRed)).toEqual([true, true, false]);
  });
});

describe("[STU-005] a rotated widget is found where it is drawn", () => {
  const indexOf = (ops: readonly SceneOp[]): HitIndex => {
    const hits = new HitIndex();
    hits.apply(ops);
    return hits;
  };
  const under = (hits: HitIndex, x: number, y: number) => hits.hitPoint(x, y).filter((id) => id.startsWith("s/c"));
  const shape = (hits: HitIndex, id: string): Rect => hits.shapeOf(id, makeRect(0, 0, 0, 0)) as Rect;

  test("a click finds it inside the turned box only, a marquee and the selection in its bounds", () => {
    const hits = indexOf(opsOf(boxUnder("Transform", { angle: Math.PI / 2 })));
    expect(under(hits, 100, 55)).toContain("s/c");
    expect(under(hits, 100, 145)).toContain("s/c");
    expect(under(hits, 60, 100)).toEqual([]);
    const at = shape(hits, "s/c");
    expect([at.l, at.t, at.r, at.b].map(Math.round)).toEqual([80, 50, 120, 150]);
    expect(hits.hitRect(makeRect(90, 52, 110, 60))).toContain("s/c");
    expect(hits.hitRect(makeRect(52, 90, 60, 110)).filter((id) => id.startsWith("s/c"))).toEqual([]);
    const tilted = indexOf(opsOf(boxUnder("Transform", { angle: 0.5 })));
    expect(under(tilted, 136, 117)).toContain("s/c");
    expect(under(tilted, 64, 117)).toEqual([]);
  });

  test("a turned text is found on its turned line", () => {
    const label: WidgetNode = { id: "ct", type: "Text", props: { data: "IIIIIIIIIIII", style: { fontSize: 16 } } };
    const hits = indexOf(opsOf(boxUnder("Transform", { angle: Math.PI / 2 }, label)));
    expect(under(hits, 110, 60)).toContain("s/ct");
    expect(under(hits, 60, 90)).toEqual([]);
  });

  test("it moves with its screen, and lies the same wherever the screen is", () => {
    const root = boxUnder("Transform", { angle: 0.5 }, { id: "i", type: "Icon", props: { icon: { name: "star" } } });
    const still = itemsOf(opsOf(root));
    const placed = itemsOf(opsOf(root, 300, 70));
    expect(still.size).toBeGreaterThan(3);
    for (const [id, item] of still) {
      const moved = boundsOf(moveSpec(item, 300, 70), makeRect(0, 0, 0, 0));
      const there = boundsOf(placed.get(id) as ItemSpec, makeRect(0, 0, 0, 0));
      for (const side of ["l", "t", "r", "b"] as const) {
        expect(moved[side]).toBeCloseTo(there[side], 6);
      }
    }
    const hits = indexOf(opsOf(root));
    hits.apply([...still.keys()].map((id) => ({ op: "move", id, dx: 300, dy: 70 })));
    expect(under(hits, 436, 187)).toContain("s/c");
    expect(under(hits, 364, 187)).toEqual([]);
  });

  test("turning a box further redraws where it was and where it is", () => {
    const scene = new Scene();
    scene.apply(opsOf(boxUnder("Transform", { angle: 0.5 })));
    scene.drainDirty(() => undefined);
    const next = itemsOf(opsOf(boxUnder("Transform", { angle: Math.PI / 2 }))).get("s/c#paint0") as ItemSpec;
    scene.apply([{ op: "replace", item: next }]);
    const dirty: Rect[] = [];
    scene.drainDirty((rect) => dirty.push(rect));
    expect(dirty.some((rect) => rect.t <= 50 && rect.b >= 150)).toBe(true);
    expect(dirty.some((rect) => rect.l <= 56 && rect.r >= 144)).toBe(true);
  });

  test("the status bar's icons read the colour a turned box paints under them", () => {
    const at = { x: 50, y: 80, w: 100, h: 40 };
    const boxes: readonly Placed[] = [
      {
        id: "c",
        kind: "box",
        ...at,
        turn: [0, 1, -1, 0, 200, 0],
        paint: { role: "paint", boxes: [{ ...at, fill: 0x112233ff }], order: 0, opacity: 1, clips: [] },
      },
    ];
    expect(backdropAt(boxes, 100, 60, 0xffffffff)).toBe(0x112233ff);
    expect(backdropAt(boxes, 60, 100, 0xffffffff)).toBe(0xffffffff);
  });
});
