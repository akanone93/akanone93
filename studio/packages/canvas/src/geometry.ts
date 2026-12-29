// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Axis-aligned rectangles in world or device units. Rectangles are mutable
 * so the draw path can reuse them instead of allocating per frame.
 */

import type { TurnSpec } from "./protocol.ts";

/** A rectangle by its edges: left, top, right, bottom. */
export interface Rect {
  l: number;
  t: number;
  r: number;
  b: number;
}

/** A new rectangle from its edges. */
export function makeRect(l: number, t: number, r: number, b: number): Rect {
  return { l, t, r, b };
}

/** Sets `out` to the given edges and returns it. */
export function setRect(out: Rect, l: number, t: number, r: number, b: number): Rect {
  out.l = l;
  out.t = t;
  out.r = r;
  out.b = b;
  return out;
}

/** A copy of `rect`. */
export function copyRect(rect: Rect): Rect {
  return { l: rect.l, t: rect.t, r: rect.r, b: rect.b };
}

/** Whether `a` and `b` overlap with a non-empty area. */
export function intersects(a: Rect, b: Rect): boolean {
  return a.l < b.r && b.l < a.r && a.t < b.b && b.t < a.b;
}

/** Grows `target` to also cover `other`, and returns it. */
export function unionInto(target: Rect, other: Rect): Rect {
  return setRect(
    target,
    Math.min(target.l, other.l),
    Math.min(target.t, other.t),
    Math.max(target.r, other.r),
    Math.max(target.b, other.b),
  );
}

/** Sets `out` to the overlap of `a` and `b`; false when they do not overlap. */
export function intersectInto(out: Rect, a: Rect, b: Rect): boolean {
  setRect(out, Math.max(a.l, b.l), Math.max(a.t, b.t), Math.min(a.r, b.r), Math.min(a.b, b.b));
  return out.l < out.r && out.t < out.b;
}

/** Where `turn` takes the point (`x`, `y`). */
export function turnPoint([a, b, c, d, tx, ty]: TurnSpec, x: number, y: number): [number, number] {
  return [a * x + c * y + tx, b * x + d * y + ty];
}

/** The turn that undoes `turn`: it takes a world point to the upright coordinates of what is under `turn`. */
export function undoTurn([a, b, c, d, tx, ty]: TurnSpec): TurnSpec {
  const det = a * d - b * c;
  return [d / det, -b / det, -c / det, a / det, (c * ty - d * tx) / det, (b * tx - a * ty) / det];
}

/** Sets `rect` to the upright bounds of where `turn` takes it, and returns it; kept without a turn. */
export function turnBounds(rect: Rect, turn: TurnSpec | undefined): Rect {
  if (turn === undefined) {
    return rect;
  }
  const [a, b, c, d, tx, ty] = turn;
  const { l, t, r, b: foot } = rect;
  return setRect(
    rect,
    Math.min(a * l, a * r) + Math.min(c * t, c * foot) + tx,
    Math.min(b * l, b * r) + Math.min(d * t, d * foot) + ty,
    Math.max(a * l, a * r) + Math.max(c * t, c * foot) + tx,
    Math.max(b * l, b * r) + Math.max(d * t, d * foot) + ty,
  );
}

/** `turn` for what it turns moved by `dx`, `dy`, together with where the turn takes it. */
export function moveTurn([a, b, c, d, tx, ty]: TurnSpec, dx: number, dy: number): TurnSpec {
  return [a, b, c, d, tx + dx - a * dx - c * dy, ty + dy - b * dx - d * dy];
}
