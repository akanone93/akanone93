// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What a `BottomNavigationBar` paints (STU-005), as Flutter's `bottom_navigation_bar.dart`: a raised surface and, for
 * each destination, its icon over its label. A bar of up to three items is `fixed` (equal tiles, every label), a longer
 * one `shifting` (the selected tile half as wide again, only its label, both in the surface colour).
 */

import type { PaintText, PartsPaint, PlacedGlyph } from "./fields.ts";
import {
  type BoxPaint,
  elevationShadows,
  type PaintTheme,
  type Rect,
  type Rgba,
  resolveColor,
  roleColor,
} from "./paint.ts";
import { M3_TYPE_SCALE, typeScaleOf } from "./text-style.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown, fallback: number): number => (typeof v === "number" && Number.isFinite(v) ? v : fallback);

/** What the bar reads of its props, with Flutter's defaults. */
interface Look {
  readonly shifting: boolean;
  readonly selected: number;
  readonly iconSize: number;
  readonly selectedSize: number;
  readonly unselectedSize: number;
  readonly showSelected: boolean;
  readonly showUnselected: boolean;
  readonly on: Rgba;
  readonly off: Rgba;
}

function colours(props: Obj, theme: PaintTheme, shifting: boolean): { on: Rgba; off: Rgba } {
  const dark = theme.scheme.brightness === "dark";
  // Fixed: the primary (dark: secondary) and `unselectedWidgetColor`; shifting: the surface for both.
  const selected = shifting ? "surface" : dark ? "secondary" : "primary";
  const idle = shifting ? roleColor(theme, "surface") : dark ? 0xffffffb3 : 0x0000008a;
  return {
    on: resolveColor(props["selectedItemColor"], theme) ?? roleColor(theme, selected),
    off: resolveColor(props["unselectedItemColor"], theme) ?? idle,
  };
}

function lookOf(props: Obj, count: number, theme: PaintTheme): Look {
  const shifting = props["type"] === "shifting" || (props["type"] !== "fixed" && count > 3);
  const flag = (name: string, fallback: boolean) =>
    typeof props[name] === "boolean" ? (props[name] as boolean) : fallback;
  return {
    shifting,
    selected: num(props["currentIndex"], 0),
    iconSize: num(props["iconSize"], 24),
    selectedSize: num(props["selectedFontSize"], 14),
    unselectedSize: num(props["unselectedFontSize"], 12),
    showSelected: flag("showSelectedLabels", true),
    showUnselected: flag("showUnselectedLabels", !shifting),
    ...colours(props, theme, shifting),
  };
}

/** A tile's padding above its icon (`_BottomNavigationTile.build`). */
function topPadding(look: Look, on: boolean): number {
  if (look.showSelected && !look.showUnselected) {
    return on ? look.selectedSize / 2 : look.selectedSize;
  }
  return !look.showSelected && !look.showUnselected ? look.selectedSize : look.selectedSize / 2;
}

/** The tile's icon, and its label if it shows one, in the tile starting at `x`. */
function tile(item: Obj, look: Look, on: boolean, x: number, w: number, r: Rect, theme: PaintTheme) {
  const color = on ? look.on : look.off;
  const data = item[on && item["selectedIcon"] !== undefined ? "selectedIcon" : "icon"];
  const y = r.y + topPadding(look, on);
  const size = look.iconSize;
  const glyphs: PlacedGlyph[] =
    isObj(data) && typeof data["name"] === "string"
      ? [
          {
            name: data["name"],
            set: data["set"] === "cupertino" ? "cupertino" : "material",
            color,
            size,
            x: x + (w - size) / 2,
            y,
            w: size,
            h: size,
          },
        ]
      : [];
  const texts: PaintText[] = [];
  if ((on ? look.showSelected : look.showUnselected) && typeof item["label"] === "string") {
    const base = typeScaleOf(theme).bodyMedium ?? M3_TYPE_SCALE.bodyMedium;
    // Laid out at the selected size and scaled down about its bottom centre when unselected.
    const font = on ? look.selectedSize : look.unselectedSize;
    const scale = font / look.selectedSize;
    const height = look.selectedSize * base.height;
    texts.push({
      text: item["label"],
      x,
      y: y + size + height * (1 - scale),
      w,
      align: "center",
      color,
      style: { ...base, size: font, letterSpacing: base.letterSpacing * scale, italic: false },
    });
  }
  return { glyphs, texts };
}

export function bottomNavigationPaint(props: Obj, r: Rect, theme: PaintTheme): PartsPaint {
  const list = Array.isArray(props["items"]) ? props["items"].filter(isObj) : [];
  const look = lookOf(props, list.length, theme);
  const elevation = num(props["elevation"], 8);
  const fill = resolveColor(props["backgroundColor"], theme) ?? roleColor(theme, "surface");
  const surface: BoxPaint = {
    ...r,
    fill,
    ...(elevation > 0 ? { shadows: elevationShadows(elevation, roleColor(theme, "shadow")) } : {}),
  };
  const flex = list.map((_, i) => (look.shifting && i === look.selected ? 1.5 : 1));
  const total = flex.reduce((sum, f) => sum + f, 0);
  const texts: PaintText[] = [];
  const glyphs: PlacedGlyph[] = [];
  let start = 0;
  list.forEach((item, i) => {
    const w = (r.w * (flex[i] ?? 1)) / total;
    const x = theme.rtl === true ? r.x + r.w - start - w : r.x + start;
    start += w;
    const part = tile(item, look, i === look.selected, x, w, r, theme);
    texts.push(...part.texts);
    glyphs.push(...part.glyphs);
  });
  return { boxes: [surface], texts, glyphs };
}
