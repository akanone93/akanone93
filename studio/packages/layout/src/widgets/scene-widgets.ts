// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The screen builders of the widget types the layout engine ports and the
 * conformance suite verifies (STU-005): boxes, flex and stack layouts, scroll
 * views and slivers, and the Material composites. A screen node is turned into
 * a scene node (`../scene/scene.ts`) and built by the same `buildNode` the
 * conformance scenes use, so the canvas and the goldens share one code path.
 * A document spells some props differently from a scene; `sceneProps` and
 * `sceneChildren` are the only places that translate.
 */

import { decorationInsets } from "../animated.ts";
import { BoxConstraints } from "../flutter/constraints.ts";
import { Offset, TextDirection } from "../flutter/geometry.ts";
import { RenderConstrainedBox } from "../flutter/proxy-box.ts";
import { RenderFractionalTranslation, RenderIntrinsicWidth } from "../flutter/proxy-boxes.ts";
import type { RenderBox } from "../flutter/render-box.ts";
import { TextScaler, type TextStyle } from "../flutter/text-style.ts";
import { CHIP_TYPES } from "../paint/chips.ts";
import { fieldModel, fieldSceneProps, inputStyleOf } from "../paint/fields.ts";
import { type PaintTheme, resolveColor } from "../paint/paint.ts";
import { ownTextStyle, resolveTextStyle, typeRoleOf } from "../paint/text-style.ts";
import { TILE_TYPES } from "../paint/tiles.ts";
import { materialFontFamily } from "../scene/material-scene.ts";
import {
  buildNode,
  hostType,
  type SceneNode,
  type SceneText,
  supportedTypes,
  type ViewPadding,
} from "../scene/scene.ts";
import type { ParagraphEngine } from "../text/paragraph-engine.ts";
import { FontStyle } from "../text/paragraph-engine.ts";
import { layer2Types } from "./layer2.ts";
import { preferredHeightOf } from "./page-scaffold.ts";
import type { PlacedText, WidgetBuilder, WidgetContext, WidgetNode } from "./screen.ts";
import { layoutTextStyle, paintedTextOf } from "./screen.ts";
import { placeholder } from "./structural.ts";

/** Types built from a scene node wherever they appear in a screen. */
const boxTypes: readonly string[] = [
  "ConstrainedBox",
  "LimitedBox",
  "FittedBox",
  "AspectRatio",
  "FractionallySizedBox",
  "Baseline",
  "ClipOval",
  "ClipRRect",
  "Opacity",
  "Transform",
  "DecoratedBox",
  "AnimatedContainer",
  "AnimatedPadding",
  "AnimatedAlign",
  "AnimatedOpacity",
  "AnimatedPositioned",
  "Flex",
  "Stack",
  "IndexedStack",
  "Positioned",
  "PositionedDirectional",
  "Spacer",
  "Wrap",
  "Table",
];

/** Scroll views, built as shrink-wrapping viewports: a screen has no scroll offset to show. */
const scrollTypes: readonly string[] = [
  "GridView",
  "PageView",
  "CustomScrollView",
  "NestedScrollView",
  "ReorderableListView",
];

/** Slivers: a viewport lays them out, so one on its own is wrapped in a viewport. */
const sliverTypes: readonly string[] = [
  "SliverToBoxAdapter",
  "SliverList",
  "SliverGrid",
  "SliverFillRemaining",
  "SliverPadding",
  "SliverPersistentHeader",
  "SliverAppBar",
];

/** Material composites: everything below them is built by the scene, so their text takes the Material styles. */
const compositeTypes: readonly string[] = [
  "AppBar",
  "Drawer",
  "NavigationBar",
  "NavigationRail",
  "Icon",
  "ActionChip",
  "ChoiceChip",
  "Card",
  "Badge",
  "Checkbox",
  "Radio",
  "Switch",
  "Divider",
  "VerticalDivider",
  "CircleAvatar",
  "CircularProgressIndicator",
  "LinearProgressIndicator",
  "BackButton",
  "CloseButton",
  "Slider",
  "RangeSlider",
  "CheckboxListTile",
  "SwitchListTile",
  "RadioListTile",
  "SearchBar",
  "SearchAnchor",
  "BottomNavigationBar",
  "ExpansionTile",
  "Autocomplete",
  "BottomAppBar",
  "CalendarDatePicker",
  "DataTable",
  "DropdownMenu",
  "MaterialBanner",
  "MenuAnchor",
  "NavigationDrawer",
  "PopupMenuButton",
  "SegmentedButton",
  "Stepper",
];

/** The slot of a document node whose widgets are a list, and so arrive as `children`; scenes name the part the same. */
const listSlots: Readonly<Record<string, string>> = { AppBar: "actions", MaterialBanner: "actions" };

/** Slots of the item templates of a list, grid or page view; the other states have no design-time view. */
const templateSlots: ReadonlySet<string> = new Set(["item"]);

/** Document slots a scene has no part for. */
const unusedSlots: ReadonlySet<string> = new Set(["empty", "loading", "error", "header", "footer"]);

