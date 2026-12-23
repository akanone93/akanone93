// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The Material list tiles of a scene (STU-005): `ListTile.build` with its content padding, gaps, minimum sizes, title
 * alignment, density and text styles, and the checkbox, switch and radio tiles, whose control is a box of the size the
 * Flutter control takes (`materialTapTargetSize`, shrink-wrapped by default) on the side `controlAffinity` names.
 */

import { BoxConstraints } from "../flutter/constraints.ts";
import { Axis, type CrossAxisAlignment, MainAxisSize, RenderFlex } from "../flutter/flex.ts";
import { EdgeInsets, EdgeInsetsDirectional, type EdgeInsetsGeometry } from "../flutter/geometry.ts";
import { buildListTile, type ListTileTitleAlignment } from "../flutter/material/list-tile.ts";
import { type TextRole, VisualDensity } from "../flutter/material/theme.ts";
import { RenderConstrainedBox } from "../flutter/proxy-box.ts";
import type { RenderBox } from "../flutter/render-box.ts";
import { RenderPadding, RenderPositionedBox } from "../flutter/shifted-box.ts";
import type { TextStyle } from "../flutter/text-style.ts";
import { ownTextStyle } from "../paint/text-style.ts";
import { FontStyle } from "../text/paragraph-engine.ts";
import { type MaterialContext, materialFontFamily, only, required, slot, style } from "./material-scene.ts";
import { alignment, padding, type SceneNode } from "./scene.ts";

type TileBuilder = (node: SceneNode, ctx: MaterialContext) => RenderBox;

const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** The fields a tile's text style sets, as the layout's `TextStyle`. */
export function ownFields(value: unknown, ctx: MaterialContext): TextStyle {
  const own = ownTextStyle(value, ctx.text?.paint);
  const fields: [keyof TextStyle, unknown][] = [
    ["fontSize", own.size],
    ["fontWeight", own.weight],
    ["height", own.height],
    ["letterSpacing", own.letterSpacing],
    ["fontFamily", own.family],
    ["fontStyle", own.italic === true ? FontStyle.italic : undefined],
  ];
  return Object.fromEntries(fields.filter(([, v]) => v !== undefined));
}

/**
 * The style of a text a widget styles, such as a tile's title or an extended floating button's label: the role's, or the
 * widget's own `styleProp` in its place — over the role when it starts from a typography token, else over the engine's
 * defaults — then the size a dense tile gives it.
 */
export function tileText(
  node: SceneNode,
  ctx: MaterialContext,
  role: TextRole,
  styleProp: string,
  denseSize: number | null = null,
): TextStyle {
  const given = node.props[styleProp];
  let text = style(role);
  if (typeof given === "object" && given !== null) {
    const themed = "$token" in given || "base" in given;
    const under = themed ? text : { fontFamily: materialFontFamily, fontSize: 14, fontWeight: 400, letterSpacing: 0 };
    text = { ...under, ...ownFields(given, ctx) };
  }
  return denseSize === null ? text : { ...text, fontSize: denseSize };
}

/** `ListTile.contentPadding`, else Material 3's: 16 at the start and 24 at the end. */
function contentPadding(value: unknown): EdgeInsetsGeometry {
  return typeof value === "object" && value !== null
    ? padding(value)
    : EdgeInsetsDirectional.only({ start: 16, end: 24 });
}

/** A `ListTile`'s layout: `leading` and `trailing` already built, the title and subtitle from their slots. */
function buildTile(
  node: SceneNode,
  ctx: MaterialContext,
  leading: RenderBox | null,
  trailing: RenderBox | null,
): RenderBox {
  const p = node.props;
  const dense = p["dense"] === true;
  const sub = only(node, "subtitle");
  const gap = num(p["horizontalTitleGap"]);
  const vertical = num(p["minVerticalPadding"]);
  const leadingWidth = num(p["minLeadingWidth"]);
  const alignment = p["titleAlignment"];
  return buildListTile({
    leading,
    title: ctx.build(required(node, "title"), tileText(node, ctx, "bodyLarge", "titleTextStyle", dense ? 13 : null)),
    subtitle:
      sub === null ? null : ctx.build(sub, tileText(node, ctx, "bodyMedium", "subtitleTextStyle", dense ? 12 : null)),
    trailing,
    isDense: dense,
    isThreeLine: p["isThreeLine"] === true,
    visualDensity: VisualDensity.named(p["visualDensity"] ?? p["density"]),
    textDirection: ctx.direction,
    contentPadding: contentPadding(p["contentPadding"]),
    minTileHeight: num(p["minTileHeight"]) ?? null,
    ...(gap === undefined ? {} : { horizontalTitleGap: gap }),
    ...(vertical === undefined ? {} : { minVerticalPadding: vertical }),
    ...(leadingWidth === undefined ? {} : { minLeadingWidth: leadingWidth }),
    ...(typeof alignment === "string" ? { titleAlignment: alignment as ListTileTitleAlignment } : {}),
  });
}

