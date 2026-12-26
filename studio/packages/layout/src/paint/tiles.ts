// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What Material 3's list tiles paint (STU-005): the surface of `ListTile.build` (`tileColor` or `selectedTileColor` in
 * `shape`, transparent by default), the colours its texts and icons take by state (`_LisTileDefaultsM3`), and the
 * checkbox, switch or radio of a control tile, drawn in the box the layout keeps for it (`<id>#control`). A disabled
 * tile draws everything in `ThemeData.disabledColor`, whatever colour it is given; a selected one in `selectedColor`,
 * which a control tile takes from its control's active colour, else the scheme's `secondary`. An `ExpansionTile` is
 * drawn as it starts: expanded or collapsed, with the colours, border and arrow of that end of its animation.
 */

import type { ColorRole } from "../material-color/scheme.ts";
import { type ControlNode, controlPainters } from "./controls.ts";
import { cupertinoPainterOf } from "./cupertino.ts";
import type { PlacedGlyph } from "./fields.ts";
import {
  type BorderPaint,
  type BoxPaint,
  type PaintClip,
  type PaintTheme,
  type Radii,
  type Rect,
  type Rgba,
  resolveColor,
  roleColor,
  type SidePaint,
  shapePaint,
} from "./paint.ts";
import { checkboxMark } from "./selection.ts";
import { previewedState } from "./widget-state.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** A tile as this module reads it: a control node with its id. */
type TileNode = ControlNode & { readonly id: string };

/** The list tiles this module paints. */
export const TILE_TYPES: ReadonlySet<string> = new Set([
  "ListTile",
  "CheckboxListTile",
  "SwitchListTile",
  "RadioListTile",
  "ExpansionTile",
]);

/** Whether an expansion tile starts open. */
const expanded = (node: ControlNode) => node.props?.["initiallyExpanded"] === true;

/** The control each control tile draws. */
const CONTROLS: Readonly<Record<string, string>> = {
  CheckboxListTile: "Checkbox",
  SwitchListTile: "Switch",
  RadioListTile: "Radio",
};

const handles = (node: ControlNode, event: string) => isObj(node.events) && (node.events[event] ?? null) !== null;

/** Whether a tile is enabled: `ListTile.enabled`; a switch tile's `onChanged`; a checkbox or radio tile's `enabled`, else its `onChanged`. */
export function tileEnabled(node: ControlNode): boolean {
  if (previewedState(node as Obj) === "disabled") {
    return false;
  }
  const enabled = node.props?.["enabled"];
  switch (node.type) {
    case "ListTile":
    case "ExpansionTile":
      return enabled !== false;
    case "SwitchListTile":
      return handles(node, "onChanged");
    default:
      return typeof enabled === "boolean" ? enabled : handles(node, "onChanged");
  }
}

/** `ThemeData.disabledColor`: black or white at 38 %. */
const disabledColor = (theme: PaintTheme): Rgba => (theme.scheme.brightness === "dark" ? 0xffffff62 : 0x00000061);

/** A selected tile's colour: `ListTile.selectedColor`, or a control tile's active colour, else its default role. */
function selectedColor(node: ControlNode, theme: PaintTheme): Rgba {
  const p = node.props ?? {};
  const given =
    node.type === "ListTile"
      ? p["selectedColor"]
      : node.type === "SwitchListTile"
        ? p["activeThumbColor"]
        : p["activeColor"];
  const fallback: ColorRole = node.type === "ListTile" ? "primary" : "secondary";
  return resolveColor(given, theme) ?? roleColor(theme, fallback);
}

/** `effectiveColor` or `effectiveIconColor` of `ListTile.build`; undefined when the tile leaves the style's own. */
function stateColor(node: ControlNode, theme: PaintTheme, own: unknown): Rgba | undefined {
  if (!tileEnabled(node)) {
    return disabledColor(theme);
  }
  return node.props?.["selected"] === true ? selectedColor(node, theme) : resolveColor(own, theme);
}

/**
 * The colour of a tile's text whose style the tile's `styleProp` may replace: the state's, else the style's. A style
 * given whole and without a colour draws in the engine's white, unless it starts from a typography token.
 */
