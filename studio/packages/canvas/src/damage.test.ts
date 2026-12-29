// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { box, text } from "../test-support/canvaskit.ts";
import { makeRect, type Rect } from "./geometry.ts";
import { HitIndex } from "./hit.ts";
import type { FrameSpec, ItemSpec, RectSpec, TextSpec } from "./protocol.ts";
import { blurSigma, boundsOf, damageOf, Scene, SHADOW_MARGIN, SOFT_SHADOW_MARGIN } from "./scene.ts";

const bounds = (spec: ItemSpec): Rect => boundsOf(spec, makeRect(0, 0, 0, 0));

/** What replacing `old` by `next` damages. */
function damage(old: ItemSpec, next: ItemSpec): Rect[] {
  const out: Rect[] = [];
  damageOf(old, bounds(old), next, bounds(next), out);
  return out;
}

const covers = (rects: readonly Rect[], r: Rect): boolean =>
  rects.some((d) => d.l <= r.l && d.t <= r.t && d.r >= r.r && d.b >= r.b);

const corners = [4, 4, 4, 4] as const;
const clip = { x: 0, y: 0, w: 200, h: 200 };
const shadow = { color: 0x00000040, dx: 0, dy: 2, blur: 6, spread: 0 };
const gradient = { kind: "linear", colors: [0xff0000ff, 0x0000ffff], from: [0, 0], to: [0, 50], radius: 0 } as const;

/** A box with every painted field, and another value for each: a new field of `RectSpec` has to be added here. */
const rect: { readonly [K in keyof Required<RectSpec>]: readonly [RectSpec[K], RectSpec[K]] } = {
  kind: ["rect", "rect"],
  id: ["r", "r"],
  frame: ["f", "g"],
  label: ["a", "b"],
  x: [10, 12],
  y: [10, 12],
  w: [100, 104],
  h: [50, 54],
  radius: [4, 8],
  fill: [0x3366ccff, 0x3366cc80],
  stroke: [
    { color: 0x222222ff, width: 1 },
    { color: 0x222222ff, width: 1, dash: 4 },
  ],
  image: ["asset:a", "asset:b"],
  shadow: [false, true],
  radii: [corners, [4, 4, 4, 12]],
  oval: [false, true],
  gradient: [gradient, { ...gradient, colors: [0xff0000ff, 0x00ff00ff] }],
  shadows: [[shadow], [{ ...shadow, blur: 12 }]],
  sides: [{ top: { color: 0x000000ff, width: 1 } }, { top: { color: 0x000000ff, width: 2 } }],
  opacity: [0.5, 0.75],
  arc: [
    { start: 0, sweep: 90 },
    { start: 0, sweep: 120 },
  ],
  imageFit: [
    { fit: "cover", alignX: 0, alignY: 0 },
    { fit: "contain", alignX: 0, alignY: 0 },
  ],
  clips: [[clip], [{ ...clip, radii: corners }]],
  turn: [
    [1, 0, 0, 1, 0, 0],
    [-1, 0, 0, 1, 120, 0],
  ],
  z: [1, 2],
};

/** A text with every field, and another value for each, as `rect`. */
const label: { readonly [K in keyof Required<TextSpec>]: readonly [TextSpec[K], TextSpec[K]] } = {
  kind: ["text", "text"],
  id: ["t", "t"],
  frame: ["f", "g"],
  x: [10, 12],
  y: [10, 12],
  w: [100, 104],
  h: [20, 40],
  text: ["Label", "Lobel"],
  size: [14, 16],
  color: [0x111111ff, 0x222222ff],
  weight: [400, 700],
  italic: [false, true],
  letterSpacing: [0, 1],
  height: [1.2, 1.5],
  decoration: ["underline", "overline"],
  overflow: ["clip", "ellipsis"],
  align: ["center", "end"],
  maxLines: [1, 2],
  softWrap: [false, undefined],
  families: [["Noto Sans"], ["Noto Serif"]],
  mirror: [false, true],
  spans: [[{ text: "Label" }], [{ text: "Label", italic: true }]],
  opacity: [0.5, 0.75],
  clips: [[clip], [{ ...clip, h: 100 }]],
  turn: [
    [1, 0, 0, 1, 0, 0],
    [-1, 0, 0, 1, 120, 0],
  ],
  z: [1, 2],
};

