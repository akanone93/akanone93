// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The Cupertino composites of the layout conformance scenes (STU-005, S4.4).
 * Each type maps to the render tree its Flutter widget builds
 * (`../src/flutter/cupertino.ts`); the Flutter side builds the real widget
 * under a `CupertinoTheme` whose text styles use the harness fonts (SF Pro is
 * not available), so the text styles below are the ones that theme defines.
 */

import {
  type CupertinoButtonSize,
  type CupertinoListType,
  cupertinoActivityIndicator,
  cupertinoButton,
  cupertinoListSection,
  cupertinoListTile,
  cupertinoNavigationBar,
  cupertinoPageScaffold,
  cupertinoPicker,
  cupertinoSegmentedControl,
  cupertinoSlider,
  cupertinoSlidingSegment,
  cupertinoSlidingSegmentedControl,
  cupertinoSliverNavigationBar,
  cupertinoSwitch,
  cupertinoTabBar,
  cupertinoTabScaffold,
  cupertinoTextField,
  kNavBarLargeTitleHeightExtension,
  kSlidingSegmentFontSize,
  kSlidingSegmentFontWeight,
  kSlidingSegmentHighlightedFontWeight,
  listRows,
  navBarClampedScale,
  navBarEdge,
  navBarLargeTitleScale,
  navBarPreferredHeight,
  type RenderBox,
  type RenderObject,
  type RenderSliver,
  TextScaler,
} from "../index.ts";
import {
  type CupertinoContext,
  type Defaults,
  numberProp,
  only,
  scaled,
  slotOf,
  str,
  withDefaultText,
  withIconSize,
} from "./cupertino-common.ts";
import { buildCupertinoDatePicker, cupertinoDatePickerTypes } from "./cupertino-date-picker.ts";
import { buildCupertinoDialog, cupertinoDialogMultiChildTypes, cupertinoDialogTypes } from "./cupertino-dialog.ts";
import { buildStyled, cupertinoStyles, label } from "./cupertino-text.ts";
import { alignment, type SceneNode } from "./scene.ts";

export type { CupertinoContext } from "./cupertino-common.ts";

/** The node types of this file; `CupertinoTabItem` and `CupertinoNavSlot` are wrappers without a render object. */
export const cupertinoTypes: ReadonlySet<string> = new Set([
  ...cupertinoDatePickerTypes,
  ...cupertinoDialogTypes,
  "CupertinoButton",
  "CupertinoSwitch",
  "CupertinoSlider",
  "CupertinoActivityIndicator",
  "CupertinoTabBar",
  "CupertinoTabItem",
  "CupertinoNavigationBar",
  "CupertinoNavSlot",
  "CupertinoPageScaffold",
  "CupertinoSlot",
  "CupertinoTabScaffold",
  "CupertinoPicker",
  "CupertinoListTile",
  "CupertinoListSection",
  "CupertinoTextField",
  "CupertinoSegmentedControl",
  "CupertinoSlidingSegmentedControl",
]);

/** Types that take several children. */
export const cupertinoMultiChildTypes: ReadonlySet<string> = new Set([
  ...cupertinoDialogMultiChildTypes,
  "CupertinoTabBar",
  "CupertinoNavigationBar",
  "CupertinoPageScaffold",
  "CupertinoTabScaffold",
  "CupertinoListTile",
  "CupertinoListSection",
  "CupertinoSegmentedControl",
  "CupertinoPicker",
  "CupertinoSlidingSegmentedControl",
  "CupertinoSliverNavigationBar",
]);

/** Cupertino widgets that are slivers, built by [buildCupertinoSliver]. */
export const cupertinoSliverTypes: ReadonlySet<string> = new Set(["CupertinoSliverNavigationBar"]);

/** Types that wrap their child without a render object: their id is their child's rect. */
export const cupertinoAliasTypes: ReadonlySet<string> = new Set([
  "CupertinoTabItem",
  "CupertinoNavSlot",
  "CupertinoSlot",
]);

function navSlots(node: SceneNode): Map<string, SceneNode> {
  const slots = new Map<string, SceneNode>();
  for (const child of node.children ?? []) {
    if (child.type === "CupertinoNavSlot") {
      slots.set(str(child, "slot", "middle"), child);
    }
  }
  return slots;
}