/** What a node being converted needs: the screen's context and the render objects it built for the scene. */
interface Bridge {
  readonly ctx: WidgetContext;
  readonly hosts: Map<string, RenderBox>;
  /** The texts of a painted screen waiting for the style the scene lays them out in: their data and how they draw. */
  readonly texts: Map<string, { readonly data: string; readonly placed: PlacedText }>;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

/** An implicit animation's props: the document holds the end state, which is the scene's `to`. */
function animated(props: Record<string, unknown>): Record<string, unknown> {
  return { from: {}, to: props };
}

/**
 * `Transform`: the document's `offset`, `angle`, `scale`/`scaleX`/`scaleY` and `flipX`/`flipY`, as the scene's
 * translate, rotate, scale and flip, about the middle unless it says otherwise, as the runtime's builder has it.
 */
function transformProps(props: Record<string, unknown>): Record<string, unknown> {
  const offset = isRecord(props["offset"]) ? props["offset"] : {};
  const scale = props["scale"] ?? 1;
  const origin = isRecord(props["origin"]) ? { origin: [props["origin"]["dx"] ?? 0, props["origin"]["dy"] ?? 0] } : {};
  return {
    translate: [offset["dx"] ?? 0, offset["dy"] ?? 0],
    rotate: props["angle"] ?? 0,
    scale: [(props["scaleX"] ?? scale) as number, (props["scaleY"] ?? scale) as number],
    flip: [props["flipX"] === true, props["flipY"] === true],
    alignment: props["alignment"] ?? "center",
    ...origin,
  };
}

/** The props of a document node as its scene node reads them. */
function sceneProps(type: string, props: Record<string, unknown>): Record<string, unknown> {
  switch (type) {
    case "AnimatedContainer":
    case "AnimatedPadding":
    case "AnimatedAlign":
    case "AnimatedOpacity":
    case "AnimatedPositioned":
      return animated(props);
    case "Transform":
      return transformProps(props);
    case "ConstrainedBox":
      return isRecord(props["constraints"]) ? { ...props["constraints"] } : {};
    case "DecoratedBox":
      return {};
    case "PageView":
      // A pixel of cache lays out the next page past the viewport, which the canvas shows faded (build log #96).
      // A PageView pages across unless it says otherwise, the widget's default (build log #98).
      return {
        ...props,
        shrinkWrap: true,
        scrollDirection: props["scrollDirection"] ?? "horizontal",
        cacheExtent: props["cacheExtent"] ?? 1,
      };
    case "GridView":
    case "CustomScrollView":
    case "NestedScrollView":
    case "ReorderableListView":
      return { ...props, shrinkWrap: true };
    default:
      return props;
  }
}

/** Cupertino widgets a painted screen builds from scene nodes, their texts and icons with them. */
export const cupertinoComponents: readonly string[] = [
  "CupertinoButton",
  "CupertinoSwitch",
  "CupertinoSlider",
  "CupertinoActivityIndicator",
  "CupertinoNavigationBar",
  "CupertinoTabBar",
  "CupertinoTextField",
  "CupertinoListTile",
  "CupertinoSlidingSegmentedControl",
];

/** Material components a painted screen builds from scene nodes, their texts and icons with them. */
const componentTypes: readonly string[] = [
  "CupertinoListSection",
  "FilledButton",
  "FilledTonalButton",
  "ElevatedButton",
  "OutlinedButton",
  "TextButton",
  "IconButton",
  "FloatingActionButton",
  "Chip",
  "FilterChip",
  "InputChip",
  "ListTile",
  "TabBar",
  ...cupertinoComponents,
];

/**
 * The types a painted screen builds from scene nodes too, as Flutter lays them out (STU-005): the flex, padding, size
 * and alignment widgets every screen is made of, and the containers and scroll views the scene spells otherwise.
 */
export const faithfulTypes: ReadonlySet<string> = new Set([
  "Column",
  "Row",
  "Padding",
  "SizedBox",
  "Center",
  "Align",
  "Expanded",
  "Flexible",
  "Container",
  "ColoredBox",
  "SafeArea",
  "SingleChildScrollView",
  "ListView",
  "TextField",
  "TextFormField",
  ...componentTypes,
]);

/** Whether `type` is built from a scene node, given whether its parent is a composite and the screen is painted. */
function converts(type: string | undefined, deep: boolean, painted: boolean): boolean {
  if (type === undefined) {
    return false;
  }
  if (painted && faithfulTypes.has(type)) {
    return true;
  }
  if (painted && layer2Types.has(type)) {
    // A Layer 2 component on a painted screen lays its texts out as its parts (`<id>#p<n>`), which only the screen's
    // own build names and draws; built by the scene below a composite (a card), it drew as an empty box (row 138).
    return false;
  }
  return bridged.has(type) || (deep && (type === "Text" || supportedTypes().has(type)) && !hostOnly.has(type));
}

const bridged: ReadonlySet<string> = new Set([...boxTypes, ...scrollTypes, ...sliverTypes, ...compositeTypes]);
/** Types the screen builds itself even below a composite: the scene would build them at golden metrics. */
const hostOnly: ReadonlySet<string> = new Set(["Row", "Column", "Scaffold", "ListView"]);

/** A scene node for a widget the screen builds itself: its box is built now and the scene takes it by id. */
function host(node: WidgetNode, bridge: Bridge): SceneNode {
  bridge.hosts.set(node.id, bridge.ctx.build(node));
  return { id: node.id, type: hostType, props: {} };
}

/** The destinations a `NavigationBar` or `NavigationRail` holds, as the scene's destination nodes. */
function destinations(node: WidgetNode): SceneNode[] {
  const list = (node.props as Record<string, unknown> | undefined)?.["destinations"];
  const type = node.type === "NavigationRail" ? "NavigationRailDestination" : "NavigationDestination";
  if (!Array.isArray(list)) {
    return [];
  }
  return list.map((entry, index): SceneNode => {
    const destination = isRecord(entry) ? entry : {};
    const icon = (name: string): SceneNode | null =>
      destination[name] === undefined
        ? null
        : { id: `${node.id}.${index}.${name}`, type: "Icon", slot: name, props: {} };
    return {
      id: `${node.id}.${index}`,
      type,
      props: { label: destination["label"] ?? "" },
      children: [
        icon("icon") ?? { id: `${node.id}.${index}.icon`, type: "Icon", slot: "icon", props: {} },
        icon("selectedIcon"),
      ].filter((child): child is SceneNode => child !== null),
    };
  });
}

/** A slot's widgets as scene children: the part it fills is the node's `slot`. */
function slotChildren(node: WidgetNode, bridge: Bridge, deep: boolean): SceneNode[] {
  const out: SceneNode[] = [];
  for (const [name, child] of Object.entries(node.slots ?? {})) {
    if (unusedSlots.has(name) && node.type !== "NavigationDrawer" && node.type !== "CupertinoListSection") {
      continue;
    }
    // A list slot (an app bar's `actions`) holds its widgets in order, each in the slot.
    for (const one of Array.isArray(child) ? (child as WidgetNode[]) : [child]) {
      const converted = convert(one, bridge, deep);
      const rows = name === "children" && node.type === "CupertinoListSection";
      out.push(name === "child" || rows || templateSlots.has(name) ? converted : { ...converted, slot: name });
    }
  }
  return out;
}

/** The scene children of `node`: its destinations, list-slot children and slots, in the order a scene reads them. */
function sceneChildren(node: WidgetNode, bridge: Bridge, deep: boolean): SceneNode[] {
  const type = node.type ?? "";
  if (type === "NavigationBar" || type === "NavigationRail") {
    return destinations(node);
  }
  const listed = listSlots[type];
  const children = (node.children ?? []).map((child) => {
    const converted = convert(child, bridge, deep);
    return listed === undefined ? converted : { ...converted, slot: listed };
  });
  const slots = slotChildren(node, bridge, deep);
  if (type === "NestedScrollView") {
    // A NestedScrollView's body is its last child; the header slivers come before it. A document gives them as its
    // `headerSlivers` and `body` slots (build log row 295).
    const unslotted = (list: SceneNode[]) => list.map(({ slot: _slot, ...c }) => c as SceneNode);
    const headers = slots.filter((s) => s.slot === "headerSlivers");
    const body = slots.filter((s) => s.slot === "body" || s.slot === undefined);
    return [...children, ...unslotted(headers), ...unslotted(body)];
  }
  return [...children, ...slots];
}

/** Types that need a bounded height, which a screen does not give: they are drawn in a box of the theme's viewport height. */
const boundedHeight: ReadonlySet<string> = new Set(["PageView", "Drawer", "VerticalDivider"]);

/** `scene` in a box of the viewport height; the box takes the node's id and the node an id of its own. */
function inViewportHeight(scene: SceneNode, bridge: Bridge): SceneNode {
  return {
    id: scene.id,
    type: "SizedBox",
    props: { height: bridge.ctx.theme.viewportHeight },
    children: [{ ...scene, id: `${scene.id}.view` }],
  };
}

/** The props of a SliverAppBar that are its toolbar's: they go to the AppBar its header draws. */
const toolbarProps = [
  "backgroundColor",
  "foregroundColor",
  "elevation",
  "centerTitle",
  "titleSpacing",
  "toolbarHeight",
  "automaticallyImplyLeading",
  "titleTextStyle",
  "toolbarTextStyle",
  "leadingWidth",
  "actionsPadding",
  "automaticallyImplyActions",
  "primary",
] as const;

/**
 * A SliverAppBar as the scene draws it: a persistent header whose one child is its toolbar, an AppBar built from the
 * document's `leading`, `title`, `actions` and `bottom`, over its `flexibleSpace` when it has one (the AppBar then
 * transparent, so the space shows through); its header knows the height of the bottom and of the status bar above. Without this a document's SliverAppBar, which has those parts as slots, failed to
 * build and its whole scroll view was drawn as a placeholder (build log #79).
 */
function sliverAppBarScene(node: WidgetNode, bridge: Bridge): SceneNode {
  const raw = (node.props ?? {}) as Record<string, unknown>;
  const slots = (node.slots ?? {}) as Record<string, WidgetNode | WidgetNode[] | undefined>;
  const flexible = slots["flexibleSpace"];
  const barProps: Record<string, unknown> = Object.fromEntries(
    toolbarProps.filter((k) => raw[k] !== undefined).map((k) => [k, raw[k]]),
  );
  const bar: WidgetNode = {
    id: `${node.id}.toolbar`,
    type: "AppBar",
    props: flexible === undefined ? barProps : { ...barProps, backgroundColor: "#00000000", elevation: 0 },
    slots: Object.fromEntries(
      (["leading", "title", "actions", "bottom"] as const).flatMap((k) =>
        slots[k] === undefined ? [] : [[k, slots[k]]],
      ),
    ) as WidgetNode["slots"],
  };
  const content: WidgetNode =
    flexible === undefined || Array.isArray(flexible)
      ? bar
      : {
          id: `${node.id}.space`,
          type: "Stack",
          props: { fit: "expand" },
          children: [
            ...(raw["backgroundColor"] === undefined
              ? []
              : [{ id: `${node.id}.background`, type: "ColoredBox", props: { color: raw["backgroundColor"] } }]),
            flexible,
            { id: `${node.id}.top`, type: "Align", props: { alignment: "topCenter" }, slots: { child: bar } },
          ],
        };
  const header = Object.fromEntries(
    Object.entries(sceneProps("SliverAppBar", literalProps(raw, bridge.ctx.paint) as Record<string, unknown>)).filter(
      // The header's extents start from the toolbar's height, as `SliverAppBar.build`'s do.
      ([k]) => k === "toolbarHeight" || !(toolbarProps as readonly string[]).includes(k),
    ),
  );
  const bottom = Array.isArray(slots["bottom"]) ? slots["bottom"][0] : slots["bottom"];
  const extents = {
    ...(bottom === undefined ? {} : { bottomHeight: preferredHeightOf(bottom) }),
    topPadding: raw["primary"] === false ? 0 : (bridge.ctx.viewPadding?.top ?? 0),
  };
  return {
    id: node.id,
    type: "SliverAppBar",
    props: { ...header, ...extents },
    children: [convert(content, bridge, true)],
  };
}

/** The scene node of `node`, its descendants converted or built by the screen. */
function convert(node: WidgetNode, bridge: Bridge, deep: boolean): SceneNode {
  const type = node.type;
  const paint = bridge.ctx.paint;
  if (type === "SliverAppBar") {
    return sliverAppBarScene(node, bridge);
  }
  if (!converts(type, deep, paint !== undefined) || type === undefined) {
    return host(node, bridge);
  }
  const inner = deep || compositeTypes.includes(type) || (paint !== undefined && componentTypes.includes(type));
  // One size the device computes (`64.0 + 36.0 * device.textScale`) stays an expression until the engine answers it
  // (ADR-0112); the scene refused the whole scroll view for it, and the page was blank meanwhile (build log row 520).
  const raw = pendingColumns(type, node.props ?? {}, literalProps(node.props ?? {}, paint) as Record<string, unknown>);
  if (paint !== undefined && faithfulTypes.has(type)) {
    const literal = withScrollPadding(type, raw, bridge.ctx.viewPadding);
    if (type === "SafeArea") {
      return safeAreaScene(node.id, literal, sceneChildren(node, bridge, inner), bridge.ctx.viewPadding);
    }
    return withDeletable(node, faithfulScene(node, literal, sceneChildren(node, bridge, inner), bridge.ctx));
  }
  const source = tokenised(type, raw, paint);
  const props = withScrollPadding(
    type,
    type === "Text" ? textProps(node, sceneProps(type, raw), bridge) : sceneProps(type, source),
    bridge.ctx.viewPadding,
  );
  const children = sceneChildren(node, bridge, inner);
  const scene = withDeletable(node, { id: node.id, type, props, ...(children.length === 0 ? {} : { children }) });
  return boundedHeight.has(type) ? inViewportHeight(scene, bridge) : scene;
}

/**
 * A grid takes a column count or a column width and cannot be laid out with neither. While the one it states is still
 * an expression, it is drawn in two columns, as the palette's new grid is; a grid that states neither is still refused.
 */
function pendingColumns(type: string, stated: Record<string, unknown>, literal: Record<string, unknown>) {
  const columns = ["crossAxisCount", "maxCrossAxisExtent"];
  const grid = type === "GridView" || type === "SliverGrid";
  const pending = grid && columns.every((k) => literal[k] == null) && columns.some((k) => isRecord(stated[k]));
  return pending ? { ...literal, crossAxisCount: 2 } : literal;
}

/** A list tile's and a chip's insets and sizes may be dimension tokens: on a painted screen, their literals. */
function tokenised(type: string, raw: Record<string, unknown>, paint: PaintTheme | undefined) {
  const resolved = TILE_TYPES.has(type) || CHIP_TYPES.has(type) || type === "Badge";
  return paint !== undefined && resolved ? (literalProps(raw, paint) as typeof raw) : raw;
}

/** A chip that handles `onDeleted` shows its delete icon (`RawChip`). */
function withDeletable(node: WidgetNode, scene: SceneNode): SceneNode {
  const events = (node.events ?? {}) as Record<string, unknown>;
  const deletes = CHIP_TYPES.has(node.type ?? "") && events["onDeleted"] !== undefined;
  return deletes ? { ...scene, props: { ...scene.props, deletable: true } } : scene;
}

/** A text's scene props, marking it as a text; on a painted screen, in the style it is drawn in (STU-006). */
function textProps(node: WidgetNode, props: Record<string, unknown>, bridge: Bridge): Record<string, unknown> {
  const data = typeof props["data"] === "string" ? props["data"] : "";
  const paint = bridge.ctx.paint;
  if (paint === undefined) {
    bridge.ctx.mark(node.id, "text", data);
    return { ...props, data };
  }
  // The scene merges the text's own fields over its component's style (a button's `labelLarge`) and reports the
  // result, which the text is then drawn in (`measured`).
  const { placed } = paintedTextOf(node, paint, bridge.ctx.theme);
  bridge.ctx.mark(node.id, "text", data, placed);
  bridge.texts.set(node.id, { data, placed });
  const own = ownTextStyle((node.props as Record<string, unknown> | undefined)?.["style"], paint);
  return {
    ...props,
    // An unanswered expression has no words yet: none are drawn, so none are measured.
    data,
    style: {
      ...(own.size === undefined ? {} : { fontSize: own.size }),
      ...(own.weight === undefined ? {} : { fontWeight: own.weight }),
      ...(own.height === undefined ? {} : { height: own.height }),
      ...(own.letterSpacing === undefined ? {} : { letterSpacing: own.letterSpacing }),
      ...(own.family === undefined ? {} : { fontFamily: own.family }),
      ...(own.italic === true ? { fontStyle: "italic" } : {}),
    },
  };
}

/** A text's placed style with the metrics the scene laid it out in; the theme's own family is no family of its own. */
function measured(placed: PlacedText, style: TextStyle, families: readonly string[]): PlacedText {
  const family =
    style.fontFamily === materialFontFamily || style.fontFamily === families[0] ? undefined : style.fontFamily;
  const { family: _, ...rest } = placed;
  return {
    ...rest,
    size: style.fontSize ?? placed.size,
    weight: style.fontWeight ?? placed.weight,
    height: style.height ?? placed.height,
    letterSpacing: style.letterSpacing ?? 0,
    italic: style.fontStyle === FontStyle.italic,
    ...(family === undefined ? {} : { family }),
  };
}

/**
 * A prop value as a painted screen lays it out: a dimension token as its pixels, a colour token as its colour, and a
 * value only the device knows (an expression, a binding, an unknown token) left out, so the widget's default applies.
 * An unpainted screen has no theme to read tokens from and keeps them.
 */
function literalProps(value: unknown, paint: PaintTheme | undefined): unknown {
  if (Array.isArray(value)) {
    return value.map((v) => literalProps(v, paint));
  }
  if (!isRecord(value)) {
    return value;
  }
  if (typeof value["$token"] === "string") {
    if (paint === undefined) {
      return value;
    }
    // A typography token stays as it is: the composite that takes the style reads it.
    const typography = typeRoleOf(value["$token"]) !== undefined || paint.textTokens?.[value["$token"]] !== undefined;
    return paint.dimensions?.[value["$token"]] ?? resolveColor(value, paint) ?? (typography ? value : undefined);
  }
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(value)) {
    if (k.startsWith("$")) {
      return undefined;
    }
    const literal = literalProps(v, paint);
    if (literal !== undefined) {
      out[k] = literal;
    }
  }
  return out;
}

