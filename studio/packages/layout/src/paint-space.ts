// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Where a node of a laid-out render tree is painted (STU-005). The canvas draws upright boxes, so a node's place is an
 * upright box and, below a paint transform that rotates, skews or mirrors (`Transform.rotate`, `Transform.flip`), a
 * turn: the matrix the canvas draws the box, its text and its clips under. Offsets and scales go into the box.
 */

import { Affine, isPaintTransformer } from "./flutter/matrix.ts";
import type { RenderObject } from "./flutter/object.ts";
import { RenderBox } from "./flutter/render-box.ts";
import { providesChildPaintOffset } from "./flutter/sliver.ts";

/**
 * A turn as six numbers: it maps (x, y) to (a·x + c·y + tx, b·x + d·y + ty). Plain data, since a laid-out screen
 * travels to the canvas in a message.
 */
export type Turn = readonly [a: number, b: number, c: number, d: number, tx: number, ty: number];

/** Below this a rotation is a rounding error: a whole turn (`2π`) leaves its child upright. */
const UPRIGHT = 1e-9;

/** Whether `m` is without perspective and can be undone. */
function invertible(m: Affine): boolean {
  const det = m.a * m.d - m.b * m.c;
  return m.p === 0 && m.q === 0 && m.w === 1 && Math.abs(det) > Number.EPSILON;
}

/** The matrix that undoes the invertible `m`. */
function inverse(m: Affine): Affine {
  const det = m.a * m.d - m.b * m.c;
  return new Affine(
    m.d / det,
    -m.b / det,
    -m.c / det,
    m.a / det,
    (m.c * m.ty - m.d * m.tx) / det,
    (m.b * m.tx - m.a * m.ty) / det,
  );
}

/** Whether `m` leaves an upright box upright and unmirrored: it only moves and scales. */
function upright(m: Affine): boolean {
  return Math.abs(m.b) < UPRIGHT && Math.abs(m.c) < UPRIGHT && m.a >= 0 && m.d >= 0;
}

/** The transform from `child`'s coordinates to those of its parent `node`. */
export function childTransform(node: RenderObject, child: RenderObject): Affine {
  // A paint transform replaces the child's offset (RenderObject.applyPaintTransform); a sliver parent places its
  // children by their paint offset.
  if (isPaintTransformer(node)) {
    return node.paintTransformOf(child);
  }
  const offset = providesChildPaintOffset(node) ? node.childPaintOffset(child) : RenderBox.offsetOf(child);
  return Affine.translation(offset.dx, offset.dy);
}

/** The coordinates of a node: `box` takes them to upright boxes, `turn` takes those to where the root shows them. */
export class PaintSpace {
  /** The root's space for the canvas: what turns a child goes into its turn. */
  static readonly canvas = new PaintSpace(Affine.identity, null, true);
  /** The root's space for a golden: every transform goes into the box, whose corners then say where it lies. */
  static readonly corners = new PaintSpace(Affine.identity, null, false);

  private constructor(
    readonly box: Affine,
    private readonly matrix: Affine | null,
    private readonly turns: boolean,
  ) {}

  /**
   * The space of a child placed by `local`. A transform that turns its child goes into the turn whole, its scale too,
   * and the child keeps the box it was laid out in; one with perspective or that shrinks to nothing never does.
   */
  child(local: Affine): PaintSpace {
    if (!this.turns || upright(local) || !invertible(local) || !invertible(this.box)) {
      return new PaintSpace(this.box.multiply(local), this.matrix, this.turns);
    }
    const about = this.box.multiply(local).multiply(inverse(this.box));
    return new PaintSpace(this.box, this.matrix === null ? about : this.matrix.multiply(about), true);
  }

  /** Whether the step to the child space `child` went into the turn rather than into the box. */
  turnsInto(child: PaintSpace): boolean {
    return child.matrix !== this.matrix;
  }

  /** The turn boxes in this space are drawn under; undefined where they are drawn upright. */
  get turn(): Turn | undefined {
    const m = this.matrix;
    return m === null ? undefined : [m.a, m.b, m.c, m.d, m.tx, m.ty];
  }
}
