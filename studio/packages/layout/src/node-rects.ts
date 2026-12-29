// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Global rectangles of a laid-out render tree, keyed by Plux node ID. The
 * layout conformance suite (STU-005) compares exactly these against goldens
 * captured from Flutter on a device.
 */

import { Offset } from "./flutter/geometry.ts";
import type { RenderObject } from "./flutter/object.ts";
import { RenderParagraph } from "./flutter/paragraph.ts";
import { RenderBox, TextBaseline } from "./flutter/render-box.ts";
import { RenderSliver } from "./flutter/sliver.ts";
import { RenderTable } from "./flutter/table.ts";
import { childTransform, PaintSpace, type Turn } from "./paint-space.ts";

/** A rectangle in logical pixels relative to the root's origin. */
export interface NodeRect {
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

/** A layout golden: the rect of every identified node of one scene under one configuration. */
export interface LayoutGolden {
  /** The Flutter framework revision the golden was captured with. */
  flutterRevision: string;
  /** The scene's name. */
  scene: string;
  /** The frame's logical size and its device pixel ratio. */
  frame: { width: number; height: number; devicePixelRatio: number };
  /** The BCP 47 locale the scene was rendered in. */
  locale: string;
  /** The text scale factor. */
  textScale: number;
  /** `[x, y, width, height]` per Plux node ID, in logical pixels. */
  rects: Record<string, [number, number, number, number]>;
  /** Alphabetic baseline distance from the top of each Text node, in logical pixels (absent without Text). */
  baselines?: Record<string, number>;
}

/** Where the canvas draws a node: an upright rect and, where a paint transform turns it, the turn it is drawn under. */
export interface PlacedRect extends NodeRect {
  readonly turn?: Turn;
}

/** Where `r`, a rectangle in a node's coordinates, lies in `space`: like WidgetTester.getRect, by two corners. */
function rectIn(space: PaintSpace, r: NodeRect): PlacedRect {
  const a = space.box.apply(new Offset(r.x, r.y));
  const b = space.box.apply(new Offset(r.x + r.w, r.y + r.h));
  const { turn } = space;
  return {
    x: Math.min(a.dx, b.dx),
    y: Math.min(a.dy, b.dy),
    w: Math.abs(b.dx - a.dx),
    h: Math.abs(b.dy - a.dy),
    ...(turn === undefined ? {} : { turn }),
  };
}

/** The rect of every identified node under `root`, `space` being the root's own. */
function rectsIn(root: RenderObject, space: PaintSpace): Map<string, PlacedRect> {
  const rects = new Map<string, PlacedRect>();
  const place = (id: string, rect: PlacedRect): void => {
    if (rects.has(id)) {
      throw new Error(`duplicate debugId "${id}" in the render tree`);
    }
    rects.set(id, rect);
  };
  const visit = (node: RenderObject, at: PaintSpace): void => {
    if (node.debugId !== null && node instanceof RenderSliver && node.geometry !== null) {
      // A sliver has no size: its rect is its paint area, as Flutter's golden writer measures it.
      const { width: w, height: h } = node.paintBounds;
      place(node.debugId, { ...rectIn(at, { x: 0, y: 0, w: 0, h: 0 }), w, h });
    }
    if (node.debugId !== null && node instanceof RenderBox && node.hasSize) {
      place(node.debugId, rectIn(at, { x: 0, y: 0, w: node.size.width, h: node.size.height }));
    }
    if (node instanceof RenderTable) {
      // A table's inner border lines, which it names for the painter when asked to (none otherwise).
      for (const [id, r] of node.namedRects()) {
        rects.set(id, rectIn(at, r));
      }
    }
    node.visitChildren((child) => visit(child, at.child(childTransform(node, child))));
  };
  visit(root, space);
  return rects;
}

/**
 * Walks the tree from `root` and returns the global rect of every laid-out
 * box or sliver with a [RenderObject.debugId]. A box's position is its corners carried
 * through the [BoxParentData] offsets (a sliver parent's child paint offsets) and paint
 * transforms from `root` down to it; a sliver's rect is its paint area. Throws if two boxes share
 * an ID, since a golden could not tell them apart.
 */
export function globalRects(root: RenderObject): Map<string, NodeRect> {
  return rectsIn(root, PaintSpace.corners);
}

/**
 * The rects of [globalRects] as the canvas draws them (STU-005): the same but for what a paint transform rotates, skews
 * or mirrors, which keeps the upright rect it was laid out in beside its turn.
 */
export function placedRects(root: RenderObject): Map<string, PlacedRect> {
  return rectsIn(root, PaintSpace.canvas);
}

/** [globalRects] in the golden's `rects` shape, with keys sorted for stable output. */
export function goldenRects(root: RenderObject): Record<string, [number, number, number, number]> {
  const rects = globalRects(root);
  const result: Record<string, [number, number, number, number]> = {};
  for (const id of [...rects.keys()].sort()) {
    const rect = rects.get(id);
    if (rect !== undefined) {
      result[id] = [rect.x, rect.y, rect.w, rect.h];
    }
  }
  return result;
}

/** The alphabetic baseline distance from the top of every identified paragraph, keys sorted. */
export function goldenBaselines(root: RenderObject): Record<string, number> {
  const found = new Map<string, number>();
  const visit = (node: RenderObject): void => {
    if (node.debugId !== null && node instanceof RenderParagraph && node.hasSize) {
      found.set(node.debugId, node.getDistanceToBaseline(TextBaseline.alphabetic) ?? Number.NaN);
    }
    node.visitChildren(visit);
  };
  visit(root);
  return Object.fromEntries([...found.keys()].sort().map((id) => [id, found.get(id) ?? Number.NaN]));
}