const ZERO = { all: 0 };

/** `BoxScrollView`s: without a padding of their own they pad by the view padding along their axis. */
const BOX_SCROLL_VIEWS: ReadonlySet<string> = new Set(["ListView", "GridView", "ReorderableListView"]);

/**
 * `BoxScrollView.build`: a list or grid without `padding` takes the view padding along its scroll axis (the status
 * bar and the home indicator of a vertical one), so a drawer's list starts below the status bar (PC-12).
 */
function withScrollPadding(
  type: string,
  props: Record<string, unknown>,
  padding: ViewPadding | undefined,
): Record<string, unknown> {
  if (padding === undefined || props["padding"] !== undefined || !BOX_SCROLL_VIEWS.has(type)) {
    return props;
  }
  const horizontal = props["scrollDirection"] === "horizontal";
  const sides = horizontal
    ? { left: padding.left, right: padding.right, top: 0, bottom: 0 }
    : { top: padding.top, bottom: padding.bottom, left: 0, right: 0 };
  return sides.top + sides.bottom + sides.left + sides.right === 0 ? props : { ...props, padding: sides };
}

/** A side of an `EdgeInsets` prop (`{all}`, `{horizontal, vertical}` or per side), 0 when absent. */
function insetSide(value: unknown, side: "top" | "right" | "bottom" | "left"): number {
  if (!isRecord(value)) {
    return 0;
  }
  const axis = side === "top" || side === "bottom" ? "vertical" : "horizontal";
  for (const key of [side, axis, "all"]) {
    const v = value[key];
    if (typeof v === "number") {
      return v;
    }
  }
  return 0;
}

