// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Screen documents to render trees (STU-005, STU-006, ADR-0013): each widget
 * type maps to a builder of Flutter-faithful render objects, text is laid out
 * by the paragraph engine, and a type without a builder becomes a labelled
 * placeholder box, never an error. Pure: no DOM, no CanvasKit beyond the
 * engine passed in. Builders are keyed by type so later slices add widgets by
 * extending the registry.
 */

import { BoxConstraints } from "../flutter/constraints.ts";
import { Axis, CrossAxisAlignment, MainAxisSize, RenderFlex } from "../flutter/flex.ts";
import { Alignment, EdgeInsets, Size, TextDirection } from "../flutter/geometry.ts";
import { type ButtonKind, buildButton, buildFab, type FabKind } from "../flutter/material/buttons.ts";
import { buildChip } from "../flutter/material/chip.ts";
import { buildInputDecorator, RenderEditableLine } from "../flutter/material/input-decorator.ts";
import { buildListTile } from "../flutter/material/list-tile.ts";
import { MaterialTapTargetSize, m3TextStyle, type TextRole, VisualDensity } from "../flutter/material/theme.ts";
import { PipelineOwner, type RenderObject } from "../flutter/object.ts";
import { RenderParagraph, TextOverflow } from "../flutter/paragraph.ts";
import { RenderConstrainedBox } from "../flutter/proxy-box.ts";
import { RenderBox } from "../flutter/render-box.ts";
import { RenderPadding, RenderPositionedBox } from "../flutter/shifted-box.ts";
import { TextScaler, type TextSpan, type TextStyle } from "../flutter/text-style.ts";
import { RenderView } from "../flutter/view.ts";
import { measuredTexts, type TextMeasure } from "../measured-text.ts";
import { type PlacedRect, placedRects } from "../node-rects.ts";
import type { NodePaint, PaintTheme, Rect } from "../paint/paint.ts";
import { type PaintNode, paintTree } from "../paint/painters.ts";
import { type ResolvedText, resolveTextStyle } from "../paint/text-style.ts";
import type { Turn } from "../paint-space.ts";
import type { ViewPadding } from "../scene/scene.ts";
import type { ParagraphEngine } from "../text/paragraph-engine.ts";
import { FontStyle, TextAlign, TextLeadingDistribution } from "../text/paragraph-engine.ts";
import { cupertinoWidgetBuilders } from "./cupertino.ts";
import { withImpliedButtons } from "./implied.ts";
import { layer2Types, layer2WidgetBuilders } from "./layer2.ts";
import { materialWidgetBuilders } from "./material.ts";
import { buildPageRoute, ROUTE_TYPE, routeBackdrops, routeParts } from "./page-route.ts";
import {
  SCROLLING as BODY_SCROLLS,
  buildPageScaffold,
  ownScrollView,
  pageBody,
  type ScrollExtent,
} from "./page-scaffold.ts";
import { cupertinoComponents, faithful, sceneWidgetBuilders } from "./scene-widgets.ts";
import { atSizeClass } from "./size-class.ts";
import { structuralWidgetBuilders } from "./structural.ts";

/** One widget of a screen document: structured-clone data only. */
export interface WidgetNode {
  readonly id: string;
  readonly type?: string | undefined;
  readonly props?: { readonly data?: unknown; readonly [name: string]: unknown } | undefined;
  /** Prop overrides per window size class, applied at the screen's width (WGT-010). */
  readonly responsive?: unknown;
  /** Design time only: the size classes Studio found the node shown in, when its visibility depends on them. */
  readonly onlyIn?: readonly string[] | undefined;
  readonly events?: unknown;
  readonly children?: readonly WidgetNode[] | undefined;
  readonly slots?: Readonly<Record<string, WidgetNode>> | undefined;
}

/** The look of laid-out screens: the device, the text and the fixed metrics. */
export interface ScreenTheme {
  /** The device width, in logical pixels. */
  readonly width: number;
  /** Families in fallback order: a glyph missing from the first comes from the next. */
  readonly fontFamilies: readonly string[];
  readonly fontSize: number;
  readonly pagePadding: number;
  readonly appBarHeight: number;
  /** The height a widget that needs a bounded height (a page view, a drawer) is drawn at. */
  readonly viewportHeight: number;
  readonly controlHeight: number;
  readonly spacing: number;
}

/**
 * The faces the canvas loads only for texts that need them (build log rows 116, 126): the last fallbacks, after the
 * app's own script fonts, which win where both draw a character. A family the canvas has not loaded is skipped.
 */
export const LAST_RESORT_FAMILIES: readonly string[] = ["Noto Sans Ethiopic", "Noto Sans Symbols"];

/**
 * The default theme: a 390-pt phone, 16-pt Roboto with the Noto fallbacks the canvas loads — Noto Sans, then Noto Sans
 * Arabic for the Arabic script (PC-32), then the last-resort faces — so text is measured in the faces it is drawn in.
 */
export const defaultScreenTheme: ScreenTheme = {
  width: 390,
  fontFamilies: ["Roboto", "Noto Sans", "Noto Sans Arabic", ...LAST_RESORT_FAMILIES],
  fontSize: 16,
  pagePadding: 16,
  appBarHeight: 56,
  viewportHeight: 640,
  controlHeight: 48,
  spacing: 8,
};

/** What a builder may set on a paragraph besides its style. */
export interface ParagraphOptions {
  readonly textDirection?: TextDirection;
  readonly maxLines?: number;
  readonly textAlign?: TextAlign;
  readonly overflow?: TextOverflow;
  readonly softWrap?: boolean;
  /** The styled runs of a rich text, in place of the plain text (`RichText`, `Text.rich`). */
  readonly spans?: readonly TextSpan[];
}

/** One run of a rich text as it is drawn: its text, its resolved style and its colour (STU-006). */
export interface PlacedRun extends ResolvedText {
  readonly text: string;
}

/** How a laid-out text is drawn: its style and its paragraph settings, as it was measured (STU-006). */
export interface PlacedText {
  readonly size: number;
  readonly weight: number;
  readonly height: number;
  readonly letterSpacing: number;
  readonly italic: boolean;
  readonly family?: string;
  readonly decoration?: "underline" | "lineThrough" | "overline";
  readonly align?: "center" | "end" | "justify";
  readonly maxLines?: number;
  readonly overflow?: "clip" | "ellipsis" | "fade" | "visible";
  /** False where its lines do not wrap and are longer than its box: they run on to the box's edge. */
  readonly softWrap?: false;
  /** A rich text's runs, each in its own style. */
  readonly spans?: readonly PlacedRun[];
}