/** A device frame with every field, and another value for each, as `rect`. */
const frame: { readonly [K in keyof Required<FrameSpec>]: readonly [FrameSpec[K], FrameSpec[K]] } = {
  kind: ["frame", "frame"],
  id: ["f", "f"],
  name: ["Home", "Start"],
  x: [10, 12],
  y: [10, 12],
  w: [100, 104],
  h: [50, 54],
  radius: [4, 8],
  fill: [0xffffffff, 0xeeeeeeff],
  stroke: [
    { color: 0x222222ff, width: 1 },
    { color: 0x222222ff, width: 2 },
  ],
  shadow: [false, true],
  z: [1, 2],
};

type Values = Readonly<Record<string, readonly [unknown, unknown]>>;

/** The item with the first value of every field. */
const first = (values: Values): Record<string, unknown> =>
  Object.fromEntries(Object.entries(values).map(([k, [v]]) => [k, v]));

const item = (spec: Record<string, unknown>): ItemSpec => spec as unknown as ItemSpec;

/** The fields that say where a box is, whose change may damage the moved edges alone, and what never changes. */
const PLACE = new Set(["kind", "id", "x", "y", "w", "h"]);

describe("[STU-121] an item that changed in how it is painted is redrawn where it was and is", () => {
  for (const [name, values] of Object.entries({ rect, text: label, frame } as unknown as Record<string, Values>)) {
    for (const [field, [, other]] of Object.entries(values).filter(([k]) => !PLACE.has(k))) {
      test(`${name}: ${field}`, () => {
        const full = first(values);
        const changed = { ...full, [field]: other };
        const between = damage(item(full), item(changed));
        expect(covers(between, bounds(item(full)))).toBe(true);
        expect(covers(between, bounds(item(changed)))).toBe(true);
        // The field on its own: added to an item without it, and taken away again.
        const { [field]: _gone, ...without } = full;
        if (name === "rect" && !["radius", "z"].includes(field)) {
          const plain = item({ ...box("r", 10, 10), stroke: undefined, fill: undefined });
          const one = item({ ...plain, [field]: other });
          expect(covers(damage(plain, one), bounds(one))).toBe(true);
          expect(covers(damage(one, plain), bounds(one))).toBe(true);
          expect(damage(item(without), item(full)).length).toBeGreaterThan(0);
        }
      });
    }
  }

  test("the scene redraws a box whose corners, opacity, shadow, gradient, arc or clip alone changed", () => {
    for (const field of ["radii", "opacity", "shadows", "gradient", "arc", "clips"] as const) {
      const scene = new Scene();
      const before = { ...box("a", 0, 0), [field]: rect[field][0] } as RectSpec;
      scene.apply([{ op: "add", item: before }]);
      scene.drainDirty(() => undefined);
      scene.apply([{ op: "replace", item: { ...before, [field]: rect[field][1] } as RectSpec }]);
      const dirty: Rect[] = [];
      scene.drainDirty((r) => dirty.push({ ...r }));
      expect([field, covers(dirty, bounds(before))]).toEqual([field, true]);
    }
  });

  test("an equal item under new objects damages nothing", () => {
    for (const values of [rect, label, frame] as unknown as Values[]) {
      const full = item(first(values));
      expect(damage(full, structuredClone(full))).toEqual([]);
      // A field set to nothing is a field that is not there.
      expect(damage(box("a", 0, 0), item({ ...box("a", 0, 0), opacity: undefined }))).toEqual([]);
    }
  });

  test("a change of look damages the item and no more", () => {
    const old = { ...box("a", 10, 10), radii: corners } as RectSpec;
    const next = { ...old, radii: [9, 9, 9, 9] } as RectSpec;
    expect(damage(old, next)).toEqual([bounds(old), bounds(next)]);
    expect(damage(text("t", 0, 0), { ...text("t", 0, 0), italic: true })).toEqual([
      bounds(text("t", 0, 0)),
      bounds(text("t", 0, 0)),
    ]);
  });
});