/**
 * `SafeArea`: its child padded by the device's view padding on each side it keeps (`top`, `bottom`, `left`, `right`,
 * all on by default), but by at least `minimum`, as Flutter's `SafeArea.build` pads it.
 */
function safeAreaScene(
  id: string,
  props: Record<string, unknown>,
  children: SceneNode[],
  padding: ViewPadding | undefined,
): SceneNode {
  const side = (name: "top" | "right" | "bottom" | "left") =>
    Math.max(props[name] === false ? 0 : (padding?.[name] ?? 0), insetSide(props["minimum"], name));
  return {
    id,
    type: "Padding",
    props: { padding: { top: side("top"), right: side("right"), bottom: side("bottom"), left: side("left") } },
    ...(children.length === 0 ? {} : { children }),
  };
}

/** A part of a widget the scene builds in its place: an id the canvas neither draws nor selects (`#` marks it). */
const part = (id: string, name: string): string => `${id}#${name}`;

/**
 * The content of a scroll view, free along its axis as Flutter's viewport leaves it, and placed where scroll offset 0
 * shows it. One that runs across is laid out as wide as it is, free of the screen's width, at the scroll view's start
 * (its end when reversed) — at the right in a right-to-left screen (build log #92). One that runs down is laid out as
 * high as it is, wherever the scroll view stands: held to a lower height (an `Expanded`, a dialog, a box), it was
 * squeezed into it before, and the device range check reported a cut that scrolls on the device (build log row 488).
 * The scroll view's painter clips the content to its box; a page's own scroll view has no height limit and grows the
 * page (ADR-0111).
 */
