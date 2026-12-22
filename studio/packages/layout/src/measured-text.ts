// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What the texts of a laid-out screen were measured at, for the canvas to draw them at (A11Y-005, STU-006, build log
 * row 514). A text's style names its unscaled size; its paragraph also has the text scale where it sits — an app bar's
 * title stops at 1.34, a Cupertino bar's sooner — and the lines a component limits it to. Both are read from the
 * paragraph that was laid out, so drawing never works them out a second time. An icon with `applyTextScaling` is
 * drawn at the scale its box was sized at in the same way.
 */

import type { BoxConstraints } from "./flutter/constraints.ts";
import type { RenderObject } from "./flutter/object.ts";
import { RenderParagraph, TextOverflow } from "./flutter/paragraph.ts";
import { RenderConstrainedBox } from "./flutter/proxy-box.ts";
import { plainText } from "./flutter/text-style.ts";

/** How a text was measured at a text scale: the scale, and the lines it was cut at, when it was limited. */
export interface TextMeasure {
  readonly scale: number;
  readonly lines?: number;
  readonly overflow: `${TextOverflow}`;
}

/**
 * A box sized with the text scale that holds no paragraph to read it from: a segmented button sized to labels it
 * measured and did not keep, an icon that asks for text scaling. `textScale` is the scale it was sized at.
 */
export class TextScaledBox extends RenderConstrainedBox {
  constructor(
    additionalConstraints: BoxConstraints,
    readonly textScale: number,
  ) {
    super({ additionalConstraints });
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

function measureOf(p: RenderParagraph): TextMeasure {
  const lines = linesOf(p);
  return { scale: p.textScaler.textScaleFactor, ...(lines === undefined ? {} : { lines }), overflow: p.overflow };
}

/**
 * The measures of the texts under `view` laid out at a text scale other than 1, by id: a named paragraph's own, and
 * for a paragraph without a name (a button's label on a plain screen, a Cupertino field's line) its nearest named
 * owner's.
 */
export function measuredTexts(view: RenderObject): ReadonlyMap<string, TextMeasure> {
  const own = new Map<string, TextMeasure>();
  const owned = new Map<string, TextMeasure>();
  const visit = (node: RenderObject, owner: string | null): void => {
    const id = node.debugId ?? owner;
    if (id !== null && node instanceof RenderParagraph && node.textScaler.textScaleFactor !== 1) {
      (node.debugId === null ? owned : own).set(id, measureOf(node));
    }
    if (id !== null && node instanceof TextScaledBox && node.textScale !== 1) {
      owned.set(id, { scale: node.textScale, overflow: TextOverflow.clip });
    }
    node.visitChildren((child) => visit(child, id));
  };
  visit(view, null);
  return new Map([...owned, ...own]);
}