/** What a builder needs: the engine, the theme, and the labels it records. */
export interface WidgetContext {
  readonly engine: ParagraphEngine;
  readonly theme: ScreenTheme;
  /** Builds a child of the widget being built; `width` narrows the width available to it. */
  build(node: WidgetNode, width?: number): RenderBox;
  /** The width available to the widget being built. */
  available(): number;
  /** A paragraph of `text` in the theme's style, owned by the layout. */
  paragraph(text: string, style?: TextStyle, options?: ParagraphOptions): RenderParagraph;
  /** The ambient text scale factor (default 1). */
  readonly textScale?: number;
  /** The ambient text direction (default left to right). */
  readonly textDirection?: TextDirection;
  /** The preview's locale, as `Localizations` gives it on the device; absent when none is known. */
  readonly locale?: string | undefined;
  /** The height of the device frame the screen is drawn in (`MediaQuery` height); absent when none is known. */
  readonly deviceHeight?: number | undefined;
  /** Records how the box with `id` is drawn; a text records the style it is measured and drawn in. */
  mark(id: string, kind: PlacedKind, text?: string, style?: PlacedText): void;
  /**
   * Tells the layout that widget `id` of `type` could not be built as Flutter builds it, and why: it is drawn as a
   * placeholder or an approximation instead, and the layout names it (`ScreenLayout.unbuilt`, #80).
   */
  failed?(id: string, type: string, reason: string): void;
  /** How many widgets have been named as unbuilt so far (`failed`). */
  failures?(): number;
  /** The colours and type scale to paint with, when the screen is painted (STU-005). */
  readonly paint?: PaintTheme | undefined;
  /**
   * `MediaQuery.padding` where the widget sits (PC-11): the device's status bar, cutouts and home indicator. The page's
   * app bar takes the top; below an app bar, the scaffold's body has none at the top, as Flutter's `Scaffold` removes it.
   */
  readonly viewPadding?: ViewPadding | undefined;
  /** The screen's root (whose `appBar` the screen lays out) and the status bar height its app bar reaches under. */
  readonly pageBar?: { readonly root: string; readonly top: number } | undefined;
  /** Builds with `padding` as the view padding, as a `MediaQuery` below a scaffold's part gives it (PC-12). */
  withViewPadding?<T>(padding: ViewPadding | undefined, build: () => T): T;
  /** The id of the page's own `Scaffold` (the painted screen's root): laid out at the device's size, parts in place. */
  readonly pageScaffold?: string | undefined;
  /**
   * On a live screen (PC-15), where the screen's scroll views report how far they scroll; their content is clipped to
   * the device instead of running on into the overflow region. Absent on a design screen.
   */
  readonly live?: ScrollExtent[] | undefined;
}

/** Builds the render object of one widget type. */
export type WidgetBuilder = (node: WidgetNode, ctx: WidgetContext) => RenderBox;

/** How a laid-out box is drawn: a box, a paragraph, or a placeholder for an unknown type. */
export type PlacedKind = "box" | "text" | "placeholder";

/** One laid-out box of a screen, relative to the screen's top-left; one that is turned, before its turn. */
export interface Placed {
  readonly id: string;
  readonly kind: PlacedKind;
  readonly text?: string;
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
  /** How a rotation or a mirroring above the box turns it on the screen (`Transform`); absent for an upright box. */
  readonly turn?: Turn;
  /** How the box is painted, when the screen was laid out with a paint theme (`LayoutScreenOptions.paint`). */
  readonly paint?: NodePaint;
  /** The style a text was measured in, when the screen was laid out with a paint theme. */
  readonly textStyle?: PlacedText;
  /**
   * The text scale the box's text, or an icon that follows it, was measured at, when not 1 (A11Y-005): it is drawn at
   * its size times this. It is the laid-out paragraph's own, so a text with a limit (an app bar's title) carries its
   * limit, not the preview's scale.
   */
  readonly textScale?: number;
}

/** A laid-out screen. */
export interface ScreenLayout {
  readonly boxes: readonly Placed[];
  /** Height of the content: the foot of its lowest box. */
  readonly contentHeight: number;
  /**
   * Height of the screen's frame (STU-056, ADR-0111): the device's, or more where the page's own scroll view needs it
   * to show all of its content; a live screen's is the device's. Content below it is drawn past the frame, as a box
   * that does not scroll and overflows is on the device.
   */
  readonly frameHeight: number;
  /** On a live screen, each scroll view's node and how far it scrolls (PC-15). */
  readonly scrolls?: readonly { readonly node: string; readonly max: number }[];
  /** The widgets whose text did not fit its box: the nearest named owner of each overflowing paragraph (PC-32). */
  readonly overflowing?: readonly string[];
  /**
   * The widgets the canvas could not size because their layout gave them no bound, such as a horizontal list under an
   * unbounded height (#212): the nearest named owner of each such box. Flutter refuses these; the canvas keeps them at
   * their smallest size so the rest of the screen still lays out.
   */
  readonly unbounded?: readonly string[];
  /**
   * The widgets the canvas could not build as Flutter does, each with why (#80): each is drawn as a placeholder or an
   * approximation, and Studio says so instead of leaving a blank or odd screen unexplained.
   */
  readonly unbuilt?: readonly UnbuiltWidget[];
  /**
   * The Rows, Columns and other flexes whose children overflow their main axis, at their nearest named owner (build log
   * row 423): debug Flutter paints its stripes there and reports "A RenderFlex overflowed by N pixels on the <side>".
   * The page's own scroll view is not among them; it grows the screen instead (ADR-0111).
   */
  readonly flexOverflows?: readonly FlexOverflow[];
}

/**
 * A flex cut at its box's edge (build log row 423): its owner, the side its overflowing children are clipped at — the
 * bottom of a vertical flex, the right of a horizontal one, as Flutter's overflow indicator reports it whatever the
 * text direction — and by how many whole pixels.
 */
export interface FlexOverflow {
  readonly id: string;
  readonly type: string;
  readonly side: "bottom" | "right";
  readonly pixels: number;
}

/** A widget the canvas could not build, and why. */
export interface UnbuiltWidget {
  readonly id: string;
  readonly type: string;
  readonly reason: string;
  /**
   * The canvas lays the widget out as a release build does, while a debug build on the device reports an error for it
   * and draws nothing: a flex with flexible children under an unbounded main axis (build log row 391).
   */
  readonly failsInDebug?: true;
  /**
   * The widget got no limit on its size and has none of its own, such as a stack with only positioned children in a
   * scroll view: a device cannot lay the page out and shows it blank, while the canvas keeps the widget at its smallest
   * size (#212).
   */
  readonly unsized?: true;
}

/** Slots that are drawn by the screen itself, not by the widget tree. */
const SKIPPED_SLOTS = new Set(["appBar"]);
/** Tall enough for any screen; the content is measured, not clipped to it. */
const MEASURE_HEIGHT = 100_000;

function named(id: string, box: RenderBox): RenderBox {
  box.debugId = id;
  return box;
}

function nested(node: WidgetNode): WidgetNode[] {
  return [
    ...(node.children ?? []),
    ...Object.entries(node.slots ?? {})
      .filter(([name]) => !SKIPPED_SLOTS.has(name))
      // A list slot (a section's `children`) holds its widgets in order.
      .flatMap(([, child]) => (Array.isArray(child) ? (child as WidgetNode[]) : [child])),
  ];
}

/**
 * `CupertinoListSection`: its header, its rows back to back and its footer, as Flutter's section stacks them (build
 * log row 138); its rows are its `children` slot (or children).
 */
const listSection: WidgetBuilder = (node, ctx) => {
  const slots = (node.slots ?? {}) as Readonly<Record<string, WidgetNode | readonly WidgetNode[] | undefined>>;
  const listOf = (v: WidgetNode | readonly WidgetNode[] | undefined): readonly WidgetNode[] =>
    v === undefined ? [] : Array.isArray(v) ? v : [v as WidgetNode];
  const rows = [
    ...listOf(slots["header"]),
    ...(node.children ?? []),
    ...listOf(slots["children"]),
    ...listOf(slots["footer"]),
  ];
  return named(
    node.id,
    new RenderFlex({
      direction: Axis.vertical,
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      textDirection: ctx.textDirection ?? TextDirection.ltr,
      children: rows.map((c) => ctx.build(c)),
    }),
  );
};

