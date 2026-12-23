// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Material composites whose size comes from their parts (STU-005, S4.6): the
 * bottom app bar, calendar date picker, data table, material banner,
 * menu anchor, navigation drawer, popup menu button, segmented button and
 * vertical stepper. Each is checked against Flutter's goldens in
 * `material-bottom-app-bar`, `material-calendar-date-picker`,
 * `material-data-table`, `material-banner`, `material-menu-anchor`,
 * `material-navigation-drawer`, `material-popup-menu-button`,
 * `material-segmented-button` and `material-stepper`.
 */

import { BoxConstraints } from "../flutter/constraints.ts";
import { Axis, CrossAxisAlignment, FlexFit, FlexParentData, MainAxisSize, RenderFlex } from "../flutter/flex.ts";
import { Alignment, AlignmentDirectional, EdgeInsets, EdgeInsetsDirectional } from "../flutter/geometry.ts";
import { m3TextStyle, type Steb, scaledPadding, type TextRole } from "../flutter/material/theme.ts";
import type { OverflowBarAlignment } from "../flutter/overflow-bar.ts";
import { RenderOverflowBar } from "../flutter/overflow-bar.ts";
import { RenderConstrainedBox } from "../flutter/proxy-box.ts";
import type { RenderBox } from "../flutter/render-box.ts";
import { RenderPadding, RenderPositionedBox } from "../flutter/shifted-box.ts";
import { IntrinsicColumnWidth, RenderTable, TableCellVerticalAlignment } from "../flutter/table.ts";
import type { TextStyle } from "../flutter/text-style.ts";
import { TextScaledBox } from "../measured-text.ts";
import type { MaterialContext } from "./material-scene.ts";
import { padding, type SceneNode, type ViewPadding } from "./scene.ts";
import { tileText } from "./tiles.ts";

type Builder = (node: SceneNode, ctx: MaterialContext) => RenderBox;

const family = "NotoSans";
const style = (role: TextRole): TextStyle => m3TextStyle(role, family);

function slotOf(node: SceneNode, name: string): SceneNode[] {
  return (node.children ?? []).filter((c) => (c.slot ?? "child") === name);
}

function num(node: SceneNode, name: string, fallback: number): number {
  const value = node.props[name];
  return typeof value === "number" ? value : fallback;
}

function records(value: unknown): Record<string, unknown>[] {
  return Array.isArray(value)
    ? value.filter((v): v is Record<string, unknown> => typeof v === "object" && v !== null)
    : [];
}

function textScale(ctx: MaterialContext): number {
  return ctx.text?.textScaler.textScaleFactor ?? 1;
}

/** A paragraph of `text` that no golden id names. */
function label(node: SceneNode, name: string, text: string, ctx: MaterialContext, base: TextStyle): RenderBox {
  const box = ctx.build({ id: `${node.id}:${name}`, type: "Text", props: { text } }, base);
  box.debugId = null;
  return box;
}

function column(children: RenderBox[], cross: CrossAxisAlignment): RenderFlex {
  return new RenderFlex({
    direction: Axis.vertical,
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: cross,
    textDirection: null,
    children,
  });
}

function expanded(box: RenderBox): RenderBox {
  const data = new FlexParentData();
  data.flex = 1;
  data.fit = FlexFit.tight;
  box.parentData = data;
  return box;
}

/** `ButtonStyleButton.scaledPadding` of `[start, end]` at the 1x, 2x and 3x text scale. */
function scaledSides(scale: number, one: Steb, two: Steb, three: Steb): readonly [number, number] {
  const [start, , end] = scaledPadding(one, two, three, scale);
  return [start, end];
}

/** `BottomAppBar`: 80 high (M3), as wide as allowed, its child between 16 and 12 of padding, tight to the rest. */
/**
 * A bottom bar's `SafeArea`: its content above the home indicator and inside the side cutouts, its surface under
 * them (`NavigationBar`, `BottomAppBar`); nothing without view padding (the conformance goldens).
 */
export function safeBottom(box: RenderBox, padding: ViewPadding | undefined): RenderBox {
  if (padding === undefined || (padding.bottom === 0 && padding.left === 0 && padding.right === 0)) {
    return box;
  }
  return new RenderPadding({
    padding: EdgeInsets.only({ left: padding.left, right: padding.right, bottom: padding.bottom }),
    child: box,
  });
}

