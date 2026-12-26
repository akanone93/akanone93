// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What `AppBar` and `SliverAppBar` paint (STU-005): the Material surface with its elevation, shadow, tint and shape,
 * the clip over the toolbar, and the colours their title, leading widget, actions and bottom take. The precedence and
 * the Material 3 defaults are Flutter 3.47.5's `AppBar.build`, `_SliverAppBarDelegate.build` and `_AppBarDefaultsM3`.
 */

import { tinted } from "./chips.ts";
import {
  type BoxPaint,
  elevationShadows,
  type PaintClip,
  type PaintTheme,
  type Rect,
  type Rgba,
  resolveColor,
  roleColor,
  shapePaint,
  withOpacity,
} from "./paint.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** A node as the app bar painter reads it. */
export interface AppBarNode {
  readonly type?: string;
  readonly props?: Obj;
  readonly slots?: object;
}

export const APP_BAR_TYPES: ReadonlySet<string> = new Set(["AppBar", "SliverAppBar"]);

/**
 * Whether the bar is drawn as scrolled under: only a `SliverAppBar` with `forceElevated`, as a screen at rest has
 * nothing under its bars.
 */
const scrolledUnder = (node: AppBarNode): boolean =>
  node.type === "SliverAppBar" && node.props?.["forceElevated"] === true;

/** The elevation the bar's `Material` takes: none for a `SliverAppBar` at rest, 3 when scrolled under. */
function elevationOf(node: AppBarNode): number {
  const p = node.props ?? {};
  if (node.type === "SliverAppBar") {
    return scrolledUnder(node) ? (num(p["scrolledUnderElevation"]) ?? 3) : 0;
  }
  return num(p["elevation"]) ?? 0;
}

/** Whether a widget of the toolbar reaches past the bar, so that the toolbar's `ClipRect` cuts something. */
function overflows(node: AppBarNode, r: Rect, rectOf: (id: string) => Rect | undefined): boolean {
  const slots = (node.slots ?? {}) as Record<string, unknown>;
  return ["leading", "title", "actions"]
    .flatMap((name) => slots[name] ?? [])
    .some((child) => {
      const at = isObj(child) && typeof child["id"] === "string" ? rectOf(child["id"]) : undefined;
      return (
        at !== undefined &&
        (at.x < r.x - 0.5 || at.y < r.y - 0.5 || at.x + at.w > r.x + r.w + 0.5 || at.y + at.h > r.y + r.h + 0.5)
      );
    });
}

/** The bar's surface and, when something reaches past it, the clip its toolbar draws in. */
export function appBarPaint(
  node: AppBarNode,
  r: Rect,
  theme: PaintTheme,
  rectOf: (id: string) => Rect | undefined = () => undefined,
): { boxes: BoxPaint[]; clip?: PaintClip; slotOpacity?: Record<string, number> } {
  const p = node.props ?? {};
  const bottom = num(p["bottomOpacity"]);
  const extra = {
    ...(p["clipBehavior"] === "none" || !overflows(node, r, rectOf) ? {} : { clip: { ...r } }),
    ...(bottom === undefined || bottom === 1 ? {} : { slotOpacity: { bottom: fade(bottom) } }),
  };
  if (p["forceMaterialTransparency"] === true) {
    return { boxes: [], ...extra };
  }
  const elevation = elevationOf(node);
  const role = scrolledUnder(node) ? "surfaceContainer" : "surface";
  const fill = resolveColor(p["backgroundColor"], theme) ?? roleColor(theme, role);
  const tint = resolveColor(p["surfaceTintColor"], theme) ?? roleColor(theme, "surfaceTint");
  const shadow = resolveColor(p["shadowColor"], theme);
  const shape = isObj(p["shape"]) ? shapePaint(p["shape"], r, theme, [0, 0, 0, 0]) : {};
  const box: BoxPaint = {
    ...r,
    fill: elevation > 0 ? tinted(fill, tint, elevation) : fill,
    ...shape,
    ...(elevation > 0 && shadow !== undefined && (shadow & 0xff) > 0
      ? { shadows: elevationShadows(elevation, shadow) }
      : {}),
  };
  return { boxes: [box], ...extra };
}

/** `Cubic(0.4, 0, 0.2, 1)` (`Curves.fastOutSlowIn`) at `t`, by bisection as Flutter's `Cubic.transformInternal`. */
function fastOutSlowIn(t: number): number {
  const at = (a: number, b: number, m: number) => 3 * a * (1 - m) * (1 - m) * m + 3 * b * (1 - m) * m * m + m * m * m;
  let start = 0;
  let end = 1;
  for (;;) {
    const mid = (start + end) / 2;
    const x = at(0.4, 0.2, mid);
    if (Math.abs(t - x) < 0.001) {
      return at(0, 1, mid);
    }
    if (x < t) {
      start = mid;
    } else {
      end = mid;
    }
  }
}

/** The opacity a `toolbarOpacity` or `bottomOpacity` draws at: `Interval(0.25, 1.0, curve: fastOutSlowIn)`. */
export function fade(value: number): number {
  const t = Math.min(1, Math.max(0, (value - 0.25) / 0.75));
  return t === 0 || t === 1 ? t : fastOutSlowIn(t);
}

/** The text colour of a style that replaces the default one: its own, else the engine's white (tokens keep theirs). */
function styleColor(value: unknown, theme: PaintTheme, fallback: Rgba): Rgba | undefined {
  if (!isObj(value)) {
    return undefined;
  }
  const themed = value["$token"] !== undefined || value["base"] !== undefined;
  return resolveColor(value["color"], theme) ?? (themed ? fallback : 0xffffffff);
}

/**
 * The text and icon colours the bar gives the child in `slot`: `titleTextStyle` for the title, `toolbarTextStyle` for
 * the leading widget's and the actions' texts, `foregroundColor` for all of them, faded by `toolbarOpacity`. The
 * bottom is outside the toolbar's themes, so it gets none.
 */
export function appBarForeground(
  node: AppBarNode,
  slot: string | undefined,
  theme: PaintTheme,
): { readonly color: Rgba; readonly size: number; readonly text: Rgba } | undefined {
  if (slot === "bottom" || slot === "flexibleSpace") {
    return undefined;
  }
  const p = node.props ?? {};
  const given = resolveColor(p["foregroundColor"], theme);
  const fg = given ?? roleColor(theme, "onSurface");
  const style = slot === "title" ? p["titleTextStyle"] : p["toolbarTextStyle"];
  const text = styleColor(style, theme, fg) ?? fg;
  const icon = given ?? roleColor(theme, slot === "actions" ? "onSurfaceVariant" : "onSurface");
  const opacity = num(p["toolbarOpacity"]);
  const alpha = opacity === undefined || opacity === 1 ? 1 : fade(opacity);
  return { color: withOpacity(icon, alpha), size: 24, text: withOpacity(text, alpha) };
}