function scrolled(
  node: WidgetNode,
  props: Record<string, unknown>,
  own: { readonly children?: SceneNode[] },
): { readonly children?: SceneNode[] } {
  if (own.children === undefined) {
    return own;
  }
  const across = props["scrollDirection"] === "horizontal";
  const reverse = props["reverse"] === true;
  return {
    children: [
      {
        id: `${node.id}.${across ? "across" : "down"}`,
        type: "UnconstrainedBox",
        props: {
          constrainedAxis: across ? "vertical" : "horizontal",
          alignment: across ? (reverse ? "topEnd" : "topStart") : reverse ? "bottomStart" : "topStart",
        },
        children: own.children,
      },
    ],
  };
}

/**
 * A faithful type as scene nodes: most are the scene's own; a `Container` is what Flutter's `build` makes of it
 * (margin, constraints, padding, alignment), and a scroll view, safe area or coloured box lays its child out padded.
 */
function faithfulScene(
  node: WidgetNode,
  props: Record<string, unknown>,
  children: SceneNode[],
  ctx: WidgetContext,
): SceneNode {
  const own = children.length === 0 ? {} : { children };
  switch (node.type) {
    case "Container":
      return containerScene(node.id, props, children);
    case "SingleChildScrollView":
      return {
        id: node.id,
        type: "Padding",
        props: { padding: props["padding"] ?? ZERO },
        ...scrolled(node, props, own),
      };
    case "ColoredBox":
      return { id: node.id, type: "Padding", props: { padding: ZERO }, ...own };
    case "ListView":
      return { id: node.id, type: "ListView", props: { ...props, shrinkWrap: true }, ...own };
    case "IconButton":
    case "FloatingActionButton":
      return { id: node.id, type: node.type, props, ...withChild(children) };
    case "TextField":
    case "TextFormField":
      return fieldScene(node.id, props, ctx);
    case "TabBar":
      return { id: node.id, type: "TabBar", props, ...tabsOf(node.id, props, children) };
    case "CupertinoTabBar":
      return { id: node.id, type: "CupertinoTabBar", props, ...tabItemsOf(node.id, props, children) };
    default:
      return {
        id: node.id,
        type: node.type ?? "",
        props,
        ...(node.type?.startsWith("Cupertino") === true ? cupertinoSlots(node.id, node.type, children) : own),
      };
  }
}