function textOf(node: WidgetNode): string | undefined {
  if (node.type === "Text" && typeof node.props?.data === "string") {
    return node.props.data;
  }
  for (const child of nested(node)) {
    const t = textOf(child);
    if (t !== undefined) {
      return t;
    }
  }
  return undefined;
}

function flex(direction: Axis, node: WidgetNode, ctx: WidgetContext): RenderBox {
  const kids = nested(node);
  return named(
    node.id,
    new RenderFlex({
      direction,
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      textDirection: ctx.textDirection ?? TextDirection.ltr,
      spacing: ctx.theme.spacing,
      children: kids.map((c) => ctx.build(c)),
    }),
  );
}

/** Shares a row's width among its children, so text in a row wraps instead of overflowing. */
const row: WidgetBuilder = (node, ctx) => {
  const kids = nested(node);
  const gaps = ctx.theme.spacing * Math.max(0, kids.length - 1);
  const share = Math.max(0, (ctx.available() - gaps) / Math.max(1, kids.length));
  return named(
    node.id,
    new RenderFlex({
      direction: Axis.horizontal,
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      textDirection: ctx.textDirection ?? TextDirection.ltr,
      spacing: ctx.theme.spacing,
      children: kids.map(
        (c) =>
          new RenderConstrainedBox({
            additionalConstraints: new BoxConstraints({ maxWidth: share }),
            child: ctx.build(c, share),
          }),
      ),
    }),
  );
};

/** A box of the control height with `label` centred in it, as wide as the label plus padding. */
function labelled(node: WidgetNode, ctx: WidgetContext, label: string | undefined, kind: PlacedKind): RenderBox {
  const { controlHeight, pagePadding } = ctx.theme;
  ctx.mark(node.id, kind, label);
  const inner =
    label === undefined
      ? new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width: 120 }) })
      : new RenderPadding({ padding: EdgeInsets.symmetric({ horizontal: pagePadding }), child: ctx.paragraph(label) });
  return named(
    node.id,
    new RenderConstrainedBox({
      additionalConstraints: BoxConstraints.tightFor({ height: controlHeight }),
      child: new RenderPositionedBox({ alignment: Alignment.center, widthFactor: 1, child: inner }),
    }),
  );
}

/** A control: drawn as a box, labelled with its first text. */
const control: WidgetBuilder = (node, ctx) => labelled(node, ctx, textOf(node), "box");

/** A widget drawn through its content: its only child, or its children stacked vertically. */
const wrapper: WidgetBuilder = (node, ctx) => {
  const kids = nested(node);
  const only = kids[0];
  if (kids.length === 1 && only !== undefined && (node.children?.length ?? 0) === 0) {
    return ctx.build(only);
  }
  return kids.length === 0
    ? named(node.id, new RenderConstrainedBox({ additionalConstraints: new BoxConstraints() }))
    : flex(Axis.vertical, node, ctx);
};

/** Scroll views: a screen shows all of their content, so they are laid out without a bounded height. */
const SCROLLING: ReadonlySet<string> = new Set([
  "SingleChildScrollView",
  "ListView",
  "CustomScrollView",
  "GridView",
  "NestedScrollView",
  "ReorderableListView",
]);

/**
 * The constraints of a painted screen's root or a scaffold's body, as a route and `Scaffold` give them: the screen's
 * width, and at most `height` unless it scrolls (a screen shows a scroll view's content in full, its frame grown).
 */
function bodyConstraints(
  node: WidgetNode | undefined,
  width: number,
  height: number,
  scrolls = SCROLLING.has(node?.type ?? ""),
): BoxConstraints {
  return node === undefined || scrolls || node.type === "Scaffold"
    ? BoxConstraints.tightFor({ width })
    : new BoxConstraints({ minWidth: width, maxWidth: width, maxHeight: height });
}

/**
 * The page's app bar: on a painted screen the scaffold's own `AppBar`, laid out and painted as Flutter's; elsewhere a
 * stand-in of the theme's app bar height that shows the screen's title.
 */
function appBarOf(
  root: WidgetNode | null | undefined,
  ctx: WidgetContext,
  theme: ScreenTheme,
  painted: boolean,
): RenderBox {
  const bar = root?.slots?.["appBar"];
  if (painted && bar !== undefined && !Array.isArray(bar)) {
    return new RenderConstrainedBox({
      additionalConstraints: BoxConstraints.tightFor({ width: theme.width }),
      child: ctx.build(bar as WidgetNode),
    });
  }
  return named(
    "appBar",
    new RenderConstrainedBox({
      additionalConstraints: BoxConstraints.tightFor({ width: theme.width, height: theme.appBarHeight }),
    }),
  );
}

/** The root's constraints: as a route gives them on a painted screen, else the width inside the page padding. */
function rootConstraints(
  root: WidgetNode | undefined,
  theme: ScreenTheme,
  options: LayoutScreenOptions,
): BoxConstraints {
  return options.paint === undefined
    ? new BoxConstraints({ maxWidth: theme.width - 2 * theme.pagePadding })
    : bodyConstraints(
        root,
        theme.width,
        options.deviceHeight ?? theme.viewportHeight,
        // A design screen draws its own scroll view whole, wrapped or not (ADR-0111); a live one only a bare one.
        options.live === true ? BODY_SCROLLS.has(root?.type ?? "") : ownScrollView(root),
      );
}

/** The status bar the page's app bar reaches under, for the screen's root scaffold; 0 for any other. */
function topInset(node: WidgetNode, ctx: WidgetContext): number {
  return ctx.pageBar?.root === node.id ? ctx.pageBar.top : 0;
}

/**
 * `Scaffold`: on a painted screen its body takes the device height below the app bar, as Flutter's scaffold gives it;
 * its other parts follow the body until they are placed. Elsewhere, its parts in a column.
 */
const scaffold: WidgetBuilder = (node, ctx) => {
  if (ctx.paint === undefined) {
    return wrapper(node, ctx);
  }
  if (ctx.withViewPadding !== undefined && ctx.pageScaffold === node.id) {
    return buildPageScaffold(node, ctx, named);
  }
  const body = node.slots?.["body"];
  const rest = nested(node).filter((c) => c !== body);
  // The page's app bar is as high as the toolbar plus the status bar it reaches under (PC-11).
  const bar = node.slots?.["appBar"] === undefined ? 0 : ctx.theme.appBarHeight + topInset(node, ctx);
  const height = (ctx.deviceHeight ?? ctx.theme.viewportHeight) - bar;
  return named(
    node.id,
    new RenderFlex({
      direction: Axis.vertical,
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      textDirection: ctx.textDirection ?? TextDirection.ltr,
      children: [
        new RenderConstrainedBox({
          additionalConstraints: bodyConstraints(body, ctx.available(), height),
          child: body === undefined ? null : ctx.build(body),
        }),
        ...rest.map((c) => ctx.build(c)),
      ],
    }),
  );
};

function prop(node: WidgetNode, name: string): unknown {
  return (node.props as Record<string, unknown> | undefined)?.[name];
}

/** The theme's Material 3 text style for `role`, in the screen theme's font families. */
function material(ctx: WidgetContext, role: TextRole): TextStyle {
  const [family, ...fallback] = ctx.theme.fontFamilies;
  return { ...m3TextStyle(role, family), fontFamilyFallback: fallback };
}

const tapTarget = (node: WidgetNode): MaterialTapTargetSize =>
  prop(node, "tapTargetSize") === "shrinkWrap" ? MaterialTapTargetSize.shrinkWrap : MaterialTapTargetSize.padded;

