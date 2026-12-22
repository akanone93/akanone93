// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The Material leaf widgets of the layout conformance scenes (STU-005, S4.6):
 * selection controls, dividers, progress indicators, avatars, cards and
 * badges. Each is a box of the size its Flutter widget lays out to, which the
 * goldens of `material-leaves` and `material-chips-action-choice` check.
 */

import { BoxConstraints } from "../flutter/constraints.ts";
import { Alignment, EdgeInsets } from "../flutter/geometry.ts";
import {
  kMinInteractiveDimension,
  MaterialTapTargetSize,
  m3TextStyle,
  VisualDensity,
} from "../flutter/material/theme.ts";
import { RenderConstrainedBox } from "../flutter/proxy-box.ts";
import type { RenderBox } from "../flutter/render-box.ts";
import { RenderPadding, RenderPositionedBox } from "../flutter/shifted-box.ts";
import { TextScaledBox } from "../measured-text.ts";
import { type MaterialContext, style } from "./material-scene.ts";
import { padding, type SceneNode } from "./scene.ts";

type LeafBuilder = (node: SceneNode, ctx: MaterialContext) => RenderBox;

/** A prop that is a number, else `fallback`. */
function number(node: SceneNode, name: string, fallback: number): number {
  const value = node.props[name];
  return typeof value === "number" ? value : fallback;
}

function tight(width: number, height: number): RenderBox {
  return new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width, height }) });
}

/** The side of a selection control's tap target: 48 padded, 40 shrink-wrapped, less the density's adjustment. */
function targetSide(node: SceneNode): number {
  const shrink =
    node.props["tapTargetSize"] === "shrinkWrap" ? MaterialTapTargetSize.shrinkWrap : MaterialTapTargetSize.padded;
  const density = VisualDensity.named(node.props["density"]);
  const base = shrink === MaterialTapTargetSize.shrinkWrap ? kMinInteractiveDimension - 8 : kMinInteractiveDimension;
  return base + density.baseSizeAdjustmentX;
}

/** A box as wide (`axis` horizontal) or as high as its constraints allow and `thickness` across. */
function expanding(axis: "horizontal" | "vertical", across: number): RenderBox {
  return new RenderConstrainedBox({
    additionalConstraints:
      axis === "horizontal"
        ? new BoxConstraints({ minWidth: Number.POSITIVE_INFINITY, minHeight: across, maxHeight: across })
        : new BoxConstraints({ minHeight: Number.POSITIVE_INFINITY, minWidth: across, maxWidth: across }),
  });
}

const selection: LeafBuilder = (node) => {
  const side = targetSide(node);
  return tight(side, side);
};

/** `Switch`: 60 by 48 padded. */
const switchControl: LeafBuilder = (node) =>
  tight(
    60 + VisualDensity.named(node.props["density"]).baseSizeAdjustmentX,
    node.props["tapTargetSize"] === "shrinkWrap" ? 40 : 48,
  );

/**
 * A `SearchBar`, and the bar that opens a `SearchAnchor`'s view: 56 high, or as high as its line of `bodyLarge` where a
 * text scale takes that past 56.
 */
const searchBar: LeafBuilder = (_node, ctx) => {
  const scale = ctx.text?.textScaler.textScaleFactor ?? 1;
  const { fontSize, height } = m3TextStyle("bodyLarge");
  const line = (fontSize ?? 16) * (height ?? 1.5) * scale;
  return new TextScaledBox(
    new BoxConstraints({ minWidth: 360, maxWidth: 800, minHeight: 56 }),
    scale,
    expanding("horizontal", Math.max(56, line)),
  );
};

/** The leaf builders, merged into the Material composites. */
export const leafBuilders: Readonly<Record<string, LeafBuilder>> = {
  // `BackButton` and `CloseButton` are `IconButton`s: 48 by 48.
  BackButton: () => tight(kMinInteractiveDimension, kMinInteractiveDimension),
  CloseButton: () => tight(kMinInteractiveDimension, kMinInteractiveDimension),
  // M3 `SearchBar`: 56 high, 360 to 800 wide, as wide as its parent allows.
  SearchBar: searchBar,
  SearchAnchor: searchBar,
  // A `BottomNavigationBar` is 58 high: the bar's 56 and its 2-px border.
  BottomNavigationBar: () => expanding("horizontal", 58),
  // A slider is as wide as it may be and 48 high (its tap target).
  Slider: () => expanding("horizontal", kMinInteractiveDimension),
  RangeSlider: () => expanding("horizontal", kMinInteractiveDimension),
  Checkbox: selection,
  Radio: selection,
  Switch: switchControl,
  Divider: (node) => expanding("horizontal", number(node, "height", 16)),
  VerticalDivider: (node) => expanding("vertical", number(node, "width", 16)),
  /** A circle of the radius, its child (initials, an icon) centred in it as Flutter's avatar centres it. */
  CircleAvatar: (node, ctx) => {
    const side = 2 * number(node, "radius", 20);
    const child = node.children?.find((c) => (c.slot ?? "child") === "child");
    return new RenderConstrainedBox({
      additionalConstraints: BoxConstraints.tightFor({ width: side, height: side }),
      child:
        child === undefined
          ? null
          : new RenderPositionedBox({ alignment: Alignment.center, child: ctx.build(child, style("titleMedium")) }),
    });
  },
  CircularProgressIndicator: () =>
    new RenderConstrainedBox({ additionalConstraints: new BoxConstraints({ minWidth: 36, minHeight: 36 }) }),
  LinearProgressIndicator: (node) => expanding("horizontal", number(node, "minHeight", 4)),
  Card: (node, ctx) => {
    const child = node.children?.find((c) => (c.slot ?? "child") === "child");
    const margin = node.props["margin"];
    return new RenderPadding({
      padding: margin === undefined ? EdgeInsets.all(4) : padding(margin),
      textDirection: ctx.direction,
      child: child === undefined ? null : ctx.build(child),
    });
  },
  /**
   * A badge's box is its child's: the label is positioned over it without taking space. Without a child it is the
   * badge alone, as Flutter's `Badge` returns it: a pill `largeSize` high and at least as wide, padded 4 across, its
   * label centred in `labelSmall`; without a label a `smallSize` dot (build log row 138).
   */
  Badge: (node, ctx) => {
    const child = node.children?.find((c) => (c.slot ?? "child") === "child");
    if (child !== undefined) {
      // A box of its own, so the badge and its child each keep their rect.
      return new RenderPadding({ padding: EdgeInsets.zero, textDirection: ctx.direction, child: ctx.build(child) });
    }
    const label = node.children?.find((c) => c.slot === "label");
    if (label === undefined) {
      const dot = number(node, "smallSize", 6);
      return tight(dot, dot);
    }
    const side = number(node, "largeSize", 16);
    return new RenderConstrainedBox({
      additionalConstraints: new BoxConstraints({ minWidth: side, minHeight: side, maxHeight: side }),
      child: new RenderPadding({
        padding: EdgeInsets.symmetric({ horizontal: 4 }),
        textDirection: ctx.direction,
        child: new RenderPositionedBox({
          alignment: Alignment.center,
          widthFactor: 1,
          child: ctx.build(label, style("labelSmall")),
        }),
      }),
    });
  },
};