function buildNavigationBar(node: SceneNode, ctx: CupertinoContext): RenderBox {
  const slots = navSlots(node);
  const styles = cupertinoStyles(ctx);
  const side = (name: string, edge: "start" | "end"): RenderBox | null => {
    const slot = slots.get(name);
    if (slot === undefined) {
      return null;
    }
    const text = scaled(ctx.text, navBarClampedScale);
    const child = buildStyled(ctx, slot, styles.textStyle, text);
    return navBarEdge(child, edge, ctx.textDirection);
  };
  const middleSlot = slots.get("middle");
  const largeSlot = slots.get("largeTitle");
  const middle =
    middleSlot === undefined
      ? null
      : buildStyled(ctx, middleSlot, styles.navTitleTextStyle, scaled(ctx.text, navBarClampedScale));
  const largeTitle =
    largeSlot === undefined
      ? null
      : buildStyled(
          ctx,
          largeSlot,
          { ...styles.navLargeTitleTextStyle, maxLines: 1, ellipsis: true },
          scaled(ctx.text, (factor) => navBarLargeTitleScale(factor)),
        );
  const box = cupertinoNavigationBar({
    leading: side("leading", "start"),
    middle,
    trailing: side("trailing", "end"),
    largeTitle,
    // The bar pads itself by the status bar (`MediaQuery.padding.top`), as an `AppBar` does.
    safeTop: numberProp(node, "safeTop", ctx.text?.viewPadding?.top ?? 0),
    textDirection: ctx.textDirection,
  });
  return box;
}

function buildListTile(node: SceneNode, ctx: CupertinoContext): RenderBox {
  const type = str(node, "type", "base") as CupertinoListType;
  const base = type === "base";
  const leading = slotOf(node, "leading");
  const subtitle = slotOf(node, "subtitle");
  const title = slotOf(node, "title");
  if (title === undefined) {
    throw new Error(`node "${node.id}" of type CupertinoListTile needs a title slot`);
  }
  const { textStyle } = cupertinoStyles(ctx);
  const titleDefaults: Defaults = {
    ...textStyle,
    fontSize: !base && subtitle !== undefined && leading === undefined ? 16 : 17,
    ...(!base && subtitle !== undefined ? { fontWeight: 600 } : {}),
    maxLines: 1,
    ellipsis: true,
  };
  const build = (slot: SceneNode | undefined, defaults: Defaults | null): RenderBox | null =>
    slot === undefined ? null : defaults === null ? ctx.build(slot, ctx.text) : buildStyled(ctx, slot, defaults);
  return cupertinoListTile({
    type,
    title: build(title, titleDefaults) as RenderBox,
    subtitle: build(subtitle, { ...textStyle, fontSize: base ? 12 : 14, maxLines: 1, ellipsis: true }),
    additionalInfo: build(slotOf(node, "additionalInfo"), { ...textStyle, maxLines: 1 }),
    leading: build(leading, null),
    trailing: build(slotOf(node, "trailing"), null),
    padding: node.props["padding"] === undefined ? null : ctx.padding(node.props["padding"]),
    leadingSize: optional(node.props["leadingSize"]),
    leadingToTitle: optional(node.props["leadingToTitle"]),
    textDirection: ctx.textDirection,
  });
}

const optional = (value: unknown): number | null => (typeof value === "number" ? value : null);

function buildListSection(node: SceneNode, ctx: CupertinoContext): RenderBox {
  const type = str(node, "type", "base") as CupertinoListType;
  const base = type === "base";
  const header = slotOf(node, "header");
  const footer = slotOf(node, "footer");
  // Every child but the header and footer slots is a row.
  const rows = (node.children ?? []).filter((child) => child.type !== "CupertinoSlot");
  const build = (slot: SceneNode | undefined, defaults: Defaults | null): RenderBox | null =>
    slot === undefined ? null : defaults === null ? ctx.build(slot, ctx.text) : buildStyled(ctx, slot, defaults);
  const { textStyle } = cupertinoStyles(ctx);
  return cupertinoListSection({
    type,
    header: build(header, { ...textStyle, ...(base ? { fontSize: 13 } : { fontSize: 20, fontWeight: 700 }) }),
    footer: build(footer, { ...textStyle, ...(base ? { fontSize: 13 } : {}) }),
    rows: rows.map((row) => ctx.build(row, ctx.text)),
    hasLeading: node.props["hasLeading"] !== false,
    topMargin: optional(node.props["topMargin"]),
    margin: node.props["margin"] === undefined ? null : ctx.padding(node.props["margin"]),
    dividerMargin: optional(node.props["dividerMargin"]),
    additionalDividerMargin: optional(node.props["additionalDividerMargin"]),
    parts: ctx.text?.parts === true ? node.id : null,
    devicePixelRatio: ctx.text?.devicePixelRatio ?? 1,
    textDirection: ctx.textDirection,
  });
}

