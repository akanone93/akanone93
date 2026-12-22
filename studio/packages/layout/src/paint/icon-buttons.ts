// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What icon buttons (`IconButton`, `BackButton`, `CloseButton`) and floating action buttons paint (STU-005), with the
 * precedence of Flutter: a button's `style` over its own colour props over the `_*DefaultsM3` roles. A `BackButton` or
 * `CloseButton` without an action still works on the device (it pops the page), so it is never drawn disabled for that.
 */

import {
  type ControlNode,
  controlStates,
  disabledControl,
  type Foreground,
  styledButton,
  styledForeground,
  withAlpha,
} from "./controls.ts";
import {
  type BoxPaint,
  elevationShadows,
  type PaintTheme,
  type Rect,
  resolveColor,
  roleColor,
  shapePaint,
} from "./paint.ts";
import { resolveState } from "./widget-state.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** An icon button's icon colour and size. */
export function iconButtonForeground(node: ControlNode, theme: PaintTheme): Foreground {
  const p = node.props ?? {};
  // The back and close buttons pop the page, and a menu button opens its menu, without an action of their own.
  const disabled = node.type === "IconButton" ? disabledControl(node) : p["enabled"] === false;
  const selected = p["isSelected"] === true;
  const fallback = disabled
    ? (resolveColor(p["disabledColor"], theme) ?? withAlpha(roleColor(theme, "onSurface"), 0x61))
    : (resolveColor(p["color"], theme) ?? roleColor(theme, selected ? "primary" : "onSurfaceVariant"));
  return styledForeground(node, theme, { icon: fallback, iconSize: num(p["iconSize"]) ?? 24 });
}

/**
 * The container of an icon button: nothing by default, and with a `style` its background, outline and shape, as large
 * as its icon in its padding and at least 40 square, centred in the tap target.
 */
export function iconButton(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const style = isObj(node.props?.["style"]) ? node.props["style"] : {};
  const states = controlStates(node);
  const minimum = resolveState(style["minimumSize"], states);
  const least = isObj(minimum) ? minimum : {};
  const w = Math.min(r.w, Math.max(num(least["width"]) ?? 40, 40));
  const h = Math.min(r.h, Math.max(num(least["height"]) ?? 40, 40));
  const box = { x: r.x + (r.w - w) / 2, y: r.y + (r.h - h) / 2, w, h, radii: [h / 2, h / 2, h / 2, h / 2] as const };
  return styledButton(node, theme, box, false);
}

/** A floating action button's icon and label colour (`foregroundColor`) and icon size. */
export function fabForeground(node: ControlNode, theme: PaintTheme): Foreground {
  const color = resolveColor(node.props?.["foregroundColor"], theme) ?? roleColor(theme, "onPrimaryContainer");
  const large = fabSize(node) === "large";
  return { text: color, icon: color, iconSize: large ? 36 : 24 };
}

function fabSize(node: ControlNode): "small" | "large" | "extended" | "regular" {
  const slots = isObj(node.slots) ? node.slots : {};
  if (slots["label"] !== undefined) {
    return "extended";
  }
  const kind = node.props?.["mini"] === true ? "small" : node.props?.["kind"];
  return kind === "small" || kind === "large" || kind === "extended" ? kind : "regular";
}

/** A floating action button: its size and corner (or `shape`) by kind, its `backgroundColor`, at elevation 6. */
export function fab(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const p = node.props ?? {};
  const [w, h, radius] = {
    small: [40, 40, 12],
    large: [96, 96, 28],
    extended: [r.w, 56, 16],
    regular: [56, 56, 16],
  }[fabSize(node)] as [number, number, number];
  const b = {
    x: r.x + (r.w - Math.min(w, r.w)) / 2,
    y: r.y + (r.h - Math.min(h, r.h)) / 2,
    w: Math.min(w, r.w),
    h: Math.min(h, r.h),
  };
  const radii = [radius, radius, radius, radius] as const;
  const shape = p["shape"] === undefined ? { radii } : shapePaint(p["shape"], b, theme, radii);
  const rest = num(p["elevation"]) ?? 6;
  const elevation = disabledControl(node) ? (num(p["disabledElevation"]) ?? rest) : rest;
  return [
    {
      ...b,
      ...shape,
      fill: resolveColor(p["backgroundColor"], theme) ?? roleColor(theme, "primaryContainer"),
      shadows: elevationShadows(elevation, roleColor(theme, "shadow")),
    },
  ];
}