function textColorOf(node: ControlNode, theme: PaintTheme, styleProp: string, role: ColorRole): Rgba {
  const state = stateColor(node, theme, node.props?.["textColor"]);
  if (state !== undefined) {
    return state;
  }
  const style = node.props?.[styleProp];
  if (!isObj(style)) {
    return roleColor(theme, role);
  }
  const own = resolveColor(style["color"], theme);
  const themed = style["$token"] !== undefined || style["base"] !== undefined;
  return own ?? (themed ? roleColor(theme, role) : 0xffffffff);
}

/** The colours a tile gives the child in `slot`: of its texts, its icons and the icon buttons among them. */
export function tileForeground(
  node: ControlNode,
  slot: string | undefined,
  theme: PaintTheme,
): { readonly text: Rgba; readonly color: Rgba; readonly size: number; readonly button: Rgba } {
  if (node.type === "ExpansionTile") {
    const colors = expansionColors(node, theme);
    return { ...colors, size: 24, button: colors.color };
  }
  const icon = stateColor(node, theme, node.props?.["iconColor"]) ?? roleColor(theme, "onSurfaceVariant");
  const text =
    slot === "title"
      ? textColorOf(node, theme, "titleTextStyle", "onSurface")
      : slot === "subtitle"
        ? textColorOf(node, theme, "subtitleTextStyle", "onSurfaceVariant")
        : textColorOf(node, theme, "leadingAndTrailingTextStyle", "onSurfaceVariant");
  return { text, color: icon, size: 24, button: icon };
}

/**
 * An expansion tile's header colours (`_ExpansionTileDefaultsM3`), as it gives them to its `ListTile`: every text in
 * `textColor` (collapsed: `collapsedTextColor`), every icon in `iconColor`, disabled in `ThemeData.disabledColor`.
 */
function expansionColors(node: ControlNode, theme: PaintTheme): { readonly text: Rgba; readonly color: Rgba } {
  if (!tileEnabled(node)) {
    return { text: disabledColor(theme), color: disabledColor(theme) };
  }
  const p = node.props ?? {};
  const open = expanded(node);
  const text = resolveColor(p[open ? "textColor" : "collapsedTextColor"], theme) ?? roleColor(theme, "onSurface");
  const icon =
    resolveColor(p[open ? "iconColor" : "collapsedIconColor"], theme) ??
    roleColor(theme, open ? "primary" : "onSurfaceVariant");
  return { text, color: icon };
}

/**
 * An expansion tile's surface: its background in its shape, which clips it when a shape is given; without a shape, an
 * open tile has a line of `ThemeData.dividerColor` above and below.
 */
function expansionSurface(node: ControlNode, r: Rect, theme: PaintTheme): { boxes: BoxPaint[]; clip?: PaintClip } {
  const p = node.props ?? {};
  const open = expanded(node);
  const fill = resolveColor(p[open ? "backgroundColor" : "collapsedBackgroundColor"], theme);
  const painted = fill !== undefined && (fill & 0xff) !== 0;
  const given = p["shape"] !== undefined || p["collapsedShape"] !== undefined;
  const value = p[open ? "shape" : "collapsedShape"];
  const side: SidePaint = { color: roleColor(theme, "outline"), width: 1 };
  const outline: { radii?: Radii; oval?: boolean; border?: BorderPaint } = isObj(value)
    ? shapePaint(value, r, theme, [0, 0, 0, 0])
    : open
      ? { border: { kind: "sides", top: side, bottom: side } }
      : {};
  const boxes: BoxPaint[] =
    painted || outline.border !== undefined ? [{ ...r, ...outline, ...(painted ? { fill } : {}) }] : [];
  if (!given || p["clipBehavior"] === "none") {
    return { boxes };
  }
  const { border: _, ...shape } = outline;
  return { boxes, clip: { ...r, ...shape } };
}

/** The arrow an expansion tile draws in the box its layout keeps for it: turned half round once open. */
function arrow(node: ControlNode, theme: PaintTheme, r: Rect | undefined): PlacedGlyph[] {
  const name = expanded(node) ? "expand_less" : "expand_more";
  return r === undefined ? [] : [{ ...r, name, set: "material", size: 24, color: expansionColors(node, theme).color }];
}