/** A Material 3 button of `kind`, sized as `ButtonStyleButton` sizes it (48 px tap target, scaled padding). */
function materialButton(kind: ButtonKind | "icon"): WidgetBuilder {
  return (node, ctx) => {
    const label = textOf(node);
    ctx.mark(node.id, "box", label);
    const content =
      kind === "icon"
        ? new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width: 24, height: 24 }) })
        : ctx.paragraph(label ?? "", material(ctx, "labelLarge"));
    return named(
      node.id,
      buildButton({
        kind,
        label: content,
        tapTargetSize: tapTarget(node),
        density: VisualDensity.named(prop(node, "density")),
        textDirection: ctx.textDirection ?? TextDirection.ltr,
        textScale: ctx.textScale ?? 1,
      }),
    );
  };
}

const fabKinds: ReadonlySet<unknown> = new Set<FabKind>(["regular", "small", "large", "extended"]);

/** The FAB kind a node names; an unknown value is a regular FAB. */
function fabKind(value: unknown): FabKind {
  return fabKinds.has(value) ? (value as FabKind) : "regular";
}

const floatingActionButton: WidgetBuilder = (node, ctx) => {
  ctx.mark(node.id, "box", textOf(node));
  return named(
    node.id,
    buildFab({
      kind: fabKind(prop(node, "kind")),
      child: new RenderConstrainedBox({ additionalConstraints: BoxConstraints.tightFor({ width: 24, height: 24 }) }),
      tapTargetSize: tapTarget(node),
      textDirection: ctx.textDirection ?? TextDirection.ltr,
    }),
  );
};

/** A `ListTile` whose title, subtitle, leading and trailing are the widgets in the slots of that name. */
const listTile: WidgetBuilder = (node, ctx) => {
  const part = (name: string, role: TextRole): RenderBox | null => {
    const slot = node.slots?.[name];
    const text = slot === undefined ? undefined : textOf(slot);
    return text === undefined ? null : ctx.paragraph(text, material(ctx, role));
  };
  const dense = prop(node, "dense") === true;
  ctx.mark(node.id, "box", textOf(node));
  return named(
    node.id,
    buildListTile({
      leading: part("leading", "labelSmall"),
      title: part("title", "bodyLarge") ?? ctx.paragraph("", material(ctx, "bodyLarge")),
      subtitle: part("subtitle", "bodyMedium"),
      trailing: part("trailing", "labelSmall"),
      isDense: dense,
      isThreeLine: prop(node, "isThreeLine") === true,
      visualDensity: VisualDensity.named(prop(node, "density")),
      textDirection: ctx.textDirection ?? TextDirection.ltr,
    }),
  );
};

/** `Chip`, `FilterChip` and `InputChip`: the `label` slot's text inside the chip's padding and tap target. */
const chip: WidgetBuilder = (node, ctx) => {
  const labelSlot = "label";
  const slot = node.slots?.[labelSlot];
  ctx.mark(node.id, "box", slot === undefined ? undefined : textOf(slot));
  return named(
    node.id,
    buildChip({
      label: ctx.paragraph(slot === undefined ? "" : (textOf(slot) ?? ""), material(ctx, "labelLarge")),
      avatar: null,
      deleteIcon: null,
      selected: prop(node, "selected") === true,
      tapTargetSize: tapTarget(node),
      density: VisualDensity.named(prop(node, "density")),
      textScale: ctx.textScale ?? 1,
      textDirection: ctx.textDirection ?? TextDirection.ltr,
    }),
  );
};

/** A `TextField` under its `InputDecoration`: one line of `bodyLarge`, an optional helper or error text. */
const textField: WidgetBuilder = (node, ctx) => {
  const str = (name: string): string | null => {
    const value = prop(node, name);
    return typeof value === "string" ? value : null;
  };
  const subtext = str("errorText") ?? str("helperText");
  ctx.mark(node.id, "box", str("labelText") ?? undefined);
  return named(
    node.id,
    buildInputDecorator({
      input: new RenderEditableLine(ctx.paragraph("A", material(ctx, "bodyLarge"))),
      prefixIcon: null,
      suffixIcon: null,
      subtext: subtext === null ? null : ctx.paragraph(subtext, material(ctx, "bodySmall")),
      outline: prop(node, "border") === "outline",
      filled: prop(node, "filled") === true,
      isDense: prop(node, "isDense") === true,
      hasLabel: str("labelText") !== null,
      floating: (str("text") ?? "") !== "",
      floatingLabelHeight: 16,
      density: VisualDensity.named(prop(node, "density")),
      textDirection: ctx.textDirection ?? TextDirection.ltr,
    }),
  );
};

const ALIGNS: Readonly<Record<string, TextAlign>> = {
  center: TextAlign.center,
  end: TextAlign.end,
  right: TextAlign.right,
  left: TextAlign.left,
  justify: TextAlign.justify,
};
const OVERFLOWS: Readonly<Record<string, TextOverflow>> = {
  clip: TextOverflow.clip,
  ellipsis: TextOverflow.ellipsis,
  fade: TextOverflow.fade,
  visible: TextOverflow.visible,
};

/** A layout text style from a resolved one: its family first, then the theme's families as fallbacks. */
export function layoutTextStyle(t: ResolvedText, theme: ScreenTheme): TextStyle {
  const [family, ...fallback] = theme.fontFamilies;
  return {
    fontFamily: t.family ?? family,
    fontFamilyFallback: t.family === undefined ? fallback : theme.fontFamilies,
    fontSize: t.size,
    fontWeight: t.weight,
    ...(t.italic ? { fontStyle: FontStyle.italic } : {}),
    letterSpacing: t.letterSpacing,
    height: t.height,
    // Material 3's text styles spread the leading evenly above and below the line.
    leadingDistribution: TextLeadingDistribution.even,
  };
}

interface TextProps {
  readonly maxLines?: number;
  readonly align?: string;
  readonly overflow?: string;
  readonly softWrap: boolean;
}

function textPropsOf(props: Record<string, unknown>): TextProps {
  const maxLines = props["maxLines"];
  const align = props["textAlign"];
  const overflow = props["overflow"];
  return {
    ...(typeof maxLines === "number" && maxLines > 0 ? { maxLines } : {}),
    ...(typeof align === "string" ? { align } : {}),
    ...(typeof overflow === "string" ? { overflow } : {}),
    softWrap: props["softWrap"] !== false,
  };
}

/** How the canvas aligns a text: left and right are start and end in a left-to-right preview. */
const DRAW_ALIGNS: Readonly<Record<string, PlacedText["align"]>> = {
  center: "center",
  justify: "justify",
  end: "end",
  right: "end",
};
const DRAW_OVERFLOWS = new Set(["clip", "ellipsis", "fade", "visible"]);

function placedTextOf(t: ResolvedText, p: TextProps): PlacedText {
  const align = p.align === undefined ? undefined : DRAW_ALIGNS[p.align];
  return {
    size: t.size,
    weight: t.weight,
    height: t.height,
    letterSpacing: t.letterSpacing,
    italic: t.italic,
    ...(t.family === undefined ? {} : { family: t.family }),
    ...(t.decoration === undefined ? {} : { decoration: t.decoration }),
    ...(align === undefined ? {} : { align }),
    ...(p.maxLines === undefined ? {} : { maxLines: p.maxLines }),
    ...(p.overflow !== undefined && DRAW_OVERFLOWS.has(p.overflow)
      ? { overflow: p.overflow as NonNullable<PlacedText["overflow"]> }
      : {}),
  };
}