describe("[STU-121] a painted box whose edge moved", () => {
  const page: RectSpec = { kind: "rect", id: "p", x: 0, y: 0, w: 300, h: 600, radius: 0, fill: 0xffffffff, z: 1 };

  test("redraws a strip as wide as its border and corners round that edge", () => {
    const clipped = {
      ...page,
      clips: [clip],
      radii: [0, 0, 20, 20],
      sides: { bottom: { color: 255, width: 8 } },
    } as const;
    // 8 of border, 20 of corner and 1 for antialiasing either side of the moved foot.
    expect(damage(clipped, { ...clipped, h: 640 })).toEqual([{ l: -29, t: 571, r: 329, b: 669 }]);
    // A painted border lies inside its box, all of its width.
    const lined = { ...page, clips: [clip], stroke: { color: 255, width: 10 } };
    const [strip] = damage(lined, { ...lined, w: 330 });
    expect(strip?.l).toBeLessThanOrEqual(290);
  });

  test("is redrawn whole when what it paints follows its size", () => {
    const whole: readonly Partial<RectSpec>[] = [
      { oval: true },
      { arc: { start: 0, sweep: 90 } },
      { image: "asset:a", imageFit: { fit: "cover", alignX: 0, alignY: 0 } },
      { image: "asset:a" },
      { shadows: [shadow] },
      { shadow: true },
      { stroke: { color: 255, width: 1, dash: 4 } },
      // Corners that do not fit are scaled down with the box, all four of them.
      { radii: [400, 400, 400, 400] },
    ];
    for (const paint of whole) {
      const old = { ...page, ...paint };
      const next = { ...old, h: 640 };
      expect(damage(old, next)).toEqual([bounds(old), bounds(next)]);
    }
  });
});

describe("[STU-005] the shadows a widget paints", () => {
  const card: RectSpec = {
    ...box("c", 100, 100),
    stroke: undefined,
    shadows: [{ ...shadow, dx: 3, dy: 8, spread: 1 }],
  } as never;

  test("are inside its bounds, as far as their blur reaches", () => {
    const reach = 3 * blurSigma(6) + 1;
    const b = bounds(card);
    expect(b.l).toBeCloseTo(100 + 3 - reach, 9);
    expect(b.t).toBeCloseTo(100 + 8 - reach, 9);
    expect(b.r).toBeCloseTo(200 + 3 + reach, 9);
    expect(b.b).toBeCloseTo(150 + 8 + reach, 9);
    // A shadow that stays under its box leaves the bounds the box's.
    const under = { ...card, shadows: [{ ...shadow, blur: 0, dy: 0, spread: -4 }] };
    expect(bounds(under)).toEqual({ l: 100, t: 100, r: 200, b: 150 });
    // Neither the soft shadow of a plugin's box nor a device frame's changed.
    expect(bounds({ ...box("s", 0, 0), shadow: true }).b).toBe(50.5 + SOFT_SHADOW_MARGIN);
    expect(bounds(item(first({ ...frame, shadow: [true, true] }))).l).toBe(9.5 - SHADOW_MARGIN);
  });

  test("are redrawn where they were and where they are", () => {
    const flat = { ...card, shadows: undefined } as never as RectSpec;
    expect(covers(damage(card, flat), bounds(card))).toBe(true);
    expect(covers(damage(flat, card), bounds(card))).toBe(true);
  });

  test("are not part of what a click hits", () => {
    const hits = new HitIndex();
    hits.apply([{ op: "add", item: card }]);
    expect(hits.hitPoint(150, 155)).toEqual([]);
    expect(hits.hitPoint(150, 145)).toEqual(["c"]);
    expect(hits.shapeOf("c", makeRect(0, 0, 0, 0))).toEqual({ l: 100, t: 100, r: 200, b: 150 });
    expect(hits.hitRect(makeRect(120, 155, 130, 160))).toEqual([]);
    // Nor when the card is turned.
    hits.apply([{ op: "replace", item: { ...card, turn: [-1, 0, 0, 1, 300, 0] } }]);
    expect(hits.hitPoint(150, 155)).toEqual([]);
    expect(hits.hitPoint(150, 145)).toEqual(["c"]);
    expect(hits.shapeOf("c", makeRect(0, 0, 0, 0))).toEqual({ l: 100, t: 100, r: 200, b: 150 });
  });
});