/** The tile's surface: `tileColor`, or `selectedTileColor` when selected, in `shape` with the shape's side. */
function surface(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const p = node.props ?? {};
  const fill = resolveColor(p[p["selected"] === true ? "selectedTileColor" : "tileColor"], theme);
  const shape = shapePaint(p["shape"], r, theme, [0, 0, 0, 0]);
  const visible = (fill !== undefined && (fill & 0xff) !== 0) || shape.border !== undefined;
  return visible ? [{ ...r, ...shape, ...(fill === undefined ? {} : { fill }) }] : [];
}

/** The control's node: the tile's props under the control's names, without actions when the control takes none. */
function controlOf(node: TileNode, type: string): TileNode {
  const p = { ...(node.props ?? {}) };
  if (type === "Checkbox") {
    p["shape"] = p["checkboxShape"];
  } else if (type === "Radio") {
    p["shape"] = undefined;
    p["backgroundColor"] = p["radioBackgroundColor"];
    p["side"] = p["radioSide"];
    p["innerRadius"] = p["radioInnerRadius"];
  } else {
    p["shape"] = undefined;
  }
  // A checkbox or radio that `enabled` switches off gets no `onChanged`.
  const off = p["enabled"] === false && node.type !== "SwitchListTile";
  return { ...node, type, props: p, ...(off ? { events: {} } : {}) };
}

/** `Transform.scale` about the middle of `r`, as `checkboxScaleFactor` and `radioScaleFactor` scale their control. */
function scaled<B extends Rect>(box: B, r: Rect, s: number): B {
  const cx = r.x + r.w / 2;
  const cy = r.y + r.h / 2;
  return { ...box, x: cx + (box.x - cx) * s, y: cy + (box.y - cy) * s, w: box.w * s, h: box.h * s };
}

/** The control a tile draws in the box its layout keeps for it. */
function control(node: TileNode, theme: PaintTheme, r: Rect | undefined): { boxes: BoxPaint[]; glyphs: PlacedGlyph[] } {
  const type = CONTROLS[node.type ?? ""];
  if (type === undefined || r === undefined) {
    return { boxes: [], glyphs: [] };
  }
  const own = controlOf(node, type);
  const cupertino = cupertinoPainterOf(own, theme);
  const boxes = cupertino?.(own, r, theme, () => undefined).boxes ?? controlPainters.get(type)?.(own, r, theme) ?? [];
  const mark = cupertino === undefined ? checkboxMark(own, theme) : undefined;
  const tick: PlacedGlyph[] =
    mark === undefined
      ? []
      : [
          {
            x: r.x + (r.w - 18) / 2,
            y: r.y + (r.h - 18) / 2,
            w: 18,
            h: 18,
            name: mark.name,
            set: "material",
            size: 18,
            color: mark.color,
          },
        ];
  const factor = node.type === "CheckboxListTile" ? "checkboxScaleFactor" : "radioScaleFactor";
  const s = node.type === "SwitchListTile" ? 1 : (num(node.props?.[factor]) ?? 1);
  if (s === 1) {
    return { boxes: [...boxes], glyphs: tick };
  }
  return {
    boxes: boxes.map((b) => scaled(b, r, s)),
    glyphs: tick.map((g) => ({ ...scaled(g, r, s), size: g.size * s })),
  };
}

/** A list tile's surface and control; undefined for any other widget. */
export function tilePaint(
  node: TileNode,
  r: Rect,
  theme: PaintTheme,
  controlBox: Rect | undefined,
): { boxes: BoxPaint[]; glyphs: PlacedGlyph[]; clip?: PaintClip } | undefined {
  if (!TILE_TYPES.has(node.type ?? "")) {
    return undefined;
  }
  if (node.type === "ExpansionTile") {
    return { ...expansionSurface(node, r, theme), glyphs: arrow(node, theme, controlBox) };
  }
  const own = control(node, theme, controlBox);
  return { boxes: [...surface(node, r, theme), ...own.boxes], glyphs: own.glyphs };
}