function paragraphOptionsOf(p: TextProps): ParagraphOptions {
  const align = p.align === undefined ? undefined : ALIGNS[p.align];
  const overflow = p.overflow === undefined ? undefined : OVERFLOWS[p.overflow];
  return {
    ...(p.maxLines === undefined ? {} : { maxLines: p.maxLines }),
    ...(align === undefined ? {} : { textAlign: align }),
    ...(overflow === undefined ? {} : { overflow }),
    ...(p.softWrap ? {} : { softWrap: false }),
  };
}

/** Builds `node` with its type's builder; an untyped node by its structure, an unknown type as a placeholder. */
function buildWith(builders: ReadonlyMap<string, WidgetBuilder>, node: WidgetNode, ctx: WidgetContext): RenderBox {
  const builder = node.type === undefined ? undefined : builders.get(node.type);
  if (builder !== undefined) {
    return builder(node, ctx);
  }
  // An untyped node is drawn by its structure: a control when it handles events, else its content.
  if (node.type === undefined) {
    return node.events === undefined ? wrapper(node, ctx) : control(node, ctx);
  }
  return labelled(node, ctx, node.type, "placeholder");
}

/** A paragraph of `text` in `style`, with the screen's direction and scale and the builder's options. */
function paragraphOf(
  text: string,
  style: TextStyle,
  o: ParagraphOptions | undefined,
  screen: LayoutScreenOptions,
  textScale: number,
): RenderParagraph {
  return new RenderParagraph({
    text: o?.spans === undefined ? { text, style } : { style, children: o.spans },
    textDirection: o?.textDirection ?? screen.textDirection ?? TextDirection.ltr,
    textScaler: textScale === 1 ? undefined : TextScaler.linear(textScale),
    engine: screen.engine,
    ...(o?.maxLines === undefined ? {} : { maxLines: o.maxLines }),
    ...(o?.textAlign === undefined ? {} : { textAlign: o.textAlign }),
    ...(o?.overflow === undefined ? {} : { overflow: o.overflow }),
    ...(o?.softWrap === undefined ? {} : { softWrap: o.softWrap }),
  });
}

/** How a paragraph a component lays out itself is drawn: the style it was measured in. */
function placedOfStyle(s: TextStyle, options: ParagraphOptions | undefined): PlacedText {
  const size = s.fontSize ?? 14;
  return {
    size,
    weight: s.fontWeight ?? 400,
    height: s.height ?? 1.2,
    letterSpacing: s.letterSpacing ?? 0,
    italic: s.fontStyle === FontStyle.italic,
    ...(options?.maxLines === undefined ? {} : { maxLines: options.maxLines }),
  };
}

/** What a painted screen's `Text` is laid out with and drawn in: its resolved style and its paragraph settings. */
export function paintedTextOf(
  node: WidgetNode,
  paint: PaintTheme,
  theme: ScreenTheme,
  base?: ResolvedText,
): { placed: PlacedText; style: TextStyle; options: ParagraphOptions } {
  const props = (node.props ?? {}) as Record<string, unknown>;
  const t = resolveTextStyle(props["style"], paint, base);
  const p = textPropsOf(props);
  return { placed: placedTextOf(t, p), style: layoutTextStyle(t, theme), options: paragraphOptionsOf(p) };
}

/** The runs of a `TextSpan` document value, each span's style resolved over its parent's (`TextSpan.build`). */
function runsOf(span: unknown, paint: PaintTheme, inherited: ResolvedText, runs: PlacedRun[] = []): PlacedRun[] {
  if (typeof span !== "object" || span === null) {
    return runs;
  }
  const record = span as Record<string, unknown>;
  const style = resolveTextStyle(record["style"], paint, inherited);
  if (typeof record["text"] === "string" && record["text"] !== "") {
    runs.push({ ...style, text: record["text"] });
  }
  for (const child of Array.isArray(record["children"]) ? record["children"] : []) {
    runsOf(child, paint, style, runs);
  }
  return runs;
}

/** What a painted screen's `RichText` is laid out with and drawn in: a run per styled span. */
export function paintedRichTextOf(
  node: WidgetNode,
  paint: PaintTheme,
  theme: ScreenTheme,
): { text: string; placed: PlacedText; style: TextStyle; options: ParagraphOptions } {
  const props = (node.props ?? {}) as Record<string, unknown>;
  const base = resolveTextStyle(undefined, paint);
  const runs = runsOf(props["textSpan"], paint, base);
  const p = textPropsOf(props);
  return {
    text: runs.map((r) => r.text).join(""),
    placed: { ...placedTextOf(base, p), spans: runs },
    style: layoutTextStyle(base, theme),
    options: {
      ...paragraphOptionsOf(p),
      spans: runs.map((r) => ({ text: r.text, style: layoutTextStyle(r, theme) })),
    },
  };
}

/** The builders of the widget types the canvas draws; extend with new types. */
export const defaultWidgetBuilders: ReadonlyMap<string, WidgetBuilder> = new Map<string, WidgetBuilder>([
  [ROUTE_TYPE, (node, ctx) => buildPageRoute(node, ctx)],
  [
    "Text",
    (node, ctx) => {
      const data = typeof node.props?.data === "string" ? node.props.data : "";
      if (ctx.paint === undefined) {
        ctx.mark(node.id, "text", data);
        return named(node.id, ctx.paragraph(data));
      }
      const { placed, style, options } = paintedTextOf(node, ctx.paint, ctx.theme);
      ctx.mark(node.id, "text", data, placed);
      return named(node.id, ctx.paragraph(data, style, options));
    },
  ],
  ["Column", faithful((node, ctx) => flex(Axis.vertical, node, ctx))],
  ["Row", faithful(row)],
  ["ListView", faithful((node, ctx) => flex(Axis.vertical, node, ctx))],
  ["Scaffold", scaffold],
  ["Center", faithful(wrapper)],
  ["Padding", faithful(wrapper)],
  ["SizedBox", faithful(wrapper)],
  ["Container", faithful(wrapper)],
  ["ColoredBox", faithful(wrapper)],
  ["Align", faithful(wrapper)],
  ["SafeArea", faithful(wrapper)],
  ["Expanded", faithful(wrapper)],
  ["Flexible", faithful(wrapper)],
  ["SingleChildScrollView", faithful(wrapper)],
  ["FilledButton", faithful(materialButton("filled"))],
  ["FilledTonalButton", faithful(materialButton("filledTonal"))],
  ["ElevatedButton", faithful(materialButton("elevated"))],
  ["OutlinedButton", faithful(materialButton("outlined"))],
  ["TextButton", faithful(materialButton("text"))],
  ["IconButton", faithful(materialButton("icon"))],
  ["FloatingActionButton", faithful(floatingActionButton)],
  ["ListTile", faithful(listTile)],
  ["Chip", faithful(chip)],
  ["FilterChip", faithful(chip)],
  ["InputChip", faithful(chip)],
  ["TextField", faithful(textField)],
  ["TextFormField", faithful(control)],
  ["CupertinoPageScaffold", wrapper],
  ["CupertinoTabScaffold", wrapper],
  ["CupertinoListSection", faithful(listSection)],
  ...materialWidgetBuilders,
  ...layer2WidgetBuilders,
  ...cupertinoWidgetBuilders,
  ...sceneWidgetBuilders,
  ...structuralWidgetBuilders,
  ["TabBar", faithful(legacyBuilder(materialWidgetBuilders, "TabBar"))],
  ...cupertinoComponents.map((type): [string, WidgetBuilder] => [
    type,
    faithful(legacyBuilder([...cupertinoWidgetBuilders], type)),
  ]),
]);

