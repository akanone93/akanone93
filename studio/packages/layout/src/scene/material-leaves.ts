// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The Material leaf widgets of the layout conformance scenes (STU-005, S4.6):
 * selection controls, dividers, progress indicators, avatars, cards and
 * badges. Each is a box of the size its Flutter widget lays out to, which the
 * goldens of `material-leaves` and `material-chips-action-choice` check.
 */

import { BoxConstraints } from "../flutter/constraints.ts";
import { Alignment, EdgeInsets, type EdgeInsetsGeometry } from "../flutter/geometry.ts";
import {
  kMinInteractiveDimension,
  MaterialTapTargetSize,
  m3TextStyle,
  VisualDensity,
} from "../flutter/material/theme.ts";
import { RenderConstrainedBox } from "../flutter/proxy-box.ts";
import { RenderLimitedBox } from "../flutter/proxy-boxes.ts";
import type { RenderBox } from "../flutter/render-box.ts";
import { RenderPadding, RenderPositionedBox } from "../flutter/shifted-box.ts";
import type { TextStyle } from "../flutter/text-style.ts";
import { TextScaledBox } from "../measured-text.ts";
import { type MaterialContext, materialFontFamily, style } from "./material-scene.ts";
import { padding, type SceneNode } from "./scene.ts";
import { ownFields } from "./tiles.ts";

type LeafBuilder = (node: SceneNode, ctx: MaterialContext) => RenderBox;

/** A prop that is a number, else `fallback`. */
function number(node: SceneNode, name: string, fallback: number): number {
  const value = node.props[name];
  return typeof value === "number" ? value : fallback;
}

function tight(width: number, height: number): RenderBox {
  return new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width, height }) });
}

/** Whether a control's tap target is shrink-wrapped, by its `materialTapTargetSize`. */
const shrinks = (node: SceneNode): boolean =>
  (node.props["materialTapTargetSize"] ?? node.props["tapTargetSize"]) === "shrinkWrap";

