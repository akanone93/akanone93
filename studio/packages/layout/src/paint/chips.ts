// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What the Material 3 chips paint (`Chip`, `ActionChip`, `ChoiceChip`, `FilterChip`, `InputChip`; all build
 * `RawChip`): the container in its colour, shape, side and elevation, the checkmark of a selected chip and the scrim it
 * lays over the avatar, with `RawChip`'s precedence (`_getShape`, `_getBackgroundColor`, `_IndividualOverrides`) over
 * the defaults of the flat `_…ChipDefaultsM3`.
 */

import { type ControlNode, controlStates, withAlpha } from "./controls.ts";
import type { PlacedGlyph } from "./fields.ts";
import {
  type BoxPaint,
  borderSide,
  elevationShadows,
  type PaintTheme,
  type Radii,
  type Rect,
  type Rgba,
  resolveColor,
  roleColor,
  type SidePaint,
  shapePaint,
} from "./paint.ts";
import { resolveState, type WidgetStateName } from "./widget-state.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** The chips, by widget type. */
export const CHIP_TYPES: ReadonlySet<string> = new Set(["Chip", "ActionChip", "ChoiceChip", "FilterChip", "InputChip"]);

/** The opacity of a disabled chip's container and side (`onSurface.withOpacity(0.12)`). */
const DISABLED = 0x1f;
/** `_kCheckmarkAlpha`. */
const CHECK_ALPHA = 0xde;
/** `_kSelectScrimColor`, laid over the avatar of a selected chip. */
const SCRIM: Rgba = 0x19191960;
/** The radius of the M3 chips' corners. */
const RADIUS: Radii = [8, 8, 8, 8];
/** `ElevationOverlay`'s surface tint opacity by elevation. */
const TINTS: readonly (readonly [number, number])[] = [
  [0, 0],
  [1, 0.05],
  [3, 0.08],
  [6, 0.11],
  [8, 0.12],
  [12, 0.14],
];

/** A state-resolved colour of a chip's prop, if set. */
function stated(value: unknown, on: ReadonlySet<WidgetStateName>, theme: PaintTheme): Rgba | undefined {
  return resolveColor(resolveState(value, on), theme);
}

/** The container's colour: `color` for the state, else the state's own prop, else the chip's default (or none). */
function containerColor(node: ControlNode, on: ReadonlySet<WidgetStateName>, theme: PaintTheme): Rgba | undefined {
  const p = node.props ?? {};
  const selected = on.has("selected");
  const disabled = on.has("disabled");
  const given = stated(p["color"], on, theme);
  if (given !== undefined) {
    return given;
  }
  const own = selected ? p["selectedColor"] : disabled ? p["disabledColor"] : p["backgroundColor"];
  const set = resolveColor(own, theme);
  if (set !== undefined) {
    return set;
  }
  return selected ? roleColor(theme, "secondaryContainer") : undefined;
}

/** The outline: the `side`, else the shape's own, else the default (none around a selected choice). */
function outline(node: ControlNode, on: ReadonlySet<WidgetStateName>, theme: PaintTheme): SidePaint | undefined {
  const p = node.props ?? {};
  const side = resolveState(p["side"], on);
  if (side !== undefined) {
    return borderSide(side, theme);
  }
  const shape = p["shape"];
  if (isObj(shape) && shape["side"] !== undefined) {
    return borderSide(shape["side"], theme);
  }
  if (on.has("selected") && node.type !== "Chip" && node.type !== "ActionChip") {
    return undefined;
  }
  const color = on.has("disabled")
    ? withAlpha(roleColor(theme, "onSurface"), DISABLED)
    : roleColor(theme, "outlineVariant");
  return { color, width: 1 };
}

/** `ElevationOverlay.applySurfaceTint`: `tint` over `color` by the opacity of `elevation`. */
export function tinted(color: Rgba, tint: Rgba, elevation: number): Rgba {
  const next = TINTS.findIndex(([at]) => at >= elevation);
  const [e1, o1] = TINTS[next === -1 ? TINTS.length - 1 : Math.max(0, next - 1)] ?? [0, 0];
  const [e2, o2] = TINTS[next === -1 ? TINTS.length - 1 : next] ?? [0, 0];
  const opacity = e2 === e1 ? o2 : o1 + ((o2 - o1) * (elevation - e1)) / (e2 - e1);
  const t = (opacity * (tint & 0xff)) / 0xff;
  const mix = (shift: number) =>
    Math.round(((color >>> shift) & 0xff) * (1 - t) + ((tint >>> shift) & 0xff) * t) << shift;
  return (mix(24) | mix(16) | mix(8) | (color & 0xff)) >>> 0;
}