/** The builder `list` registers for `type`, as the screen's approximation under a faithful builder. */
function legacyBuilder(list: ReadonlyArray<readonly [string, WidgetBuilder]>, type: string): WidgetBuilder {
  return list.find(([t]) => t === type)?.[1] ?? wrapper;
}

/** Options of [layoutScreen]. */
export interface LayoutScreenOptions {
  readonly engine: ParagraphEngine;
  readonly theme?: ScreenTheme;
  /** The app bar title; the bar is drawn when the root has an `appBar` slot. */
  readonly title?: string;
  readonly builders?: ReadonlyMap<string, WidgetBuilder>;
  /** The ambient text scale factor of the preview (default 1): A11Y-005. */
  readonly textScale?: number;
  /** The ambient text direction, right to left for `ar` and `he` (default left to right): I18N-010. */
  readonly textDirection?: TextDirection;
  /** The preview's locale (a BCP 47 tag such as `de-DE`); a widget that takes its region from it reads it here. */
  readonly locale?: string | undefined;
  /** The height of the device frame the screen is drawn in; widgets sized by a share of it use it. */
  readonly deviceHeight?: number | undefined;
  /** The colours to paint with; without it the boxes carry no paint (STU-005). */
  readonly paint?: PaintTheme | undefined;
  /** The device's system areas (status bar, cutouts, home indicator) on a painted screen; none when absent (PC-11). */
  readonly viewPadding?: ViewPadding | undefined;
  /** A live screen (PC-15): scroll views scroll inside the device, by their `x-studio.scroll` offsets. */
  readonly live?: boolean | undefined;
  /**
   * Only what the layout finds is wanted, as the device range check lays a screen out on many devices (build log row
   * 453): no box is placed or painted, and the result has no boxes and no heights.
   */
  readonly findingsOnly?: boolean | undefined;
}

/**
 * The boxes of a dialog or sheet page's opener, each with the foot of its route: the device's, below which the opener
 * shows nothing (PC-13, build log row 400).
 */
function backdropFeet(
  view: RenderObject,
  rects: ReadonlyMap<string, { y: number; h: number }>,
): ReadonlyMap<string, number> {
  const feet = new Map<string, number>();
  for (const { ids, scrim } of routeBackdrops(view)) {
    const r = scrim === null ? undefined : rects.get(scrim);
    const foot = r === undefined ? Number.POSITIVE_INFINITY : r.y + r.h;
    for (const id of ids) {
      feet.set(id, foot);
    }
  }
  return feet;
}

/**
 * What a box's text takes from its measure: the scale it is drawn at, the lines its component limits it to (an app bar's title,
 * a chip's label stay on one) where the text sets no `maxLines` of its own, and that its lines run on past its box.
 */
function drawnAsMeasured(style: PlacedText | undefined, measure: TextMeasure | undefined): Partial<Placed> {
  if (measure === undefined) {
    return {};
  }
  const { scale, zoom = 1, lines, overflow, unwrapped } = measure;
  const scaled = scale === 1 ? {} : { textScale: scale };
  if (style === undefined) {
    return scaled;
  }
  const limit = style.maxLines === undefined && lines !== undefined ? { maxLines: lines, overflow } : {};
  const cut = unwrapped === true ? { softWrap: false as const } : {};
  const spaced = <T extends { readonly letterSpacing: number }>(t: T): T => ({
    ...t,
    letterSpacing: t.letterSpacing * zoom,
  });
  const spans = style.spans === undefined || zoom === 1 ? {} : { spans: style.spans.map(spaced) };
  return { ...scaled, textStyle: { ...(zoom === 1 ? style : spaced(style)), ...spans, ...limit, ...cut } };
}

/** `rects` for the painters, each scaled text's with the text scale it was laid out with. */
function paintRects(
  rects: ReadonlyMap<string, Rect>,
  measures: ReadonlyMap<string, TextMeasure>,
): ReadonlyMap<string, Rect> {
  if (measures.size === 0) {
    return rects;
  }
  const out = new Map(rects);
  for (const [id, { scale }] of measures) {
    const r = rects.get(id);
    if (r !== undefined && scale !== 1) {
      out.set(id, { ...r, textScale: scale });
    }
  }
  return out;
}

/**
 * The laid-out boxes of a screen, with how each is drawn and, when painted, its paint; an opener's boxes below its
 * route's foot are left out, as the device does not show them.
 */
function placedBoxes(
  rects: ReadonlyMap<string, PlacedRect>,
  marks: ReadonlyMap<string, { kind: PlacedKind; text?: string; textStyle?: PlacedText }>,
  measures: ReadonlyMap<string, TextMeasure>,
  paints: ReadonlyMap<string, NodePaint> | undefined,
  rootId: string,
  backdrop: ReadonlyMap<string, number>,
): Placed[] {
  const boxes: Placed[] = [];
  for (const [id, r] of rects) {
    if (id === rootId || r.y >= (backdrop.get(id) ?? Number.POSITIVE_INFINITY)) {
      continue;
    }
    const mark = marks.get(id) ?? { kind: "box" as const };
    const paint = paints?.get(id);
    const drawn = drawnAsMeasured(mark.textStyle, measures.get(id));
    const { x, y, w, h, turn } = r;
    const turned = turn === undefined ? {} : { turn };
    boxes.push({ id, ...mark, ...drawn, x, y, w, h, ...turned, ...(paint === undefined ? {} : { paint }) });
  }
  return boxes;
}

/** The lowest a box reaches on the screen: its foot, or the lowest corner of one that is turned. */
function footOf({ x, y, w, h, turn }: PlacedRect): number {
  if (turn === undefined) {
    return y + h;
  }
  const [, b, , d, , ty] = turn;
  return Math.max(b * x, b * (x + w)) + Math.max(d * y, d * (y + h)) + ty;
}

/**
 * How high a screen's content reaches: its root's height, or on a painted screen the lowest box — a page scaffold is
 * as high as the device while its scroll view's content runs on below it (PC-12, STU-056). A dialog or sheet page's
 * opener is a backdrop at the device's size: its boxes do not count (build log row 400).
 */
function contentHeightOf(
  rects: ReadonlyMap<string, PlacedRect>,
  rootId: string,
  paints: ReadonlyMap<string, NodePaint> | undefined,
  backdrop: ReadonlyMap<string, number>,
): number {
  let height = rects.get(rootId)?.h ?? 0;
  if (paints !== undefined) {
    for (const [id, r] of rects) {
      if (!backdrop.has(id)) {
        height = Math.max(height, footOf(r));
      }
    }
  }
  return height;
}

/**
 * The root's box: built as it is, or on a live screen a root scroll view in a viewport as high as the device (PC-15).
 */
function rootBox(root: WidgetNode, ctx: WidgetContext, theme: ScreenTheme): RenderBox {
  const built = ctx.build(root);
  if (ctx.live === undefined || !BODY_SCROLLS.has(root.type ?? "")) {
    return built;
  }
  return new RenderConstrainedBox({
    additionalConstraints: BoxConstraints.tightFor({
      width: ctx.available(),
      height: ctx.deviceHeight ?? theme.viewportHeight,
    }),
    child: pageBody(built, root, ctx),
  });
}

