// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * `IconButton` and `FloatingActionButton` as the layout builds them (STU-005): an icon button from its own sizes with
 * its `style` over them, as `IconButton.build` merges them; a floating action button by its kind — extended when it
 * has a label, small when `mini` — with its icon at the size the button gives it.
 */

import { BoxConstraints } from "../flutter/constraints.ts";
import type { EdgeInsets } from "../flutter/geometry.ts";
import { buildButton, buildFab, type FabKind } from "../flutter/material/buttons.ts";
import { VisualDensity } from "../flutter/material/theme.ts";
import type { RenderBox } from "../flutter/render-box.ts";
import { resolveState, type WidgetStateName } from "../paint/widget-state.ts";
import { density, type MaterialContext, style, tapTarget } from "./material-scene.ts";
import { alignment, padding, type SceneNode } from "./scene.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

const childAt = (node: SceneNode, name: string): SceneNode | undefined =>
  node.children?.find((c) => (c.slot ?? "child") === name);

/** `child` with the icon size its button gives an `Icon` that sets none. */
function sized(child: SceneNode, size: number | undefined): SceneNode {
  return size === undefined || child.type !== "Icon" || child.props["size"] !== undefined
    ? child
    : { ...child, props: { ...child.props, size } };
}

/** An icon button's effective sizes: its `style`'s value for its states, else its own prop, else unset. */
function iconButtonStyle(props: Obj) {
  const states = new Set<WidgetStateName>();
  if (props["enabled"] === false) {
    states.add("disabled");
  }
  if (props["isSelected"] === true) {
    states.add("selected");
  }
  const own = isObj(props["style"]) ? props["style"] : {};
  return (name: string, plain: string = name): unknown => resolveState(own[name], states) ?? props[plain];
}

/** A size as `{width, height}`. */
function sizeOf(value: unknown, fallback: number): { width: number; height: number } {
  const own = isObj(value) ? value : {};
  return { width: num(own["width"]) ?? fallback, height: num(own["height"]) ?? fallback };
}

/** The container's constraints: the style's minimum and maximum sizes, else the `constraints` prop, else 40 square. */
function iconButtonSize(value: (name: string, plain?: string) => unknown): BoxConstraints | undefined {
  const own = value("constraints");
  const box = isObj(own) ? own : {};
  const minimum = value("minimumSize", "");
  const maximum = value("maximumSize", "");
  if (own === undefined && minimum === undefined && maximum === undefined) {
    return undefined;
  }
  const min =
    minimum === undefined
      ? { width: num(box["minWidth"]) ?? 0, height: num(box["minHeight"]) ?? 0 }
      : sizeOf(minimum, 40);
  const max =
    maximum === undefined
      ? {
          width: num(box["maxWidth"]) ?? Number.POSITIVE_INFINITY,
          height: num(box["maxHeight"]) ?? Number.POSITIVE_INFINITY,
        }
      : sizeOf(maximum, Number.POSITIVE_INFINITY);
  if (own === undefined && minimum === undefined) {
    min.width = 40;
    min.height = 40;
  }
  return new BoxConstraints({
    minWidth: Math.min(min.width, max.width),
    maxWidth: max.width,
    minHeight: Math.min(min.height, max.height),
    maxHeight: max.height,
  });
}

/** `IconButton`: its icon (its `selectedIcon` while selected) in an `ButtonStyleButton` of the icon button's sizes. */
export function buildIconButtonNode(node: SceneNode, ctx: MaterialContext): RenderBox {
  const props = node.props;
  const value = iconButtonStyle(props);
  const selected = props["isSelected"] === true ? childAt(node, "selectedIcon") : undefined;
  const icon = selected ?? childAt(node, "child") ?? childAt(node, "icon");
  if (icon === undefined) {
    throw new Error(`node "${node.id}" of type ${node.type} needs a child`);
  }
  const insets = value("padding");
  const size = iconButtonSize(value);
  const at = value("alignment");
  const compact = value("visualDensity");
  const target = value("tapTargetSize", "materialTapTargetSize") ?? props["tapTargetSize"];
  return buildButton({
    kind: "icon",
    label: ctx.build(sized(icon, num(value("iconSize")))),
    tapTargetSize: tapTarget({ tapTargetSize: target }),
    density: compact === undefined ? density(props) : VisualDensity.named(compact),
    textDirection: ctx.direction,
    textScale: ctx.text?.textScaler.textScaleFactor ?? 1,
    ...(insets === undefined ? {} : { padding: padding(insets).resolve(ctx.direction) as EdgeInsets }),
    ...(size === undefined ? {} : { size }),
    ...(at === undefined ? {} : { alignment: alignment(at) }),
  });
}

/** A floating action button's kind: extended with a label, small when `mini`. */
export function fabKind(props: Obj, label: boolean): FabKind {
  if (label) {
    return "extended";
  }
  return props["mini"] === true ? "small" : ((props["kind"] as FabKind | undefined) ?? "regular");
}

/** `FloatingActionButton`, and `.extended` when its `label` slot is filled. */
export function buildFabNode(node: SceneNode, ctx: MaterialContext): RenderBox {
  const props = node.props;
  const label = childAt(node, "label");
  const child = childAt(node, "child");
  const kind = fabKind(props, label !== undefined);
  const text = isObj(props["extendedTextStyle"]) ? props["extendedTextStyle"] : {};
  const spacing = num(props["extendedIconLabelSpacing"]);
  const around = props["extendedPadding"];
  // An extended button that is not `isExtended` shows its icon alone, in the extended padding.
  const shown = label !== undefined && props["isExtended"] !== false ? label : undefined;
  return buildFab({
    kind,
    child: child === undefined ? null : ctx.build(sized(child, kind === "large" ? 36 : undefined)),
    label: shown === undefined ? null : ctx.build(shown, { ...style("labelLarge"), ...text }),
    tapTargetSize: tapTarget(props),
    textDirection: ctx.direction,
    ...(spacing === undefined ? {} : { spacing }),
    ...(around === undefined ? {} : { padding: padding(around).resolve(ctx.direction) as EdgeInsets }),
  });
}