/**
 * A Cupertino widget's slotted children as the scene reads them: each in a slot node naming its slot (a navigation
 * bar's `CupertinoNavSlot`, else a `CupertinoSlot`).
 */
function cupertinoSlots(id: string, type: string, children: SceneNode[]): { children?: SceneNode[] } {
  const wrapper = type === "CupertinoNavigationBar" ? "CupertinoNavSlot" : "CupertinoSlot";
  const out = children.map((c): SceneNode => {
    if (c.slot === undefined) {
      return c;
    }
    const { slot, ...inner } = c;
    return { id: `${id}#${slot}`, type: wrapper, props: { slot }, children: [inner] };
  });
  return out.length === 0 ? {} : { children: out };
}

/** A tab bar's `tabs` as the scene's `Tab` children (a label and an icon each); children it already has are kept. */
function tabsOf(id: string, props: Record<string, unknown>, children: SceneNode[]): { children?: SceneNode[] } {
  const tabs = Array.isArray(props["tabs"]) ? props["tabs"].filter(isRecord) : [];
  const made = tabs.map(
    (t, i): SceneNode => ({
      id: `${id}.${i}`,
      type: "Tab",
      props: typeof t["label"] === "string" ? { text: t["label"] } : {},
      ...(isRecord(t["icon"]) ? { children: [{ id: `${id}.${i}.icon`, type: "Icon", slot: "icon", props: {} }] } : {}),
    }),
  );
  const all = [...children, ...made];
  return all.length === 0 ? {} : { children: all };
}

/**
 * A Cupertino tab bar's `items` as the scene's `CupertinoTabItem` children: each its icon, 30 square as the bar's icon
 * theme sizes it, and its label (build log row 138). Children it already has are kept.
 */
function tabItemsOf(id: string, props: Record<string, unknown>, children: SceneNode[]): { children?: SceneNode[] } {
  const items = Array.isArray(props["items"]) ? props["items"].filter(isRecord) : [];
  const made = items.map(
    (item, i): SceneNode => ({
      id: `${id}.${i}`,
      type: "CupertinoTabItem",
      props: typeof item["label"] === "string" ? { label: item["label"] } : {},
      children: [{ id: `${id}.${i}.icon`, type: "Icon", props: { size: 30 } }],
    }),
  );
  const all = [...children, ...made];
  return all.length === 0 ? {} : { children: all };
}