/** Where a painted, live screen's scroll views report (PC-15); none on a design screen. */
function liveOf(options: LayoutScreenOptions, sink: ScrollExtent[]): ScrollExtent[] | undefined {
  return options.live === true && options.paint !== undefined ? sink : undefined;
}

/**
 * A laid-out screen; a live one is the device's view, nothing running past the frame, with its scroll extents. A design
 * screen's frame is as high as its root: the device's height, or the page grown by its scroll content (ADR-0111).
 */
function screenResult(
  boxes: Placed[],
  height: number,
  root: number,
  ctx: WidgetContext,
  options: LayoutScreenOptions,
): ScreenLayout {
  const device = options.deviceHeight ?? ctx.theme.viewportHeight;
  if (ctx.live !== undefined) {
    const frameHeight = options.deviceHeight ?? height;
    return { boxes, contentHeight: frameHeight, frameHeight, scrolls: ctx.live };
  }
  const frameHeight = Math.max(device, root);
  return { boxes, contentHeight: height, frameHeight };
}

/** The named owners (nearest ancestor with a debug id) of the paragraphs that overflowed, once each (PC-32). */
function overflowingOwners(paragraphs: readonly RenderParagraph[]): string[] {
  const out = new Set<string>();
  for (const p of paragraphs) {
    let at: RenderObject | null = p;
    while (p.overflowed && at !== null && at.debugId === null) {
      at = at.parent;
    }
    if (p.overflowed && at?.debugId != null) {
      out.add(at.debugId.split("#")[0] as string);
    }
  }
  return [...out];
}

/**
 * A layout with what the layout found: the widgets whose text overflowed, those it could not size, and those it could
 * not build, when any.
 */
function withFindings(
  result: ScreenLayout,
  overflowing: string[],
  unbounded: string[],
  unbuilt: readonly UnbuiltWidget[],
  flexOverflows: readonly FlexOverflow[],
): ScreenLayout {
  return {
    ...result,
    ...(overflowing.length === 0 ? {} : { overflowing }),
    ...(unbounded.length === 0 ? {} : { unbounded }),
    ...(unbuilt.length === 0 ? {} : { unbuilt }),
    ...(flexOverflows.length === 0 ? {} : { flexOverflows }),
  };
}

/**
 * The flexes whose children overflow their main axis (`RenderFlex.overflow`, 0 within Flutter's precision tolerance),
 * at their nearest named owner, once each with its largest overflow, in tree order (build log row 423). The pixels are
 * rounded to whole ones, at least 1, as an overflow beyond the tolerance is one Flutter reports.
 */
function flexOverflowsOf(view: RenderObject, root: WidgetNode | null | undefined): FlexOverflow[] {
  const out = new Map<string, FlexOverflow>();
  const visit = (node: RenderObject): void => {
    const id = node instanceof RenderFlex && node.overflow > 0 ? namedOwnerOf(node) : undefined;
    if (node instanceof RenderFlex && id !== undefined) {
      const pixels = Math.max(1, Math.round(node.overflow));
      const side = node.direction === Axis.vertical ? "bottom" : "right";
      const known = out.get(id);
      if ((known?.pixels ?? 0) < pixels) {
        out.set(id, { id, type: known?.type ?? typeOfNode(root, id), side, pixels });
      }
    }
    node.visitChildren(visit);
  };
  visit(view);
  return [...out.values()];
}

/** The node id of the nearest ancestor of `node` with a debug id, `node` itself included; undefined when none has. */
function namedOwnerOf(node: RenderObject): string | undefined {
  let at: RenderObject | null = node;
  while (at !== null && at.debugId === null) {
    at = at.parent;
  }
  return at?.debugId?.split("#")[0];
}

/** The named owners (nearest ancestor with a debug id, the box's own included) of the boxes laid out unbounded, once each. */
function unboundedOwners(root: RenderObject): string[] {
  const out = new Set<string>();
  const visit = (node: RenderObject): void => {
    if (node instanceof RenderBox && node.unboundedSize) {
      let at: RenderObject | null = node;
      while (at !== null && at.debugId === null) {
        at = at.parent;
      }
      if (at?.debugId != null) {
        out.add(at.debugId.split("#")[0] as string);
      }
    }
    node.visitChildren(visit);
  };
  visit(root);
  return [...out];
}

/**
 * The flex widgets that laid flexible children out under an unbounded main axis (`RenderFlex.unboundedFlex`), at their
 * nearest named owner, once each: the canvas lays them out as a release build does, while a debug build on the device
 * reports an error and draws nothing (build log row 391).
 */
function unboundedFlexes(view: RenderObject, root: WidgetNode | null | undefined): UnbuiltWidget[] {
  const out = new Map<string, UnbuiltWidget>();
  const visit = (node: RenderObject): void => {
    if (node instanceof RenderFlex && node.unboundedFlex) {
      let at: RenderObject | null = node;
      while (at !== null && at.debugId === null) {
        at = at.parent;
      }
      if (at?.debugId != null) {
        const id = at.debugId.split("#")[0] as string;
        const reason = "flexible children under an unbounded main axis";
        out.set(id, { id, type: typeOfNode(root, id), reason, failsInDebug: true });
      }
    }
    node.visitChildren(visit);
  };
  visit(view);
  return [...out.values()];
}

/**
 * The widgets of `unbounded` (`unboundedOwners`) as ones a device cannot lay out. A `NestedScrollView` and what is in it
 * are left out: the canvas lays its body out without a height, a device gives it the viewport's.
 */
function unsizedWidgets(unbounded: readonly string[], root: WidgetNode | null | undefined): UnbuiltWidget[] {
  const out: UnbuiltWidget[] = [];
  const pending: WidgetNode[] = root === null || root === undefined ? [] : [root];
  for (let node = pending.pop(); node !== undefined; node = pending.pop()) {
    if (node.type !== "NestedScrollView") {
      if (unbounded.includes(node.id)) {
        out.push({ id: node.id, type: node.type ?? "", reason: "no limit on its size", unsized: true });
      }
      pending.push(...(node.children ?? []), ...Object.values(node.slots ?? {}).flat());
    }
  }
  return out;
}

/** The widgets of `unbuilt` by their ids, then those of `laidOut` that are not among them, once each. */
function unbuiltWidgets(
  unbuilt: ReadonlyMap<string, UnbuiltWidget>,
  laidOut: readonly UnbuiltWidget[],
): readonly UnbuiltWidget[] {
  const found = new Map(unbuilt);
  for (const widget of laidOut) {
    if (!found.has(widget.id)) {
      found.set(widget.id, widget);
    }
  }
  return [...found.values()];
}

/** The type of the node with `id` in the tree under `root`; empty when none has it. */
function typeOfNode(root: WidgetNode | null | undefined, id: string): string {
  const pending: WidgetNode[] = root === null || root === undefined ? [] : [root];
  for (let node = pending.pop(); node !== undefined; node = pending.pop()) {
    if (node.id === id) {
      return node.type ?? "";
    }
    pending.push(...(node.children ?? []), ...Object.values(node.slots ?? {}).flat());
  }
  return "";
}

/** The root's id when it is a `Scaffold` on a painted screen: the page's own scaffold (PC-12). */
function pageScaffoldOf(root: WidgetNode | null | undefined, options: LayoutScreenOptions): string | undefined {
  // Under a dialog or sheet page, the page that opens it is the device's page (PC-13).
  const page = root === null || root === undefined ? undefined : (routeParts(root)?.below ?? root);
  return options.paint !== undefined && page?.type === "Scaffold" ? page.id : undefined;
}