function buildGroup1(node: SceneNode, ctx: CupertinoContext): RenderBox | null {
  let box: RenderBox;
  switch (node.type) {
    case "CupertinoButton": {
      const size = str(node, "sizeStyle", str(node, "size", "large")) as CupertinoButtonSize;
      const least = node.props["minimumSize"] as { width?: unknown; height?: unknown } | undefined;
      const side = (own: unknown, plain: unknown) =>
        typeof own === "number" ? own : typeof plain === "number" ? plain : null;
      const { actionSmallTextStyle, actionTextStyle } = cupertinoStyles(ctx);
      const style = size === "small" ? actionSmallTextStyle : actionTextStyle;
      const child = buildStyled(ctx, withIconSize(only(node), style.fontSize * 1.2), style);
      box = cupertinoButton({
        size,
        padding: node.props["padding"] === undefined ? null : ctx.padding(node.props["padding"]),
        minWidth: side(least?.width, node.props["minWidth"]),
        minHeight: side(least?.height, node.props["minHeight"]),
        ...(node.props["alignment"] === undefined ? {} : { alignment: alignment(node.props["alignment"]) }),
        textDirection: ctx.textDirection,
        child,
      });
      break;
    }
    case "CupertinoListTile":
      box = buildListTile(node, ctx);
      break;
    default:
      return null;
  }
  box.debugId = node.id;
  return box;
}

function buildGroup2(node: SceneNode, ctx: CupertinoContext): RenderBox | null {
  let box: RenderBox;
  switch (node.type) {
    case "CupertinoTabItem":
      return ctx.build(only(node), ctx.text);
    case "CupertinoSegmentedControl":
      box = cupertinoSegmentedControl({
        segments: (node.children ?? []).map((child) => ctx.build(child, ctx.text)),
        padding: node.props["padding"] === undefined ? null : ctx.padding(node.props["padding"]),
        textDirection: ctx.textDirection,
      });
      break;
    default:
      return null;
  }
  box.debugId = node.id;
  return box;
}

function buildTabScaffold(node: SceneNode, ctx: CupertinoContext): RenderBox {
  const bar = (node.children ?? []).find((child) => child.type === "CupertinoTabBar");
  const tab = (node.children ?? []).find((child) => child.type !== "CupertinoTabBar");
  if (bar === undefined || tab === undefined) {
    throw new Error(`node "${node.id}" of type CupertinoTabScaffold needs a tab bar and a tab`);
  }
  const safeBottom = numberProp(node, "safeBottom", 0);
  const noScaling = ctx.text === null ? null : { ...ctx.text, textScaler: TextScaler.noScaling };
  return cupertinoTabScaffold({
    tab: ctx.build(tab, ctx.text),
    tabBar: ctx.build({ ...bar, props: { safeBottom, ...bar.props } }, noScaling),
    tabBarHeight: numberProp(bar, "height", 50),
    safeBottom,
    opaque: bar.props["opaque"] === true,
    textDirection: ctx.textDirection,
  });
}

function buildPageScaffold(node: SceneNode, ctx: CupertinoContext): RenderBox {
  const bar = (node.children ?? []).find((child) => child.type === "CupertinoNavigationBar");
  const content = (node.children ?? []).find((child) => child.type !== "CupertinoNavigationBar");
  if (content === undefined) {
    throw new Error(`node "${node.id}" of type CupertinoPageScaffold needs a content child`);
  }
  const noScaling = ctx.text === null ? null : { ...ctx.text, textScaler: TextScaler.noScaling };
  // The scaffold's insets reach the bar through MediaQuery.
  const inset = numberProp(node, "safeTop", 0);
  const barWithInset = bar === undefined ? undefined : { ...bar, props: { safeTop: inset, ...bar.props } };
  const navigationBar = barWithInset === undefined ? null : ctx.build(barWithInset, noScaling);
  return cupertinoPageScaffold({
    content: ctx.build(content, ctx.text),
    navigationBar,
    navigationBarHeight: bar === undefined ? 0 : navBarPreferredHeight(navSlots(bar).has("largeTitle")),
    obstructing: bar?.props["opaque"] === true,
    safeTop: numberProp(node, "safeTop", 0),
    textDirection: ctx.textDirection,
  });
}