/** The elevated `Material` under the ink: the surface colour, its tint and its shadow; none for a flat chip. */
function material(node: ControlNode, shape: BoxPaint, on: ReadonlySet<WidgetStateName>, theme: PaintTheme): BoxPaint[] {
  const p = node.props ?? {};
  const elevation = num(p["elevation"]) ?? 0;
  if (elevation <= 0) {
    return [];
  }
  const tint = resolveColor(p["surfaceTintColor"], theme);
  const surface = roleColor(theme, "surface");
  // The flat defaults cast a transparent shadow.
  const shadow = resolveColor(on.has("selected") ? p["selectedShadowColor"] : p["shadowColor"], theme);
  return [
    {
      ...shape,
      fill: tint === undefined ? surface : tinted(surface, tint, elevation),
      ...(shadow === undefined ? {} : { shadows: elevationShadows(elevation, shadow) }),
    },
  ];
}

/** A chip's container in its box `r`: 32 high at least, inside the tap target. */
export function chipBoxes(node: ControlNode, r: Rect, theme: PaintTheme, height: number): BoxPaint[] {
  const on = controlStates(node);
  const box = { x: r.x, y: r.y + (r.h - height) / 2, w: r.w, h: height };
  const side = outline(node, on, theme);
  const { border: _own, ...corners } = shapePaint(node.props?.["shape"], box, theme, RADIUS);
  const shape: BoxPaint = { ...box, ...corners };
  const fill = containerColor(node, on, theme);
  const ink: BoxPaint = {
    ...shape,
    ...(fill === undefined ? {} : { fill }),
    ...(side === undefined ? {} : { border: { kind: "all", side } }),
  };
  return [...material(node, shape, on, theme), ink];
}

/** A selected chip's checkmark in the box kept for it, and the scrim over its avatar. */
export function chipMarks(
  node: ControlNode,
  theme: PaintTheme,
  mark: Rect | undefined,
  avatar: Rect | undefined,
): { readonly boxes: BoxPaint[]; readonly glyphs: PlacedGlyph[] } {
  if (mark === undefined) {
    return { boxes: [], glyphs: [] };
  }
  const on = controlStates(node);
  const dark = theme.scheme.brightness === "dark";
  const given = resolveColor(node.props?.["checkmarkColor"], theme);
  const onAvatar = avatar !== undefined;
  const role = on.has("disabled") ? "onSurface" : on.has("selected") ? "onSecondaryContainer" : "primary";
  // `RawChip`: the M3 defaults give a checkmark colour; over an avatar a plain `Chip` falls back to white or black.
  const fallback = onAvatar ? (dark ? 0x000000ff : 0xffffffff) : withAlpha(dark ? 0xffffffff : 0x000000ff, CHECK_ALPHA);
  const color = given ?? (node.type === "Chip" ? fallback : roleColor(theme, role));
  const size = mark.h * 0.75;
  const glyph: PlacedGlyph = {
    name: "check",
    set: "material",
    size,
    color,
    x: mark.x + mark.h * 0.125,
    y: mark.y + mark.h * 0.125,
    w: size,
    h: size,
    ...(onAvatar ? { foreground: true } : {}),
  };
  const scrim: BoxPaint[] = [];
  if (avatar !== undefined) {
    const border = node.props?.["avatarBorder"] ?? { kind: "circle" };
    const { border: _line, ...shape } = shapePaint(border, avatar, theme, RADIUS);
    scrim.push({ ...avatar, ...shape, fill: SCRIM, foreground: true });
  }
  return { boxes: scrim, glyphs: [glyph] };
}

/** `RawChip`'s own delete icon (`Icons.cancel`) in the box kept for it, in `deleteIconColor` or the chip's default. */
export function chipDelete(node: ControlNode, theme: PaintTheme, box: Rect | undefined): PlacedGlyph | undefined {
  if (box === undefined) {
    return undefined;
  }
  const on = controlStates(node);
  const role = on.has("disabled") ? "onSurface" : on.has("selected") ? "onSecondaryContainer" : "onSurfaceVariant";
  const color = resolveColor(node.props?.["deleteIconColor"], theme) ?? roleColor(theme, role);
  return { ...box, name: "cancel", set: "material", size: box.h, color };
}