/**
 * The view padding of a painted screen (PC-11): the whole of it for the page's app bar, the body's (none at the top
 * below an app bar), and the root the app bar belongs to with the status bar it reaches under.
 */
function pageInsets(
  root: WidgetNode | null | undefined,
  options: LayoutScreenOptions,
): {
  readonly hasBar: boolean;
  readonly full?: ViewPadding;
  readonly body?: ViewPadding;
  readonly pageBar?: { root: string; top: number };
} {
  // A painted page's own Scaffold places its app bar itself (PC-12); elsewhere the screen lays the app bar out above.
  const hasBar = root?.slots?.["appBar"] !== undefined && pageScaffoldOf(root, options) === undefined;
  const full = options.paint === undefined ? undefined : options.viewPadding;
  if (full === undefined) {
    return { hasBar };
  }
  if (!hasBar || root === null || root === undefined) {
    return { hasBar, full, body: full };
  }
  return { hasBar, full, body: { ...full, top: 0 }, pageBar: { root: root.id, top: full.top } };
}

/** The placed and painted boxes of a laid-out screen and its heights. */
function placedResult(
  view: RenderObject,
  root: WidgetNode | null | undefined,
  marks: ReadonlyMap<string, { kind: PlacedKind; text?: string; textStyle?: PlacedText }>,
  rootId: string,
  ctx: WidgetContext,
  options: LayoutScreenOptions,
): ScreenLayout {
  const rects = placedRects(view);
  const measures = measuredTexts(view);
  const paints =
    options.paint === undefined
      ? undefined
      : paintTree(
          root as PaintNode | null | undefined,
          paintRects(rects, measures),
          options.locale === undefined ? options.paint : { ...options.paint, locale: options.locale },
        );
  const backdrop = backdropFeet(view, rects);
  return screenResult(
    placedBoxes(rects, marks, measures, paints, rootId, backdrop),
    contentHeightOf(rects, rootId, paints, backdrop),
    rects.get(rootId)?.h ?? 0,
    ctx,
    options,
  );
}

/** Lays one screen out at the theme's device width, text by the paragraph engine. */
export function layoutScreen(input: WidgetNode | null | undefined, options: LayoutScreenOptions): ScreenLayout {
  const theme = options.theme ?? defaultScreenTheme;
  // The tree as the device draws it at this width: its size-class layers applied (WGT-010, PC-33).
  const root = withImpliedButtons(atSizeClass(input, theme.width));
  const builders = options.builders ?? defaultWidgetBuilders;
  const marks = new Map<string, { kind: PlacedKind; text?: string; textStyle?: PlacedText }>();
  const paragraphs: RenderParagraph[] = [];
  const [family, ...fallback] = theme.fontFamilies;
  const style: TextStyle = { fontSize: theme.fontSize, fontFamily: family, fontFamilyFallback: fallback };
  // A painted screen is laid out as the device lays it out, edge to edge; otherwise with a design-time page padding.
  const pagePadding = options.paint === undefined ? theme.pagePadding : 0;
  const widths: number[] = [theme.width - 2 * pagePadding];
  const owners: { id: string; count: number }[] = [];
  const textScale = options.textScale ?? 1;
  const rootId = "root";
  const live: ScrollExtent[] = [];
  const unbuilt = new Map<string, UnbuiltWidget>();
  let reports = 0;
  const insets = pageInsets(root, options);
  const hasBar = insets.hasBar;
  // The page's app bar is laid out under the whole view padding; the body below it has none at the top.
  let padding = insets.full;
  const ctx: WidgetContext = {
    get viewPadding() {
      return padding;
    },
    pageBar: insets.pageBar,
    pageScaffold: pageScaffoldOf(root, options),
    failed(id, type, reason) {
      // A widget built twice (measured, then laid out) is named once, but each report counts (`failures`).
      reports += 1;
      unbuilt.set(id, { id, type, reason });
    },
    failures: () => reports,
    live: liveOf(options, live),
    withViewPadding(next, build) {
      const kept = padding;
      padding = next;
      try {
        return build();
      } finally {
        padding = kept;
      }
    },
    engine: options.engine,
    theme,
    textScale,
    textDirection: options.textDirection ?? TextDirection.ltr,
    locale: options.locale,
    deviceHeight: options.deviceHeight,
    build(node, width) {
      if (width !== undefined) {
        widths.push(width);
      }
      // On a painted screen the texts a Layer 2 component lays out itself are its parts, drawn where they sit.
      const owns = options.paint !== undefined && layer2Types.has(node.type ?? "");
      if (owns) {
        owners.push({ id: node.id, count: 0 });
      }
      try {
        return buildWith(builders, node, ctx);
      } finally {
        if (width !== undefined) {
          widths.pop();
        }
        if (owns) {
          owners.pop();
        }
      }
    },
    available: () => widths.at(-1) ?? theme.width,
    paragraph(text, override, paragraphOptions) {
      const p = paragraphOf(text, override ?? style, paragraphOptions, options, textScale);
      paragraphs.push(p);
      const owner = owners.at(-1);
      if (owner !== undefined) {
        p.debugId = `${owner.id}#p${owner.count++}`;
        marks.set(p.debugId, { kind: "text", text, textStyle: placedOfStyle(override ?? style, paragraphOptions) });
      }
      return p;
    },
    mark(id, kind, text, textStyle) {
      marks.set(id, {
        kind,
        ...(text === undefined ? {} : { text }),
        ...(textStyle === undefined ? {} : { textStyle }),
      });
    },
    ...(options.paint === undefined ? {} : { paint: options.paint }),
  };
  if (hasBar) {
    ctx.mark("appBar", "box", options.title);
  }
  const bar = hasBar ? [appBarOf(root, ctx, theme, options.paint !== undefined)] : [];
  padding = insets.body;
  const content = named(
    rootId,
    new RenderFlex({
      direction: Axis.vertical,
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      textDirection: ctx.textDirection ?? TextDirection.ltr,
      children: [
        ...bar,
        new RenderPadding({
          padding: EdgeInsets.all(pagePadding),
          child: new RenderConstrainedBox({
            additionalConstraints: rootConstraints(root ?? undefined, theme, options),
            child: root ? rootBox(root, ctx, theme) : null,
          }),
        }),
      ],
    }),
  );
  const view = new RenderView({
    size: new Size(theme.width, MEASURE_HEIGHT),
    child: new RenderPositionedBox({
      alignment: Alignment.topLeft,
      // As wide as the screen, so that a right-to-left page starts at its right edge.
      child: new RenderConstrainedBox({
        additionalConstraints: BoxConstraints.tightFor({ width: theme.width }),
        child: content,
      }),
    }),
  });
  // The canvas contains sizes that are not finite (#212): a widget without a bound is kept small and named.
  const owner = new PipelineOwner({ containUnbounded: true });
  owner.rootNode = view;
  view.prepareInitialFrame();
  try {
    owner.flushLayout();
    const result: ScreenLayout =
      options.findingsOnly === true
        ? { boxes: [], contentHeight: 0, frameHeight: 0 }
        : placedResult(view, root, marks, rootId, ctx, options);
    const unbounded = unboundedOwners(view);
    return withFindings(
      result,
      overflowingOwners(paragraphs),
      unbounded,
      unbuiltWidgets(unbuilt, [...unboundedFlexes(view, root), ...unsizedWidgets(unbounded, root)]),
      flexOverflowsOf(view, root),
    );
  } finally {
    for (const p of paragraphs) {
      p.dispose();
    }
  }
}