const bottomAppBar: Builder = (node, ctx) => {
  const height = num(node, "height", 80);
  const child = slotOf(node, "child")[0];
  const inset =
    node.props["padding"] === undefined
      ? EdgeInsets.symmetric({ horizontal: 16, vertical: 12 })
      : padding(node.props["padding"]);
  const bar = new RenderConstrainedBox({
    additionalConstraints: new BoxConstraints({
      minWidth: Number.POSITIVE_INFINITY,
      minHeight: height,
      maxHeight: height,
    }),
    child:
      child === undefined
        ? null
        : new RenderPadding({ padding: inset, textDirection: ctx.direction, child: ctx.build(child) }),
  });
  return safeBottom(bar, ctx.text?.viewPadding);
};

/** `CalendarDatePicker`: the sub-header and seven 48-px rows, taller once the text scale passes 1.3. */
const calendarDatePicker: Builder = (_node, ctx) => {
  const scale = Math.min(3, textScale(ctx));
  const grid = 48 * 7 + (scale > 1.3 ? 7 * ((scale - 1) * 8) : 0);
  return new RenderConstrainedBox({
    additionalConstraints: new BoxConstraints({
      minWidth: Number.POSITIVE_INFINITY,
      minHeight: 52 + grid,
      maxHeight: 52 + grid,
    }),
  });
};

/** `DataTable`: a table of intrinsic, flexing columns; the heading row is 56 high, a data row 48. */
const dataTable: Builder = (node, ctx) => {
  const columns = records(node.props["columns"]);
  const rows = Array.isArray(node.props["rows"]) ? (node.props["rows"] as unknown[]) : [];
  const margin = num(node, "horizontalMargin", 24);
  const spacing = num(node, "columnSpacing", 56);
  const headingHeight = num(node, "headingRowHeight", 56);
  const minHeight = num(node, "dataRowMinHeight", 48);
  const maxHeight = num(node, "dataRowMaxHeight", Math.max(48, minHeight));
  const cell = (text: string, index: number, box: BoxConstraints, base: TextStyle): RenderBox => {
    const start = index === 0 ? margin : spacing / 2;
    const end = index === columns.length - 1 ? margin : spacing / 2;
    return new RenderConstrainedBox({
      additionalConstraints: box,
      child: new RenderPadding({
        padding: EdgeInsetsDirectional.fromSTEB(start, 0, end, 0),
        textDirection: ctx.direction,
        child: label(node, `${index}:${text}`, text, ctx, base),
      }),
    });
  };
  const cells: RenderBox[] = columns.map((c, i) =>
    cell(String(c["label"] ?? ""), i, new BoxConstraints({ minHeight: headingHeight }), style("titleSmall")),
  );
  for (const row of rows) {
    const values = Array.isArray(row) ? (row as unknown[]) : [];
    columns.forEach((_c, i) => {
      cells.push(cell(String(values[i] ?? ""), i, new BoxConstraints({ minHeight, maxHeight }), style("bodyMedium")));
    });
  }
  return new RenderTable({
    columns: columns.length,
    rows: 1 + rows.length,
    children: cells,
    defaultColumnWidth: new IntrinsicColumnWidth(1),
    textDirection: ctx.direction,
    defaultVerticalAlignment: TableCellVerticalAlignment.middle,
  });
};

