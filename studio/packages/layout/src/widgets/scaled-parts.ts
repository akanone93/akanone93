// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The parts of the Layer 2 components that draw their texts themselves — a chart's axis, a PIN pad's keys, a picker's
 * field and rows — laid out as the runtime lays them out at another text scale (A11Y-005, build log row 516), for the
 * canvas to draw them where and as large as they are there. Each part is named `<id>#<name>`. Without a text scale the
 * PIN pad and the pickers are their outer box only, whose texts the canvas places itself; a chart always has its parts.
 */

import { BoxConstraints } from "../flutter/constraints.ts";
import { expanded } from "../flutter/cupertino.ts";
import { Axis, CrossAxisAlignment, MainAxisSize, RenderFlex } from "../flutter/flex.ts";
import { EdgeInsets, TextDirection } from "../flutter/geometry.ts";
import { buildInputDecorator, decoratorIcon, RenderEditableLine } from "../flutter/material/input-decorator.ts";
import { buildListTile } from "../flutter/material/list-tile.ts";
import { m3TextStyle, type TextRole, VisualDensity } from "../flutter/material/theme.ts";
import { type RenderParagraph, TextOverflow } from "../flutter/paragraph.ts";
import { RenderConstrainedBox } from "../flutter/proxy-box.ts";
import type { RenderBox } from "../flutter/render-box.ts";
import { RenderPadding } from "../flutter/shifted-box.ts";
import { RenderSingleChildScroll } from "../flutter/single-child-scroll.ts";
import { RenderStack } from "../flutter/stack.ts";
import { TextPainter } from "../flutter/text-painter.ts";
import { TextScaler } from "../flutter/text-style.ts";
import { TextScaledBox } from "../measured-text.ts";
import { chartAxis, chartLabels, chartNumber, chartSeries, labelPart, tickPart } from "../paint/chart-axis.ts";
import { pickerEntries, pickerHint } from "../paint/secure-pickers.ts";
import { M3_TYPE_SCALE, typeScaleOf } from "../paint/text-style.ts";
import { layoutTextStyle, type ParagraphOptions, type WidgetContext, type WidgetNode } from "./screen.ts";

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

/** The size of `text` on one line in the theme's `labelSmall`, which the runtime writes a chart's axes in, scaled. */
function axisTextSize(text: string, ctx: WidgetContext, scale: number): { width: number; height: number } {
  const type = { ...(typeScaleOf(ctx.paint).labelSmall ?? M3_TYPE_SCALE.labelSmall), italic: false };
  const painter = new TextPainter({
    engine: ctx.engine,
    text: { text, style: layoutTextStyle(type, ctx.theme) },
    textDirection: TextDirection.ltr,
    textScaler: TextScaler.linear(scale),
    maxLines: 1,
  });
  painter.layout();
  const { width, height } = painter;
  painter.dispose();
  return { width, height };
}

/**
 * The drawing of a `BarChart` or `LineChart` (`#drawing`), 220 high. On a painted screen it holds a box as large as each
 * number of its value axis (`#tick<i>`) and each of its labels (`#label<i>`), which the runtime's painter fits its plot
 * to; they say their size only, not where the texts are.
 */
export function chartDrawing(node: WidgetNode, ctx: WidgetContext): RenderBox {
  if (ctx.paint === undefined) {
    return sized(0, 220);
  }
  const props = node.props ?? {};
  const scale = ctx.textScale ?? 1;
  const box = (text: string, name: string): RenderBox =>
    part(node, ctx, name, new TextScaledBox(BoxConstraints.tightFor(axisTextSize(text, ctx, scale)), scale));
  const ticks = chartAxis(chartSeries(props)).ticks;
  const children = [
    ...ticks.map((t, i) => box(chartNumber(t, ctx.locale), tickPart(i))),
    ...chartLabels(props).map((l, i) => box(l, labelPart(i))),
  ];
  return part(node, ctx, "drawing", sized(0, 220, new RenderStack({ children, textDirection: TextDirection.ltr })));
}

/** The fewest and the most digits of a `SecretInput`, within the 4 to 12 that the phone allows. */
export function secretLengths(prop: (name: string) => number | undefined): { least: number; most: number } {
  const within = (v: number, low: number) => Math.min(12, Math.max(low, Math.trunc(v)));
  const least = within(prop("minLength") ?? 4, 4);
  return { least, most: within(prop("maxLength") ?? 6, least) };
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