/** A text field as the scene's reads it: its decoration flattened, its own style, its decoration's icons as icon parts. */
function fieldScene(id: string, props: Record<string, unknown>, ctx: WidgetContext): SceneNode {
  const model = fieldModel(props);
  const icons = (["prefixIcon", "suffixIcon", "icon"] as const).flatMap((slot): SceneNode[] =>
    isRecord(model.icons[slot])
      ? [{ id: `${id}#${slot}`, type: "Icon", slot, props: { icon: model.icons[slot] } }]
      : [],
  );
  const inputStyle =
    model.style === undefined ? {} : { inputStyle: layoutTextStyle(inputStyleOf(model, ctx.paint), ctx.theme) };
  const scene = { ...fieldSceneProps(model), ...inputStyle };
  return { id, type: "TextField", props: scene, ...(icons.length === 0 ? {} : { children: icons }) };
}

/**
 * An icon button's or a floating action button's children as the scene reads them: the `icon` slot is the child.
 */
function withChild(children: SceneNode[]): { children?: SceneNode[] } {
  const hasChild = children.some((c) => c.slot === undefined);
  const out = children.map((c) =>
    c.slot === "icon" && !hasChild
      ? { id: c.id, type: c.type, props: c.props, ...(c.children === undefined ? {} : { children: c.children }) }
      : c,
  );
  return out.length === 0 ? {} : { children: out };
}

/** Flutter's `Container.build`: margin, then the size and constraints, then padding, then alignment, then the child. */
function containerScene(id: string, props: Record<string, unknown>, children: SceneNode[]): SceneNode {
  let inner = children;
  if (props["alignment"] !== undefined) {
    inner = [{ id: part(id, "align"), type: "Align", props: { alignment: props["alignment"] }, children: inner }];
  }
  if (props["padding"] !== undefined) {
    inner = [{ id: part(id, "pad"), type: "Padding", props: { padding: props["padding"] }, children: inner }];
  }
  // A decoration's border insets what the container holds, as Flutter adds `BoxDecoration.padding` to the padding.
  const border = decorationInsets(props["decoration"]);
  if (border !== undefined && inner.length > 0) {
    inner = [{ id: part(id, "border"), type: "Padding", props: { padding: border }, children: inner }];
  }
  const size = containerConstraints(props);
  if (size !== undefined) {
    inner = [{ id: part(id, "size"), type: "ConstrainedBox", props: size, children: inner }];
  } else if (children.length === 0) {
    // A container with no child and no size fills its parent where it is bounded and is empty where it is not.
    const expand = { minWidth: Number.POSITIVE_INFINITY, minHeight: Number.POSITIVE_INFINITY };
    inner = [
      {
        id: part(id, "limit"),
        type: "LimitedBox",
        props: { maxWidth: 0, maxHeight: 0 },
        children: [{ id: part(id, "size"), type: "ConstrainedBox", props: expand }],
      },
    ];
  }
  return {
    id,
    type: "Padding",
    props: { padding: props["margin"] ?? ZERO },
    ...(inner.length === 0 ? {} : { children: inner }),
  };
}

/** A container's `constraints`, tightened to its `width` and `height`; undefined when it sets neither. */
function containerConstraints(props: Record<string, unknown>): Record<string, number> | undefined {
  const base = isRecord(props["constraints"]) ? (props["constraints"] as Record<string, number>) : undefined;
  const width = typeof props["width"] === "number" ? props["width"] : undefined;
  const height = typeof props["height"] === "number" ? props["height"] : undefined;
  if (base === undefined && width === undefined && height === undefined) {
    return undefined;
  }
  return {
    ...(base ?? {}),
    ...(width === undefined ? {} : { minWidth: width, maxWidth: width }),
    ...(height === undefined ? {} : { minHeight: height, maxHeight: height }),
  };
}

/** The family the scene's Material styles name, mapped to the first family of the screen theme (the canvas has no "NotoSans"). */
function themedEngine(
  engine: ParagraphEngine,
  family: string | undefined,
  fallback: readonly string[],
): ParagraphEngine {
  const map = (name: string | undefined): string | undefined => (name === "NotoSans" ? family : name);
  // A scene text names one family; it falls back to the theme's others, as the drawn text does (Arabic: PC-32).
  const withFallback = <
    T extends { fontFamily?: string | undefined; fontFamilyFallback?: readonly string[] | undefined },
  >(
    style: T,
  ): T => ({ ...style, fontFamily: map(style.fontFamily), fontFamilyFallback: style.fontFamilyFallback ?? fallback });
  return {
    buildParagraph: (style, runs) =>
      engine.buildParagraph(
        withFallback(style),
        runs.map((run) => (run.style === null ? run : { ...run, style: withFallback(run.style) })),
      ),
  };
}

/** Why the scene could not build a node: the error's message, or what was thrown. */
function reasonOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/**
 * Builds `node` from its scene node; a node the scene cannot build is drawn as its labelled placeholder, and the
 * layout is told why (#80).
 */
function sceneBuilder(root: (node: WidgetNode) => WidgetNode): WidgetBuilder {
  return (node, ctx) => {
    try {
      return sceneBuild(root(node), ctx);
    } catch (error) {
      ctx.failed?.(node.id, node.type ?? "", reasonOf(error));
      return placeholder(node, ctx, node.type ?? "");
    }
  };
}

