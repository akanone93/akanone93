// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What the Material surfaces of the bars, drawers and banners paint (STU-005): each a `Material` with its colour,
 * elevation, tint, shadow and shape, with the Material 3 defaults of Flutter 3.47.5 (`_BottomAppBarDefaultsM3`,
 * `_DrawerDefaultsM3`, `_NavigationDrawerDefaultsM3`, `_NavigationBarDefaultsM3`, `_BannerDefaultsM3`).
 */

import type { ColorRole } from "../material-color/scheme.ts";
import { tinted } from "./chips.ts";
import type { PaintText, PartsPaint, PlacedGlyph } from "./fields.ts";
import {
  type BoxPaint,
  elevationShadows,
  type PaintClip,
  type PaintTheme,
  type Radii,
  type Rect,
  resolveColor,
  roleColor,
  shapePaint,
} from "./paint.ts";
import { M3_TYPE_SCALE, typeScaleOf } from "./text-style.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** What a surface takes when its widget says nothing. */
export interface SurfaceDefaults {
  readonly role: ColorRole;
  readonly elevation: number;
  /** The property that names the surface's colour. */
  readonly colorProp?: string;
  readonly radii?: Radii;
  /** Whether `Material` casts its own black shadow when the widget names no `shadowColor`; else none is cast. */
  readonly shadowed?: boolean;
}

/** A `Material` over `r`: its fill (tinted when raised and given a tint), shape and shadow. */
export function materialSurface(props: Obj, r: Rect, theme: PaintTheme, d: SurfaceDefaults): BoxPaint {
  const elevation = num(props["elevation"]) ?? d.elevation;
  const fill = resolveColor(props[d.colorProp ?? "backgroundColor"], theme) ?? roleColor(theme, d.role);
  const tint = resolveColor(props["surfaceTintColor"], theme);
  const shadow = resolveColor(props["shadowColor"], theme) ?? (d.shadowed ? roleColor(theme, "shadow") : undefined);
  const shape = isObj(props["shape"])
    ? shapePaint(props["shape"], r, theme, [0, 0, 0, 0])
    : d.radii === undefined
      ? {}
      : { radii: d.radii };
  return {
    ...r,
    fill: tint === undefined || elevation <= 0 || (tint & 0xff) === 0 ? fill : tinted(fill, tint, elevation),
    ...shape,
    ...(elevation > 0 && shadow !== undefined && (shadow & 0xff) > 0
      ? { shadows: elevationShadows(elevation, shadow) }
      : {}),
  };
}

/** The clip of a surface's `Material`: its shape, when its `clipBehavior` asks for one. */
function clipOf(props: Obj, box: BoxPaint, shaped: boolean): { clip?: PaintClip } {
  const behavior = props["clipBehavior"] ?? (shaped ? "hardEdge" : "none");
  if (behavior === "none") {
    return {};
  }
  const { x, y, w, h, radii, oval } = box;
  return { clip: { x, y, w, h, ...(radii === undefined ? {} : { radii }), ...(oval === true ? { oval } : {}) } };
}

/** A drawer: 16 pixel corners at its end edge (the left one of a right-to-left drawer). */
export function drawerPaint(props: Obj, r: Rect, theme: PaintTheme): { boxes: BoxPaint[]; clip?: PaintClip } {
  const radii: Radii = theme.rtl === true ? [16, 0, 0, 16] : [0, 16, 16, 0];
  const box = materialSurface(props, r, theme, { role: "surfaceContainerLow", elevation: 1, radii });
  return { boxes: [box], ...clipOf(props, box, isObj(props["shape"])) };
}

export function bottomAppBarPaint(props: Obj, r: Rect, theme: PaintTheme): { boxes: BoxPaint[]; clip?: PaintClip } {
  const box = materialSurface(props, r, theme, { role: "surfaceContainer", elevation: 3, colorProp: "color" });
  return { boxes: [box], ...clipOf(props, box, false) };
}

