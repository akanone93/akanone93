// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What the stars and the quantity stepper of the commerce components paint (STU-005), as `plux_components` builds them:
 * `RatingBar`'s 20 px stars in halves, `RatingInput`'s star buttons 48 px apart, and `QuantityStepper`'s two filled
 * tonal icon buttons around the quantity.
 */

import type { PaintText, PartsPaint, PlacedGlyph } from "./fields.ts";
import { type BoxPaint, type PaintTheme, type Rect, type Rgba, roleColor } from "./paint.ts";
import { M3_TYPE_SCALE, typeScaleOf } from "./text-style.ts";

/** The widgets this module paints. */
export const COMMERCE_TYPES: ReadonlySet<string> = new Set(["RatingBar", "RatingInput", "QuantityStepper"]);

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown, fallback: number): number => (typeof v === "number" && Number.isFinite(v) ? v : fallback);
const clamp = (v: number, low: number, high: number) => Math.min(Math.max(v, low), high);

interface Node {
  readonly type?: string;
  readonly props?: Obj;
  readonly events?: unknown;
}

/** The part of `r` `width` wide at `start` from the row's start edge (its right in right-to-left). */
const across = (r: Rect, theme: PaintTheme, start: number, width: number): number =>
  theme.rtl === true ? r.x + r.w - start - width : r.x + start;

const glyph = (name: string, color: Rgba, size: number, x: number, r: Rect): PlacedGlyph => ({
  name,
  set: "material",
  color,
  size,
  x,
  y: r.y + (r.h - size) / 2,
  w: size,
  h: size,
});

/** `max` stars, each in a `cell` with a `size` icon: full up to `value`, a half one, else its outline. */
function stars(props: Obj, r: Rect, theme: PaintTheme, value: number, cell: number, size: number): PartsPaint {
  const max = clamp(Math.trunc(num(props["max"], 5)), 1, 10);
  const half = Math.round(clamp(value, 0, max) * 2) / 2;
  const glyphs = Array.from({ length: max }, (_, i) => {
    const name = half >= i + 1 ? "star" : half >= i + 0.5 ? "star_half" : "star_border";
    return glyph(name, roleColor(theme, "primary"), size, across(r, theme, i * cell, cell) + (cell - size) / 2, r);
  });
  return { boxes: [], texts: [], glyphs };
}

/** The quantity between a decrease and an increase button; a button that can do nothing is disabled. */
function stepper(node: Node, r: Rect, theme: PaintTheme): PartsPaint {
  const props = node.props ?? {};
  const min = num(props["min"], 0);
  const high = Math.max(num(props["max"], 99), min);
  const value = clamp(num(props["value"], 1), min, high);
  const acts = isObj(node.events) && node.events["onChanged"] !== undefined;
  const faded = (alpha: number) => ((roleColor(theme, "onSurface") & 0xffffff00) | alpha) >>> 0;
  const boxes: BoxPaint[] = [];
  const glyphs: PlacedGlyph[] = [];
  const button = (name: string, start: number, on: boolean) => {
    const x = across(r, theme, start, 48);
    const fill = on ? roleColor(theme, "secondaryContainer") : faded(0x1f);
    boxes.push({ x: x + 4, y: r.y + (r.h - 40) / 2, w: 40, h: 40, oval: true, fill });
    glyphs.push(glyph(name, on ? roleColor(theme, "onSecondaryContainer") : faded(0x61), 24, x + 12, r));
  };
  button("remove", 0, acts && value > min);
  button("add", r.w - 48, acts && value < high);
  const style = typeScaleOf(theme).titleMedium ?? M3_TYPE_SCALE.titleMedium;
  const texts: PaintText[] = [
    {
      text: String(value),
      x: r.x + 48,
      y: r.y + (r.h - style.size * style.height) / 2,
      w: r.w - 96,
      align: "center",
      color: roleColor(theme, "onSurface"),
      style: { ...style, italic: false },
    },
  ];
  return { boxes, texts, glyphs };
}

/** The parts of a `RatingBar`, `RatingInput` or `QuantityStepper`; undefined for any other widget. */
export function commercePaint(node: Node, r: Rect, theme: PaintTheme): PartsPaint | undefined {
  const props = node.props ?? {};
  switch (node.type) {
    case "RatingBar":
      return stars(props, r, theme, num(props["value"], 0), 20, 20);
    case "RatingInput":
      return stars(props, r, theme, Math.trunc(num(props["value"], 0)), 48, 24);
    case "QuantityStepper":
      return stepper(node, r, theme);
    default:
      return undefined;
  }
}