/** `MaterialBanner`: content, optional leading widget and an action bar beside it, or below it with several actions. */
const materialBanner: Builder = (node, ctx) => {
  const clamp = { maxScale: 1.5 };
  const actions = slotOf(node, "actions");
  if (actions.length === 0) {
    throw new Error(`node "${node.id}": a MaterialBanner needs an action`);
  }
  const below = actions.length > 1 || node.props["forceActionsBelow"] === true;
  const content = slotOf(node, "content")[0];
  const leading = slotOf(node, "leading")[0];
  if (content === undefined) {
    throw new Error(`node "${node.id}": a MaterialBanner needs a content child`);
  }
  const bar = (): RenderBox =>
    new RenderConstrainedBox({
      additionalConstraints: new BoxConstraints({ minHeight: num(node, "minActionBarHeight", 52) }),
      child: new RenderPadding({
        padding: EdgeInsets.symmetric({ horizontal: 8 }),
        textDirection: ctx.direction,
        child: new RenderPositionedBox({
          alignment: AlignmentDirectional.centerEnd,
          textDirection: ctx.direction,
          widthFactor: null,
          heightFactor: null,
          child: new RenderOverflowBar({
            children: actions.map((a) => ctx.build(a, undefined, below ? undefined : clamp)),
            spacing: 8,
            overflowAlignment: (node.props["overflowAlignment"] ?? "end") as OverflowBarAlignment,
            textDirection: ctx.direction,
          }),
        }),
      }),
    });
  const inset =
    node.props["padding"] !== undefined
      ? padding(node.props["padding"])
      : below
        ? EdgeInsetsDirectional.fromSTEB(16, 24, 16, 4)
        : EdgeInsetsDirectional.fromSTEB(16, 2, 0, 0);
  const row: RenderBox[] = [];
  if (leading !== undefined) {
    row.push(
      new RenderPadding({
        padding:
          node.props["leadingPadding"] !== undefined
            ? padding(node.props["leadingPadding"])
            : EdgeInsetsDirectional.only({ end: 16 }),
        textDirection: ctx.direction,
        child: ctx.build(leading, undefined, clamp),
      }),
    );
  }
  row.push(expanded(ctx.build(content, tileText(node, ctx, "bodyMedium", "contentTextStyle"), clamp)));
  if (!below) {
    row.push(bar());
  }
  const main = new RenderPadding({
    padding: inset,
    textDirection: ctx.direction,
    child: new RenderFlex({
      direction: Axis.horizontal,
      mainAxisSize: MainAxisSize.max,
      crossAxisAlignment: CrossAxisAlignment.center,
      textDirection: ctx.direction,
      children: row,
    }),
  });
  const banner = column(below ? [main, bar()] : [main], CrossAxisAlignment.stretch);
  // A raised banner keeps 10 below itself for its shadow, unless it says its own margin.
  const raised = num(node, "elevation", 0) > 0;
  const margin =
    node.props["margin"] !== undefined
      ? padding(node.props["margin"])
      : raised
        ? EdgeInsets.only({ bottom: 10 })
        : null;
  return margin === null ? banner : new RenderPadding({ padding: margin, textDirection: ctx.direction, child: banner });
};

/**
 * `NavigationDrawerDestination`: 56 high, its indicator (`#destination<i>`) 12 inside the drawer's edges; in it, 16
 * in, the 24 pixel icon (`#icon<i>`), 12 of room and the label (`#label<i>`).
 */
function drawerDestination(node: SceneNode, i: number, text: string, ctx: MaterialContext): RenderBox {
  const part = (name: string, box: RenderBox): RenderBox => {
    box.debugId = ctx.text?.parts === true ? `${node.id}#${name}${i}` : null;
    return box;
  };
  const room = (width: number): RenderBox =>
    new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width, height: 24 }) });
  const row = new RenderFlex({
    direction: Axis.horizontal,
    mainAxisSize: MainAxisSize.max,
    crossAxisAlignment: CrossAxisAlignment.center,
    textDirection: ctx.direction,
    children: [
      room(16),
      part("icon", room(24)),
      room(12),
      part("label", label(node, `d${i}`, text, ctx, style("labelLarge"))),
    ],
  });
  return new RenderPadding({
    padding: EdgeInsets.symmetric({ horizontal: 12 }),
    textDirection: ctx.direction,
    child: part(
      "destination",
      new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ height: 56 }), child: row }),
    ),
  });
}

/** `NavigationDrawer`: a drawer 304 wide holding its header, 56-px destinations and footer. */
const navigationDrawer: Builder = (node, ctx) => {
  const header = slotOf(node, "header")[0];
  const footer = slotOf(node, "footer")[0];
  const destinations = records(node.props["destinations"]).map((d, i) =>
    drawerDestination(node, i, typeof d["label"] === "string" ? d["label"] : "", ctx),
  );
  const parts = [
    ...(header === undefined ? [] : [ctx.build(header)]),
    ...destinations,
    ...(footer === undefined ? [] : [ctx.build(footer)]),
  ];
  return new RenderConstrainedBox({
    additionalConstraints: new BoxConstraints({
      minWidth: num(node, "width", 304),
      maxWidth: num(node, "width", 304),
    }),
    child: column(parts, CrossAxisAlignment.stretch),
  });
};

/**
 * `MenuAnchor` with its menu closed, as the runtime builds the anchor: the `child`, or a more-vert icon, centred in a
 * tap target of at least 48 by 48 and as wide as its content.
 */