function buildGroup3(node: SceneNode, ctx: CupertinoContext): RenderBox | null {
  let box: RenderBox;
  switch (node.type) {
    case "CupertinoTabScaffold":
      box = buildTabScaffold(node, ctx);
      break;
    case "CupertinoPageScaffold":
      box = buildPageScaffold(node, ctx);
      break;
    default:
      return null;
  }
  box.debugId = node.id;
  return box;
}

function buildGroup4(node: SceneNode, ctx: CupertinoContext): RenderBox | null {
  let box: RenderBox;
  switch (node.type) {
    case "CupertinoTextField": {
      const text = str(node, "text", "");
      const shown = text !== "" ? text : str(node, "placeholder", "");
      const line = label(ctx, shown === "" ? "A" : shown, { ...cupertinoStyles(ctx).textStyle, maxLines: 1 });
      box = cupertinoTextField({
        line,
        padding: node.props["padding"] === undefined ? null : ctx.padding(node.props["padding"]),
        textDirection: ctx.textDirection,
      });
      break;
    }
    case "CupertinoSlider":
      box = cupertinoSlider();
      break;
    case "CupertinoActivityIndicator":
      box = cupertinoActivityIndicator();
      break;
    default:
      return null;
  }
  box.debugId = node.id;
  return box;
}

/** Picker rows: the node's children, or `Item i` labels (id `<picker>.item<i>`) in the picker text style (21 pt). */
function buildPicker(node: SceneNode, ctx: CupertinoContext): RenderBox {
  const defaults = cupertinoStyles(ctx).pickerTextStyle;
  const rows =
    node.children === undefined || node.children.length === 0
      ? Array.from({ length: numberProp(node, "itemCount", 3) }, (_, i) => {
          const item = label(ctx, `Item ${i}`, defaults);
          item.debugId = `${node.id}.item${i}`;
          return item;
        })
      : node.children.map((child) => buildStyled(ctx, child, defaults));
  return cupertinoPicker({
    rows: listRows(rows),
    selectedItem: numberProp(node, "selectedItem", 0),
    itemExtent: numberProp(node, "itemExtent", 32),
    textDirection: ctx.textDirection,
  });
}

/** The ids of a copy of a node's render tree: the second copy of a sliding segment's content is not addressable. */
function clearIds(box: RenderObject): void {
  box.debugId = null;
  box.visitChildren(clearIds);
}

/**
 * The index of the segment a sliding control highlights, -1 for none: a document names it by its value among `values`,
 * a scene by its index. A momentary control highlights none (`_Segment.shouldHighlightContent`).
 */
function highlightedSegment(props: SceneNode["props"]): number {
  const grouped = props["groupValue"];
  if (props["isMomentary"] === true) {
    return -1;
  }
  if (Array.isArray(props["values"])) {
    return grouped === undefined ? -1 : props["values"].indexOf(grouped);
  }
  return grouped === undefined ? 0 : typeof grouped === "number" ? grouped : -1;
}

function buildSlidingSegmentedControl(node: SceneNode, ctx: CupertinoContext): RenderBox {
  const highlighted = highlightedSegment(node.props);
  const segments = (node.children ?? []).map((child, index) => {
    const style = { fontSize: kSlidingSegmentFontSize };
    // The copy that only holds the highlighted width is built first: a text is drawn in the style it was built in last.
    const highlightedContent = ctx.build(
      withDefaultText(child, { ...style, fontWeight: kSlidingSegmentHighlightedFontWeight }),
      ctx.text,
    );
    clearIds(highlightedContent);
    const content = ctx.build(
      withDefaultText(child, {
        ...style,
        fontWeight: index === highlighted ? kSlidingSegmentHighlightedFontWeight : kSlidingSegmentFontWeight,
      }),
      ctx.text,
    );
    const segment = cupertinoSlidingSegment({ content, highlightedContent, textDirection: ctx.textDirection });
    // The thumb covers the selected segment, not its label alone.
    segment.debugId = ctx.text?.parts === true ? `${node.id}#segment${index}` : null;
    return segment;
  });
  const padding = node.props["padding"];
  return cupertinoSlidingSegmentedControl({
    segments,
    proportionalWidth: node.props["proportionalWidth"] === true,
    padding: padding === undefined ? null : ctx.padding(padding),
    textDirection: ctx.textDirection,
  });
}