/** The rectangle inside a banner's margin: its own, else 10 below a raised one. */
function inMargin(props: Obj, r: Rect, elevation: number, rtl: boolean): Rect {
  const margin = isObj(props["margin"]) ? props["margin"] : elevation > 0 ? { bottom: 10 } : {};
  const side = (name: string, axis: string) => num(margin[name]) ?? num(margin[axis]) ?? num(margin["all"]) ?? 0;
  const left = num(margin["left"]) ?? side(rtl ? "end" : "start", "horizontal");
  const right = num(margin["right"]) ?? side(rtl ? "start" : "end", "horizontal");
  const top = side("top", "vertical");
  const bottom = side("bottom", "vertical");
  return { x: r.x + left, y: r.y + top, w: Math.max(0, r.w - left - right), h: Math.max(0, r.h - top - bottom) };
}

/** A `MaterialBanner`: its surface inside its margin, and at elevation 0 the divider along its bottom. */
export function bannerPaint(props: Obj, r: Rect, theme: PaintTheme): PartsPaint {
  const elevation = num(props["elevation"]) ?? 0;
  const inner = inMargin(props, r, elevation, theme.rtl === true);
  const boxes = [materialSurface(props, inner, theme, { role: "surfaceContainerLow", elevation: 0, shadowed: true })];
  if (elevation === 0) {
    const color = resolveColor(props["dividerColor"], theme) ?? roleColor(theme, "outlineVariant");
    boxes.push({ x: inner.x, y: inner.y + inner.h - 1, w: inner.w, h: 1, fill: color });
  }
  return { boxes, texts: [], glyphs: [] };
}

/** One drawer destination: its indicator when selected, its icon and its label, where the layout put them. */
function drawerDestinationPaint(
  node: { readonly id: string; readonly props?: Obj },
  d: Obj,
  i: number,
  on: boolean,
  theme: PaintTheme,
  rectOf: (id: string) => Rect | undefined,
): PartsPaint {
  const boxes: BoxPaint[] = [];
  const texts: PaintText[] = [];
  const glyphs: PlacedGlyph[] = [];
  const tile = rectOf(`${node.id}#destination${i}`);
  if (on && tile !== undefined) {
    const half = tile.h / 2;
    const fill = resolveColor(node.props?.["indicatorColor"], theme) ?? roleColor(theme, "secondaryContainer");
    boxes.push({ ...tile, radii: [half, half, half, half], fill });
  }
  const color = roleColor(theme, on ? "onSecondaryContainer" : "onSurfaceVariant");
  const at = rectOf(`${node.id}#icon${i}`);
  const icon = on ? (d["selectedIcon"] ?? d["icon"]) : d["icon"];
  if (at !== undefined && isObj(icon) && typeof icon["name"] === "string") {
    const set = icon["set"] === "cupertino" ? "cupertino" : "material";
    glyphs.push({ ...at, name: icon["name"], set, size: 24, color });
  }
  const label = rectOf(`${node.id}#label${i}`);
  if (label !== undefined && typeof d["label"] === "string") {
    const style = { ...(typeScaleOf(theme)["labelLarge"] ?? M3_TYPE_SCALE.labelLarge), italic: false };
    texts.push({ text: d["label"], x: label.x, y: label.y, w: label.w + 1, style, color });
  }
  return { boxes, texts, glyphs };
}

/**
 * A `NavigationDrawer`: the drawer's surface, and each destination's indicator (the selected one's), icon and label.
 * A destination is 56 high; its indicator is inset 12 from the drawer's edges, the icon 16 inside it.
 */
export function navigationDrawerPaint(
  node: { readonly id: string; readonly props?: Obj },
  r: Rect,
  theme: PaintTheme,
  rectOf: (id: string) => Rect | undefined,
): PartsPaint {
  const props = node.props ?? {};
  const list = Array.isArray(props["destinations"]) ? props["destinations"].filter(isObj) : [];
  const given = num(props["selectedIndex"]) ?? 0;
  const selected = Math.min(Math.max(0, given), list.length - 1);
  const parts = list.map((d, i) => drawerDestinationPaint(node, d, i, i === selected, theme, rectOf));
  return {
    boxes: [...drawerPaint(props, r, theme).boxes, ...parts.flatMap((p) => p.boxes)],
    texts: parts.flatMap((p) => p.texts),
    glyphs: parts.flatMap((p) => p.glyphs),
  };
}