const menuAnchor: Builder = (node, ctx) => {
  const child = slotOf(node, "child")[0];
  return new RenderConstrainedBox({
    additionalConstraints: new BoxConstraints({ minWidth: 48, minHeight: 48 }),
    child: new RenderPositionedBox({
      alignment: Alignment.center,
      textDirection: ctx.direction,
      widthFactor: 1,
      heightFactor: null,
      child:
        child === undefined
          ? new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width: 24, height: 24 }) })
          : ctx.build(child),
    }),
  });
};

/** `PopupMenuButton`: its child, or a 48-px icon button. */
const popupMenuButton: Builder = (node, ctx) => {
  const child = slotOf(node, "child")[0];
  if (child !== undefined) {
    return new RenderPadding({ padding: EdgeInsets.zero, textDirection: ctx.direction, child: ctx.build(child) });
  }
  const side = Math.max(48, num(node, "iconSize", 24) + 16);
  return new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width: side, height: side }) });
};

/** The segmented button's room, [width] wide; `expandedInsets` shares the whole width, less the insets, instead. */
function segmentTrack(node: SceneNode, ctx: Parameters<Builder>[1], width: number, scale: number): RenderBox {
  const box = (of: number) => new TextScaledBox(BoxConstraints.tightFor({ width: of, height: 48 }), scale);
  const expanded = node.props["expandedInsets"];
  if (expanded === undefined) {
    return box(width);
  }
  return new RenderPadding({
    padding: padding(expanded),
    textDirection: ctx.direction,
    child: box(Number.POSITIVE_INFINITY),
  });
}

/** `SegmentedButton`: every segment as wide as the widest, 48 high with its tap target. */
const segmentedButton: Builder = (node, ctx) => {
  if (node.props["direction"] === "vertical") {
    throw new Error(`node "${node.id}": a vertical SegmentedButton has no port`);
  }
  const segments = records(node.props["segments"]);
  const selected = Array.isArray(node.props["selected"]) ? (node.props["selected"] as unknown[]) : [];
  const scale = textScale(ctx);
  const spacing = 8 + (4 - 8) * (Math.min(2, Math.max(1, scale)) - 1);
  const iconWidth = 18;
  let widest = 0;
  for (const segment of segments) {
    const text = typeof segment["label"] === "string" ? segment["label"] : null;
    const shown = selected.includes(segment["value"]) && node.props["showSelectedIcon"] !== false;
    const icon = shown || (text !== null && segment["icon"] !== undefined);
    const body =
      text === null
        ? iconWidth
        : label(node, "segment", text, ctx, style("labelLarge")).getMaxIntrinsicWidth(Number.POSITIVE_INFINITY);
    const [start, end] = icon
      ? scaledSides(scale, [12, 8, 16, 8], [4, 0, 4, 0], [4, 0, 4, 0])
      : scaledSides(scale, [12, 8, 12, 8], [8, 0, 8, 0], [4, 0, 4, 0]);
    widest = Math.max(widest, start + end + body + (icon && text !== null ? iconWidth + spacing : 0));
  }
  return segmentTrack(node, ctx, widest * segments.length, scale);
};

/** A box named as a part of `node` (`<id>#<name>`), which its painter draws in. */
function part(node: SceneNode, name: string, box: RenderBox): RenderBox {
  box.debugId = `${node.id}#${name}`;
  return box;
}

/**
 * The height of a `Stepper`'s controls below its open step: Flutter's Continue and Cancel, a 48-high row 16 below the
 * content, or nothing with `controls: none` (build log row 489).
 */
function stepperControls(node: SceneNode): number {
  return node.props["controls"] === "none" ? 0 : 64;
}

/**
 * A horizontal `Stepper` as Flutter's `_buildHorizontal` lays it out (build log row 295): a 72-high header, 24 in from
 * each side, of each step's 24-wide circle with its title 12 after it, the steps joined by 1-high connectors 8 from
 * them that share the rest of the row; below it the current step's room, padded 24. Flutter gives that room the rest of
 * a bounded height; a canvas has none, so it is the vertical stepper's.
 */