/**
 * The builder of a faithful type: on a painted screen, the scene's (as Flutter lays it out), else `legacy`, the
 * screen's own approximation; `legacy` too when the scene cannot build the node, so a screen never collapses — and the
 * layout is told why (#80).
 */
export function faithful(legacy: WidgetBuilder): WidgetBuilder {
  return (node, ctx) => {
    if (ctx.paint === undefined) {
      return legacy(node, ctx);
    }
    try {
      return sceneBuild(node, ctx);
    } catch (error) {
      // The scene builds the node with everything below it: when a descendant is what failed, the approximation builds
      // that descendant on its own, which names itself; the node is named only when nothing below it was.
      const before = ctx.failures?.() ?? 0;
      const box = legacy(node, ctx);
      if ((ctx.failures?.() ?? 0) === before) {
        ctx.failed?.(node.id, node.type ?? "", reasonOf(error));
      }
      return box;
    }
  };
}

/** Builds `node` from its scene node; throws when the scene cannot build it. */
function sceneBuild(node: WidgetNode, ctx: WidgetContext): RenderBox {
  const bridge: Bridge = { ctx, hosts: new Map(), texts: new Map() };
  const [family, ...fallback] = ctx.theme.fontFamilies;
  const base: TextStyle =
    ctx.paint === undefined
      ? { fontSize: ctx.theme.fontSize, fontFamily: family, fontFamilyFallback: fallback }
      : layoutTextStyle(resolveTextStyle(undefined, ctx.paint), ctx.theme);
  const text: SceneText = {
    engine: themedEngine(ctx.engine, family, fallback),
    textScaler: TextScaler.linear(ctx.textScale ?? 1),
    base,
    hosts: bridge.hosts,
    screen: { width: ctx.available(), height: 0 },
    ...(ctx.viewPadding === undefined ? {} : { viewPadding: ctx.viewPadding }),
    // A painted screen draws the texts a composite makes up itself (a field's hint, a segment's label).
    parts: ctx.paint !== undefined,
    ...(ctx.paint === undefined ? {} : { paint: ctx.paint }),
    onText: (id, style) => {
      const text = bridge.texts.get(id);
      if (text !== undefined) {
        ctx.mark(id, "text", text.data, measured(text.placed, style, ctx.theme.fontFamilies));
      }
    },
  };
  const box = buildNode(convert(node, bridge, false), ctx.textDirection ?? TextDirection.ltr, text);
  ctx.mark(node.id, "box");
  return box;
}

/**
 * `NavigationRail`: a rail is as high as its parent, which a screen does not give, and as wide as its destinations
 * wherever its parent is bounded; it is drawn at the theme's viewport height (as a `Drawer` is) and at its intrinsic
 * width. The rail itself is built by the scene, so its destinations are the ones the conformance goldens verify.
 */
const navigationRail: WidgetBuilder = (node, ctx) => {
  const rail = sceneBuilder((n) => n)(node, ctx);
  rail.debugId = `${node.id}.rail`;
  const box = new RenderConstrainedBox({
    additionalConstraints: BoxConstraints.tightFor({ height: ctx.theme.viewportHeight }),
    child: new RenderIntrinsicWidth({ child: rail }),
  });
  box.debugId = node.id;
  return box;
};

/** A sliver on its own lies in a viewport that shrinks to it. */
function inViewport(node: WidgetNode): WidgetNode {
  return { id: node.id, type: "CustomScrollView", children: [{ ...node, id: `${node.id}.sliver` }] };
}

/** `AnimatedSlide`: its `child` where it ends, moved by a share (`offset`) of its own size. */
const animatedSlide: WidgetBuilder = (node, ctx) => {
  const offset = isRecord(node.props?.["offset"]) ? node.props["offset"] : {};
  const { dx, dy } = offset as { dx?: unknown; dy?: unknown };
  const child = node.slots?.["child"] ?? node.children?.[0];
  return new RenderFractionalTranslation({
    translation: new Offset(typeof dx === "number" ? dx : 0, typeof dy === "number" ? dy : 0),
    child: child === undefined ? null : ctx.build(child),
  });
};

/** `AnimatedRotation`: its `child` where it ends, turned by `turns` whole turns about its alignment. */
const animatedRotation = sceneBuilder((node) => {
  const { turns, alignment } = node.props ?? {};
  const angle = typeof turns === "number" ? turns * 2 * Math.PI : 0;
  return { ...node, type: "Transform", props: { angle, ...(alignment === undefined ? {} : { alignment }) } };
});

/** The builders of the types the scene builder builds; merged into the default registry. */
export const sceneWidgetBuilders: ReadonlyArray<readonly [string, WidgetBuilder]> = [
  ...[...boxTypes, ...scrollTypes, ...compositeTypes].map((type): readonly [string, WidgetBuilder] => [
    type,
    sceneBuilder((node) => node),
  ]),
  ...sliverTypes.map((type): readonly [string, WidgetBuilder] => [type, sceneBuilder(inViewport)]),
  ["AnimatedScale", sceneBuilder((node) => ({ ...node, type: "Transform" }))],
  ["AnimatedRotation", animatedRotation],
  ["AnimatedSlide", animatedSlide],
  ["NavigationRail", navigationRail],
];