/** The child in `name`, in the style of a tile's leading and trailing texts; null when there is none. */
function part(node: SceneNode, ctx: MaterialContext, name: string): RenderBox | null {
  const found = only(node, name);
  return found === null ? null : ctx.build(found, tileText(node, ctx, "labelSmall", "leadingAndTrailingTextStyle"));
}

const box = (width: number, height: number): RenderBox =>
  new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width, height }) });

/** The box a list tile keeps for its checkbox, switch or radio, reported as `<id>#control` to a canvas that draws it. */
function control(node: SceneNode, ctx: MaterialContext): RenderBox {
  const padded = node.props["materialTapTargetSize"] === "padded";
  const side = padded ? 48 : 40;
  const own = box(node.type === "SwitchListTile" ? 60 : side, side);
  own.debugId = ctx.text?.parts === true ? `${node.id}#control` : null;
  return own;
}

/** A control tile: its control on one side and its `secondary` widget on the other, as `controlAffinity` places them. */
const controlTile: TileBuilder = (node, ctx) => {
  const affinity = node.props["controlAffinity"];
  const first = node.type === "RadioListTile" ? affinity !== "trailing" : affinity === "leading";
  const own = control(node, ctx);
  const secondary = part(node, ctx, "secondary");
  return buildTile(node, ctx, first ? own : secondary, first ? secondary : own);
};

/** The width of a shape's side, which insets an expansion tile's content (`ShapeDecoration.padding`). */
function sideWidth(value: unknown): number {
  const side = typeof value === "object" && value !== null ? (value as Record<string, unknown>)["side"] : undefined;
  return typeof side === "object" && side !== null ? (num((side as Record<string, unknown>)["width"]) ?? 1) : 0;
}

/**
 * `ExpansionTile`: its header tile, the arrow leading or trailing, and when it starts open its children in a column,
 * padded and aligned below it. Without a shape it keeps 1 px above and below for the border an open tile draws.
 */
const expansionTile: TileBuilder = (node, ctx) => {
  const p = node.props;
  const open = p["initiallyExpanded"] === true;
  const leads = p["controlAffinity"] === "leading";
  const arrow = box(24, 24);
  arrow.debugId = ctx.text?.parts === true ? `${node.id}#control` : null;
  const leading = part(node, ctx, "leading") ?? (leads ? arrow : null);
  const trailing = p["showTrailingIcon"] === false ? null : (part(node, ctx, "trailing") ?? (leads ? null : arrow));
  const tile = buildTile({ ...node, props: { ...p, contentPadding: p["tilePadding"] } }, ctx, leading, trailing);
  const shaped = p["shape"] !== undefined || p["collapsedShape"] !== undefined;
  const width = sideWidth(p[open ? "shape" : "collapsedShape"]);
  const inset = shaped ? EdgeInsets.all(width) : EdgeInsets.symmetric({ vertical: 1 });
  const children = slot(node, "child");
  return new RenderPadding({
    padding: inset,
    child: !open || children.length === 0 ? tile : column([tile, body(node, ctx, children)], "center", ctx),
  });
};

/** The open part of an expansion tile: `Align`, `Padding` and `Column` around its children. */
function body(node: SceneNode, ctx: MaterialContext, children: readonly SceneNode[]): RenderBox {
  const p = node.props;
  const cross = p["expandedCrossAxisAlignment"];
  const own = column(
    children.map((c) => ctx.build(c)),
    typeof cross === "string" ? (cross as CrossAxisAlignment) : "center",
    ctx,
  );
  const around = p["childrenPadding"];
  return new RenderPositionedBox({
    alignment: alignment(p["expandedAlignment"]),
    textDirection: ctx.direction,
    child:
      typeof around === "object" && around !== null
        ? new RenderPadding({ padding: padding(around), textDirection: ctx.direction, child: own })
        : own,
  });
}

function column(children: RenderBox[], cross: `${CrossAxisAlignment}`, ctx: MaterialContext): RenderBox {
  return new RenderFlex({
    children,
    direction: Axis.vertical,
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: cross as CrossAxisAlignment,
    textDirection: ctx.direction,
  });
}

/** The list tile builders, merged into the Material composites. */
export const tileBuilders: Readonly<Record<string, TileBuilder>> = {
  ListTile: (node, ctx) => buildTile(node, ctx, part(node, ctx, "leading"), part(node, ctx, "trailing")),
  ExpansionTile: expansionTile,
  CheckboxListTile: controlTile,
  SwitchListTile: controlTile,
  RadioListTile: controlTile,
};