function horizontalStepper(node: SceneNode, ctx: MaterialContext): RenderBox {
  const steps = records(node.props["steps"]);
  const items: RenderBox[] = [];
  steps.forEach((step, index) => {
    const title = part(
      node,
      `htitle${index}`,
      label(node, `title${index}`, String(step["title"] ?? ""), ctx, style("bodyLarge")),
    );
    items.push(
      new RenderFlex({
        direction: Axis.horizontal,
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.center,
        textDirection: ctx.direction,
        children: [
          part(
            node,
            `hcircle${index}`,
            new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width: 24, height: 72 }) }),
          ),
          new RenderPadding({
            padding: EdgeInsetsDirectional.only({ start: 12 }),
            textDirection: ctx.direction,
            child: title,
          }),
        ],
      }),
    );
    if (index < steps.length - 1) {
      items.push(
        expanded(
          new RenderPadding({
            padding: EdgeInsets.symmetric({ horizontal: 8 }),
            textDirection: ctx.direction,
            child: part(
              node,
              `hline${index}`,
              new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ height: 1 }) }),
            ),
          }),
        ),
      );
    }
  });
  const header = new RenderConstrainedBox({
    additionalConstraints: BoxConstraints.tightFor({ height: 72 }),
    child: new RenderPadding({
      padding: EdgeInsets.symmetric({ horizontal: 24 }),
      textDirection: ctx.direction,
      child: new RenderFlex({
        direction: Axis.horizontal,
        mainAxisSize: MainAxisSize.max,
        crossAxisAlignment: CrossAxisAlignment.center,
        textDirection: ctx.direction,
        children: items,
      }),
    }),
  });
  const room = new RenderPadding({
    padding: EdgeInsets.all(24),
    textDirection: ctx.direction,
    child: new RenderConstrainedBox({
      additionalConstraints: BoxConstraints.tightFor({ height: stepperControls(node) }),
    }),
  });
  return new RenderConstrainedBox({
    additionalConstraints: new BoxConstraints({ minWidth: Number.POSITIVE_INFINITY }),
    child: column([header, room], CrossAxisAlignment.stretch),
  });
}

/** A `Stepper`: a vertical one's 72-px step headers and, below the current step, its controls; or a horizontal one. */
const stepper: Builder = (node, ctx) => {
  if (node.props["type"] === "horizontal") {
    return horizontalStepper(node, ctx);
  }
  const steps = records(node.props["steps"]);
  const current = num(node, "currentStep", 0);
  const parts: RenderBox[] = [];
  // A canvas that draws the stepper is told where its titles and headers are, as its painter needs at a text scale.
  const shown = (name: string, box: RenderBox): RenderBox => (ctx.text?.parts === true ? part(node, name, box) : box);
  steps.forEach((step, index) => {
    const title = label(node, `title${index}`, String(step["title"] ?? ""), ctx, style("bodyLarge"));
    const lines: RenderBox[] = [shown(`title${index}`, title)];
    if (typeof step["subtitle"] === "string") {
      lines.push(
        new RenderPadding({
          padding: EdgeInsets.only({ top: 2 }),
          textDirection: ctx.direction,
          child: shown(`subtitle${index}`, label(node, `subtitle${index}`, step["subtitle"], ctx, style("bodySmall"))),
        }),
      );
    }
    const header = new RenderConstrainedBox({
      additionalConstraints: new BoxConstraints({ minHeight: 72 }),
      child: new RenderPositionedBox({
        alignment: AlignmentDirectional.centerStart,
        textDirection: ctx.direction,
        widthFactor: null,
        heightFactor: null,
        child: new RenderPadding({
          padding: EdgeInsetsDirectional.fromSTEB(60, 0, 24, 0),
          textDirection: ctx.direction,
          child: column(lines, CrossAxisAlignment.start),
        }),
      }),
    });
    parts.push(shown(`step${index}`, header));
    if (index === current) {
      parts.push(
        new RenderPadding({
          padding: EdgeInsetsDirectional.fromSTEB(60, 0, 24, 24),
          textDirection: ctx.direction,
          child: new RenderConstrainedBox({
            additionalConstraints: BoxConstraints.tightFor({ height: stepperControls(node) }),
          }),
        }),
      );
    }
  });
  return new RenderConstrainedBox({
    additionalConstraints: new BoxConstraints({ minWidth: Number.POSITIVE_INFINITY }),
    child: column(parts, CrossAxisAlignment.stretch),
  });
};

/** The builders of this module, merged into the Material composites. */
export const moreBuilders: Readonly<Record<string, Builder>> = {
  BottomAppBar: bottomAppBar,
  CalendarDatePicker: calendarDatePicker,
  DataTable: dataTable,
  MaterialBanner: materialBanner,
  MenuAnchor: menuAnchor,
  NavigationDrawer: navigationDrawer,
  PopupMenuButton: popupMenuButton,
  SegmentedButton: segmentedButton,
  Stepper: stepper,
};
