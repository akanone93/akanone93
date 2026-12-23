// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The parts of the Layer 2 components that draw their texts themselves — a chart's axis, a PIN pad's keys, a picker's
 * field and rows — laid out as the runtime lays them out at another text scale (A11Y-005, build log row 516), for the
 * canvas to draw them where and as large as they are there. Each part is named `<id>#<name>`. Without a text scale the
 * components are their outer box only, whose texts the canvas places itself.
 */

import { BoxConstraints } from "../flutter/constraints.ts";
import { expanded } from "../flutter/cupertino.ts";
import { Axis, CrossAxisAlignment, MainAxisSize, RenderFlex } from "../flutter/flex.ts";
import { Alignment, EdgeInsets, TextDirection } from "../flutter/geometry.ts";
import { buildInputDecorator, decoratorIcon, RenderEditableLine } from "../flutter/material/input-decorator.ts";
import { buildListTile } from "../flutter/material/list-tile.ts";
import { m3TextStyle, type TextRole, VisualDensity } from "../flutter/material/theme.ts";
import { type RenderParagraph, TextOverflow } from "../flutter/paragraph.ts";
import { RenderConstrainedBox } from "../flutter/proxy-box.ts";
import type { RenderBox } from "../flutter/render-box.ts";
import { RenderPadding, RenderPositionedBox } from "../flutter/shifted-box.ts";
import { RenderSingleChildScroll } from "../flutter/single-child-scroll.ts";
import { TextScaledBox } from "../measured-text.ts";
import { pickerEntries, pickerHint } from "../paint/secure-pickers.ts";
import type { ParagraphOptions, WidgetContext, WidgetNode } from "./screen.ts";

/** Whether the canvas needs the parts of a component: on a painted screen at another text scale. */
const scaled = (ctx: WidgetContext): boolean => ctx.paint !== undefined && (ctx.textScale ?? 1) !== 1;

const direction = (ctx: WidgetContext): TextDirection => ctx.textDirection ?? TextDirection.ltr;

/** `box` as the part `<id>#<name>` of `node`, which its painter draws in: on a painted screen only. */
export function part<T extends RenderBox>(node: WidgetNode, ctx: WidgetContext, name: string, box: T): T {
  if (ctx.paint === undefined) {
    return box;
  }
  box.debugId = `${node.id}#${name}`;
  return box;
}

function line(ctx: WidgetContext, text: string, role: TextRole, options?: ParagraphOptions): RenderParagraph {
  const [family, ...fallback] = ctx.theme.fontFamilies;
  return ctx.paragraph(text, { ...m3TextStyle(role, family), fontFamilyFallback: fallback }, options);
}

function sized(width: number, height: number, child: RenderBox | null = null): RenderBox {
  return new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width, height }), child });
}

/**
 * The drawing of a `BarChart` or `LineChart` (`#drawing`), 220 high. At another text scale its foot holds `#axis`: as wide as the
 * longest of the chart's labels and as high as one, both of which the runtime's painter fits its plot to.
 */
export function chartDrawing(node: WidgetNode, ctx: WidgetContext): RenderBox {
  const given = node.props?.["labels"];
  const labels = Array.isArray(given) ? given.filter((l): l is string => typeof l === "string") : [];
  if (!scaled(ctx) || labels.length === 0) {
    return part(node, ctx, "drawing", sized(0, 220));
  }
  const lines = labels.map((l) => line(ctx, l, "labelSmall", { maxLines: 1 }));
  const width = Math.max(...lines.map((l) => l.getMaxIntrinsicWidth(Number.POSITIVE_INFINITY)));
  const height = Math.max(...lines.map((l) => l.getMaxIntrinsicHeight(Number.POSITIVE_INFINITY)));
  const scale = lines[0]?.textScaler.textScaleFactor ?? 1;
  const axis = part(node, ctx, "axis", new TextScaledBox(BoxConstraints.tightFor({ width, height }), scale));
  return part(
    node,
    ctx,
    "drawing",
    sized(0, 220, new RenderPositionedBox({ alignment: Alignment.bottomLeft, child: axis })),
  );
}

/** A key of a `SecurePinPad`, 80 by 60 whatever the text scale: `#key`, which says the scale its digit is drawn at. */
export function pinKey(node: WidgetNode, ctx: WidgetContext): RenderBox {
  return scaled(ctx)
    ? part(node, ctx, "key", new TextScaledBox(BoxConstraints.tightFor({ width: 80, height: 60 }), ctx.textScale ?? 1))
    : sized(80, 60);
}

/** A picker's search field: its icon and its hint, over the default underline. */
function pickerField(node: WidgetNode, ctx: WidgetContext): RenderBox {
  const options: ParagraphOptions = { maxLines: 1, overflow: TextOverflow.ellipsis };
  const field = buildInputDecorator({
    // A space keeps one line's height and draws nothing under the hint.
    input: new RenderEditableLine(line(ctx, " ", "bodyLarge")),
    prefixIcon: decoratorIcon(part(node, ctx, "icon", sized(24, 24)), VisualDensity.standard),
    suffixIcon: null,
    hint: part(node, ctx, "hint", line(ctx, pickerHint(node.props ?? {}), "bodyLarge", options)),
    isEmpty: true,
    subtext: null,
    outline: false,
    filled: false,
    isDense: false,
    hasLabel: false,
    floating: false,
    floatingLabelHeight: 0,
    density: VisualDensity.standard,
    textDirection: direction(ctx),
  });
  return part(node, ctx, "field", field);
}

/** A picker's rows: a two-line list tile for each entry, the selected one with a check. */
function pickerRows(node: WidgetNode, ctx: WidgetContext): RenderBox[] {
  const props = node.props ?? {};
  const kind = node.type === "CurrencyPicker" ? "currency" : "country";
  return pickerEntries(props, kind).map((entry, i) => {
    const tile = buildListTile({
      leading: part(node, ctx, `lead${i}`, line(ctx, entry.lead, "labelSmall")),
      title: part(node, ctx, `name${i}`, line(ctx, entry.name, "bodyLarge")),
      subtitle: part(node, ctx, `code${i}`, line(ctx, entry.code, "bodyMedium")),
      trailing: entry.code === props["value"] ? part(node, ctx, `check${i}`, sized(24, 24)) : null,
      isDense: false,
      isThreeLine: false,
      visualDensity: VisualDensity.standard,
      textDirection: direction(ctx),
    });
    return part(node, ctx, `row${i}`, tile);
  });
}

/**
 * `CountryPicker` and `CurrencyPicker`: a search field over a list, in a box 360 high. At another text scale the field
 * (`#field`, `#icon`, `#hint`) and the list's tiles (`#row<i>`, with `#lead<i>`, `#name<i>`, `#code<i>`, `#check<i>`)
 * are laid out in it, as the runtime's `_PickerList` lays them out.
 */
export function pickerBox(node: WidgetNode, ctx: WidgetContext): RenderBox {
  const width = ctx.available();
  if (!scaled(ctx)) {
    return sized(width, 360);
  }
  const textDirection = direction(ctx);
  const column = (mainAxisSize: MainAxisSize, children: RenderBox[]): RenderBox =>
    new RenderFlex({
      direction: Axis.vertical,
      mainAxisSize,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      textDirection,
      children,
    });
  const rows = column(MainAxisSize.min, pickerRows(node, ctx));
  const list = new RenderSingleChildScroll(rows, Axis.vertical, textDirection);
  const field = new RenderPadding({ padding: EdgeInsets.all(8), textDirection, child: pickerField(node, ctx) });
  return sized(width, 360, column(MainAxisSize.max, [field, expanded(list)]));
}