/** The side of a selection control's tap target: 48 padded, 40 shrink-wrapped, less the density's adjustment. */
function targetSide(node: SceneNode): number {
  const shrink = shrinks(node) ? MaterialTapTargetSize.shrinkWrap : MaterialTapTargetSize.padded;
  const density = VisualDensity.named(node.props["visualDensity"] ?? node.props["density"]);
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

/** `Switch`: its 52-pixel track with its `padding` (4 each side by default), 48 high, 40 shrink-wrapped. */
const switchControl: LeafBuilder = (node, ctx) => {
  const own = node.props["padding"];
  const insets = own === undefined ? EdgeInsets.symmetric({ horizontal: 4 }) : padding(own).resolve(ctx.direction);
  return tight(52 + insets.horizontal, (shrinks(node) ? 40 : 48) + insets.vertical);
};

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

/** `Badge.padding`: 4 across by default. */
const badgePadding = (value: unknown): EdgeInsetsGeometry =>
  typeof value === "object" && value !== null ? padding(value) : EdgeInsets.symmetric({ horizontal: 4 });

/**
 * A badge's label style: its `textStyle` in place of `labelSmall` (`textStyle ?? defaults.textStyle`), over the role
 * only when it starts from a typography token.
 */
function badgeText(given: unknown, ctx: MaterialContext): TextStyle {
  if (typeof given !== "object" || given === null) {
    return style("labelSmall");
  }
  const themed = "$token" in given || "base" in given;
  const under = themed
    ? style("labelSmall")
    : { fontFamily: materialFontFamily, fontSize: 14, fontWeight: 400, letterSpacing: 0 };
  return { ...under, ...ownFields(given, ctx) };
}

/** A tile is its icon and label box with the selected font size of padding around them, at least 56. */
function bottomNavigationHeight(props: Record<string, unknown>): number {
  const given = (name: string, fallback: number) =>
    typeof props[name] === "number" ? (props[name] as number) : fallback;
  const font = given("selectedFontSize", 14);
  return Math.max(56, font + given("iconSize", 24) + Math.round((font * 10) / 7));
}

/** What a `Container` without a child holds: as much as it may take, unless its constraints are tight. */
function emptyContainer(constraints: BoxConstraints): RenderBox | null {
  return constraints.isTight
    ? null
    : new RenderLimitedBox({
        maxWidth: 0,
        maxHeight: 0,
        child: new RenderConstrainedBox({ additionalConstraints: BoxConstraints.expand() }),
      });
}

/** `CircleAvatar`'s diameter: 40, or between twice its `minRadius` and `maxRadius` (`radius` sets both). */
function avatarConstraints(props: Record<string, unknown>): BoxConstraints {
  const given = (name: string) => (typeof props[name] === "number" ? (props[name] as number) : undefined);
  const radius = given("radius");
  const low = given("minRadius");
  const high = given("maxRadius");
  if (radius === undefined && low === undefined && high === undefined) {
    return BoxConstraints.tightFor({ width: 40, height: 40 });
  }
  const min = 2 * (radius ?? low ?? 0);
  const max = 2 * (radius ?? high ?? Number.POSITIVE_INFINITY);
  return new BoxConstraints({ minWidth: min, minHeight: min, maxWidth: max, maxHeight: max });
}

/** A `BoxConstraints` value: unset minimums are 0, unset maximums unbounded. */
export function boxConstraints(value: unknown): BoxConstraints {
  const sides = typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
  const side = (name: string, unset: number) => (typeof sides[name] === "number" ? sides[name] : unset);
  return new BoxConstraints({
    minWidth: side("minWidth", 0),
    maxWidth: side("maxWidth", Number.POSITIVE_INFINITY),
    minHeight: side("minHeight", 0),
    maxHeight: side("maxHeight", Number.POSITIVE_INFINITY),
  });
}

/** The leaf builders, merged into the Material composites. */
export const leafBuilders: Readonly<Record<string, LeafBuilder>> = {
  // `BackButton` and `CloseButton` are `IconButton`s: 48 by 48.
  BackButton: () => tight(kMinInteractiveDimension, kMinInteractiveDimension),
  CloseButton: () => tight(kMinInteractiveDimension, kMinInteractiveDimension),
  // M3 `SearchBar`: 56 high, 360 to 800 wide, as wide as its parent allows.
  SearchBar: searchBar,
  SearchAnchor: searchBar,
  // A `BottomNavigationBar` is as high as its tiles; `paint/bottom-nav.ts` draws them.
  BottomNavigationBar: (node) => expanding("horizontal", bottomNavigationHeight(node.props)),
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
    const child = node.children?.find((c) => (c.slot ?? "child") === "child");
    const constraints = avatarConstraints(node.props);
    return new RenderConstrainedBox({
      additionalConstraints: constraints,
      child:
        child === undefined
          ? emptyContainer(constraints)
          : new RenderPositionedBox({ alignment: Alignment.center, child: ctx.build(child, style("titleMedium")) }),
    });
  },
  /** Its `constraints` (at least 36 square by default), inside its `padding`. */
  CircularProgressIndicator: (node, ctx) => {
    const own = node.props["constraints"];
    const box = new RenderConstrainedBox({
      additionalConstraints:
        own === undefined ? new BoxConstraints({ minWidth: 36, minHeight: 36 }) : boxConstraints(own),
    });
    const around = node.props["padding"];
    return around === undefined
      ? box
      : new RenderPadding({ padding: padding(around), textDirection: ctx.direction, child: box });
  },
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
      additionalConstraints: new BoxConstraints({ minWidth: side, minHeight: side }),
      child: new RenderPadding({
        padding: badgePadding(node.props["padding"]),
        textDirection: ctx.direction,
        child: new RenderPositionedBox({
          alignment: Alignment.center,
          widthFactor: 1,
          heightFactor: 1,
          child: ctx.build(label, badgeText(node.props["textStyle"], ctx)),
        }),
      }),
    });
  },
};