/** `CupertinoSliverNavigationBar`: the bar's slots like `CupertinoNavigationBar`; without a middle the large title is the toolbar's title. */
function buildSliverNavigationBar(node: SceneNode, ctx: CupertinoContext): RenderSliver {
  const slots = navSlots(node);
  const styles = cupertinoStyles(ctx);
  const largeSlot = slots.get("largeTitle");
  if (largeSlot === undefined) {
    throw new Error(`node "${node.id}" of type CupertinoSliverNavigationBar needs a largeTitle slot`);
  }
  const side = (name: string, edge: "start" | "end"): RenderBox | null => {
    const slot = slots.get(name);
    return slot === undefined
      ? null
      : navBarEdge(
          buildStyled(ctx, slot, styles.textStyle, scaled(ctx.text, navBarClampedScale)),
          edge,
          ctx.textDirection,
        );
  };
  const middleSlot = slots.get("middle") ?? largeSlot;
  const middle = buildStyled(ctx, middleSlot, styles.navTitleTextStyle, scaled(ctx.text, navBarClampedScale));
  if (middleSlot === largeSlot) {
    clearIds(middle);
  }
  const largeTitle = buildStyled(
    ctx,
    largeSlot,
    { ...styles.navLargeTitleTextStyle, maxLines: 1, ellipsis: true },
    scaled(ctx.text, navBarLargeTitleScale),
  );
  const factor = ctx.text === null ? 1 : ctx.text.textScaler.textScaleFactor;
  const sliver = cupertinoSliverNavigationBar({
    leading: side("leading", "start"),
    middle,
    trailing: side("trailing", "end"),
    largeTitle,
    largeTitleHeight: kNavBarLargeTitleHeightExtension * navBarLargeTitleScale(factor),
    safeTop: numberProp(node, "safeTop", 0),
    textDirection: ctx.textDirection,
  });
  sliver.debugId = node.id;
  return sliver;
}

/** A Cupertino sliver node: the render object its widget creates. */
export function buildCupertinoSliver(node: SceneNode, ctx: CupertinoContext): RenderSliver {
  if (node.type === "CupertinoSliverNavigationBar") {
    return buildSliverNavigationBar(node, ctx);
  }
  throw new Error(`node "${node.id}": ${node.type} is not a Cupertino sliver`);
}

function buildGroup5(node: SceneNode, ctx: CupertinoContext): RenderBox | null {
  let box: RenderBox;
  switch (node.type) {
    case "CupertinoNavigationBar":
      box = buildNavigationBar(node, ctx);
      break;
    case "CupertinoPicker":
      box = buildPicker(node, ctx);
      break;
    case "CupertinoSlidingSegmentedControl":
      box = buildSlidingSegmentedControl(node, ctx);
      break;
    default:
      return null;
  }
  box.debugId = node.id;
  return box;
}

function buildGroup6(node: SceneNode, ctx: CupertinoContext): RenderBox | null {
  let box: RenderBox;
  switch (node.type) {
    case "CupertinoSwitch":
      box = cupertinoSwitch();
      break;
    case "CupertinoListSection":
      box = buildListSection(node, ctx);
      break;
    default:
      return null;
  }
  box.debugId = node.id;
  return box;
}

function buildGroup7(node: SceneNode, ctx: CupertinoContext): RenderBox | null {
  let box: RenderBox;
  switch (node.type) {
    case "CupertinoNavSlot":
    case "CupertinoSlot":
      return ctx.build(only(node), ctx.text);
    case "CupertinoTabBar": {
      const items = (node.children ?? []).map((item) => {
        const text = item.props["label"];
        const line = typeof text === "string" ? label(ctx, text, cupertinoStyles(ctx).tabLabelTextStyle) : null;
        if (line !== null && ctx.text?.parts === true) {
          // On a painted screen, the label's rect, which the bar's painter writes the label in.
          line.debugId = `${item.id}#label`;
        }
        return { icon: ctx.build(item, ctx.text), label: line };
      });
      box = cupertinoTabBar({
        height: numberProp(node, "height", 50),
        bottomPadding: numberProp(node, "safeBottom", 0),
        items,
        textDirection: ctx.textDirection,
      });
      break;
    }
    default:
      return null;
  }
  box.debugId = node.id;
  return box;
}

const builders = [
  buildCupertinoDialog,
  buildCupertinoDatePicker,
  buildGroup1,
  buildGroup2,
  buildGroup3,
  buildGroup4,
  buildGroup5,
  buildGroup6,
  buildGroup7,
] as const;

/** Builds a Cupertino node; wrappers return their child's box, which keeps the child's id. */
export function buildCupertino(node: SceneNode, ctx: CupertinoContext): RenderBox {
  for (const build of builders) {
    const box = build(node, ctx);
    if (box !== null) {
      return box;
    }
  }
  throw new Error(`node "${node.id}": unknown Cupertino type "${node.type}"`);
}
