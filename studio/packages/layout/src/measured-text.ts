// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What the texts of a laid-out screen were measured at, for the canvas to draw them at (A11Y-005, STU-006, build log
 * rows 514 and 516). A text's style names its unscaled size; its paragraph also has the text scale where it sits — an app bar's
 * title stops at 1.34, a Cupertino bar's sooner — and the lines a component limits it to. Both are read from the
 * paragraph that was laid out, so drawing never works them out a second time. An icon with `applyTextScaling` is
 * drawn at the scale its box was sized at in the same way.
 */

import type { BoxConstraints } from "./flutter/constraints.ts";
import type { RenderObject } from "./flutter/object.ts";
import { RenderParagraph, TextOverflow } from "./flutter/paragraph.ts";
import { RenderConstrainedBox } from "./flutter/proxy-box.ts";
import type { RenderBox } from "./flutter/render-box.ts";
import { plainText } from "./flutter/text-style.ts";

/** How a text was measured: its text scale, and the lines it was cut at, when it was limited. */
export interface TextMeasure {
  readonly scale: number;
  readonly lines?: number;
  readonly overflow: `${TextOverflow}`;
  /** Its lines do not wrap and run on past its box: they are cut at the box's edge, not at a word. */
  readonly unwrapped?: true;
}

/**
 * A box sized with the text scale that holds no paragraph to read it from: a segmented button sized to labels it
 * measured and did not keep, an icon that asks for text scaling. `textScale` is the scale it was sized at.
 */
export class TextScaledBox extends RenderConstrainedBox {
  constructor(
    additionalConstraints: BoxConstraints,
    readonly textScale: number,
    child: RenderBox | null = null,
  ) {
    super({ additionalConstraints, child });
  }
}

/** The lines `p` was limited to: its `maxLines`, one for an ellipsis without them, its own breaks when it cannot wrap. */
function linesOf(p: RenderParagraph): number | undefined {
  if (p.maxLines === null && p.overflow === TextOverflow.ellipsis) {
    return 1;
  }
  const own = p.softWrap ? Number.POSITIVE_INFINITY : plainText(p.text).split("\n").length;
  const lines = Math.min(p.maxLines ?? Number.POSITIVE_INFINITY, own);
  return Number.isFinite(lines) ? lines : undefined;
}

/** Whether `p` has more text than its lines hold, or a line longer than its box. */
function exceeds(p: RenderParagraph): boolean {
  return p.textPainter.didExceedMaxLines || p.size.width < p.textPainter.size.width;
}

/** The measure of `p` where the canvas needs it: at a text scale, or past its limit; undefined for any other text. */
function measureOf(p: RenderParagraph): TextMeasure | undefined {
  const scale = p.textScaler.textScaleFactor;
  const lines = linesOf(p);
  const past = exceeds(p);
  if (scale === 1 && (lines === undefined || !past)) {
    return undefined;
  }
  const unwrapped = past && !p.softWrap && p.overflow !== TextOverflow.ellipsis;
  return {
    scale,
    ...(lines === undefined ? {} : { lines }),
    overflow: p.overflow,
    ...(unwrapped ? { unwrapped } : {}),
  };
}

/**
 * The measures of the texts under `view` that are not drawn as their style alone says — laid out at a text scale other
 * than 1, or longer than the lines they are limited to — by id: a named paragraph's own, and for a paragraph without a
 * name (a button's label on a plain screen, a Cupertino field's line) its nearest named owner's.
 */
export function measuredTexts(view: RenderObject): ReadonlyMap<string, TextMeasure> {
  const own = new Map<string, TextMeasure>();
  const owned = new Map<string, TextMeasure>();
  const visit = (node: RenderObject, owner: string | null): void => {
    const id = node.debugId ?? owner;
    const measure = node instanceof RenderParagraph ? measureOf(node) : undefined;
    if (id !== null && measure !== undefined) {
      (node.debugId === null ? owned : own).set(id, measure);
    }
    if (id !== null && node instanceof TextScaledBox && node.textScale !== 1) {
      owned.set(id, { scale: node.textScale, overflow: TextOverflow.clip });
    }
    node.visitChildren((child) => visit(child, id));
  };
  visit(view, null);
  return new Map([...owned, ...own]);
}
