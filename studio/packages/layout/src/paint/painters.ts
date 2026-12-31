// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The painters of the widgets the canvas paints (STU-005): what each draws, from its props and the theme, as Flutter
 * draws it — `Container` and `AnimatedContainer` (colour or decoration inside the margin, foreground decoration, clip),
 * `DecoratedBox`, `ColoredBox`, `Card` (Material 3: surface container low, 12-pixel corners, elevation 1, 4-pixel margin),
 * `Scaffold` (its background), `Divider` and `VerticalDivider`; and what clips or fades its children (`ClipRRect`,
 * `ClipOval`, `Opacity`, `AnimatedOpacity`, `FadeTransition`). Layout widgets draw nothing.
 */

import type { ColorRole } from "../material-color/scheme.ts";
import { APP_BAR_TYPES, appBarForeground, appBarPaint } from "./app-bar.ts";
import { barPainters, barSurface } from "./bars.ts";
import { CHIP_TYPES, chipBoxes, chipDelete, chipMarks, tinted } from "./chips.ts";
import { COMMERCE_TYPES, commercePaint } from "./commerce.ts";
import { buttonGlyph, controlForeground, controlPainters, disabledControl } from "./controls.ts";
import { cupertinoForeground, cupertinoPainterOf, cupertinoPainters } from "./cupertino.ts";
import {
  dropdownFieldProps,
  fieldModel,
  fieldPaint,
  fieldTypes,
  type PaintText,
  type PlacedGlyph,
  searchBarPaint,
} from "./fields.ts";
import { layer2Paint, layer2Parts } from "./layer2.ts";
import { mediaPaint } from "./media.ts";
import {
  argbToRgba,
  type BoxFitName,
  type BoxPaint,
  borderRadius,
  borderSide,
  decorationPaint,
  deflate,
  edgeInsets,
  elevationShadows,
  type IconPaint,
  type ImagePaint,
  type LinePaint,
  type NodePaint,
  type PaintClip,
  type PaintTheme,
  type Radii,
  type Rect,
  type Rgba,
  resolveColor,
  roleColor,
  shapePaint,
} from "./paint.ts";
import { pickerPaint, secretInputPaint, securePinPadPaint } from "./secure-pickers.ts";
import { segmentedPaint } from "./segmented.ts";
import { checkboxMark } from "./selection.ts";
import { stepperPaint } from "./stepper.ts";
import { bottomAppBarPaint, drawerPaint } from "./surfaces.ts";
import { TILE_TYPES, tileForeground, tilePaint } from "./tiles.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** A widget node as the painters read it. */
export interface PaintNode {
  readonly id: string;
  readonly type?: string;
  readonly props?: Obj;
  readonly children?: readonly PaintNode[];
  readonly slots?: Readonly<Record<string, PaintNode | readonly PaintNode[]>>;
  /** The actions the widget handles; a control with none is disabled. */
  readonly events?: unknown;
}

/** What a painter returns: its boxes, and the clip and opacity it puts on its children. */
interface Painted {
  readonly boxes?: readonly BoxPaint[];
  readonly lines?: readonly LinePaint[];
  readonly parts?: { readonly title: Rgba; readonly body: Rgba };
  readonly texts?: readonly PaintText[];
  readonly glyphs?: readonly PlacedGlyph[];
  readonly clip?: PaintClip;
  /** Whether `clip` cuts the widget's own paint too, not only its children's: a strip that paints its own parts. */
  readonly clipOwn?: boolean;
  readonly opacity?: number;
  /** The opacity of the children in a slot, over `opacity`. */
  readonly slotOpacity?: Readonly<Record<string, number>>;
}

/** A widget's painter: its props, its rect and the theme, and the rects of its named parts (`<id>#<name>`). */
type Painter = (props: Obj, r: Rect, theme: PaintTheme, part: (name: string) => Rect | undefined) => Painted;

const CARD_RADII: Radii = [12, 12, 12, 12];

function container(props: Obj, r: Rect, theme: PaintTheme): Painted {
  const inner = deflate(r, edgeInsets(props["margin"], theme.rtl === true));
  const color = resolveColor(props["color"], theme);
  const background =
    decorationPaint(props["decoration"], inner, theme) ?? (color === undefined ? undefined : { ...inner, fill: color });
  const front = decorationPaint(props["foregroundDecoration"], inner, theme);
  const clips = props["clipBehavior"] !== undefined && props["clipBehavior"] !== "none" && background !== undefined;
  return {
    boxes: [
      ...(background === undefined ? [] : [background]),
      ...(front === undefined ? [] : [{ ...front, foreground: true }]),
    ],
    ...(clips
      ? {
          clip: {
            ...inner,
            ...(background.oval === true
              ? { oval: true }
              : background.radii === undefined
                ? {}
                : { radii: background.radii }),
          },
        }
      : {}),
  };
}

function decoratedBox(props: Obj, r: Rect, theme: PaintTheme): Painted {
  const paint = decorationPaint(props["decoration"], r, theme);
  return {
    boxes:
      paint === undefined ? [] : [{ ...paint, ...(props["position"] === "foreground" ? { foreground: true } : {}) }],
  };
}

function coloredBox(props: Obj, r: Rect, theme: PaintTheme): Painted {
  const fill = resolveColor(props["color"], theme);
  return { boxes: fill === undefined ? [] : [{ ...r, fill }] };
}

/** A card's shape under its child, and the side `borderOnForeground` (true by default) draws over it. */
function cardOutline(props: Obj, r: Rect, shape: ReturnType<typeof shapePaint>) {
  const { border, ...outline } = shape;
  if (border === undefined || props["borderOnForeground"] === false) {
    return { under: shape, over: [] };
  }
  return { under: outline, over: [{ ...r, ...outline, border, foreground: true }] };
}

/** Material 3's card: `surfaceContainerLow`, 12-pixel corners, elevation 1 in the scheme's shadow, a 4-pixel margin. */
function card(props: Obj, r: Rect, theme: PaintTheme): Painted {
  const inner = deflate(
    r,
    props["margin"] === undefined ? [4, 4, 4, 4] : edgeInsets(props["margin"], theme.rtl === true),
  );
  const fill = resolveColor(props["color"], theme) ?? roleColor(theme, "surfaceContainerLow");
  const shadow = resolveColor(props["shadowColor"], theme) ?? roleColor(theme, "shadow");
  const elevation = num(props["elevation"]) ?? 1.0;
  const tint = resolveColor(props["surfaceTintColor"], theme);
  const shape = shapePaint(props["shape"], inner, theme, CARD_RADII);
  const clipped = props["clipBehavior"] !== undefined && props["clipBehavior"] !== "none";
  const { under, over } = cardOutline(props, inner, shape);
  const box: BoxPaint = {
    ...inner,
    fill: tint === undefined || elevation <= 0 ? fill : tinted(fill, tint, elevation),
    ...under,
    ...(elevation > 0 ? { shadows: elevationShadows(elevation, shadow) } : {}),
  };
  return {
    boxes: [box, ...over],
    ...(clipped
      ? {
          clip: {
            ...inner,
            ...(shape.oval === true ? { oval: true } : shape.radii === undefined ? {} : { radii: shape.radii }),
          },
        }
      : {}),
  };
}

/** A scaffold's background, and its persistent footer's decoration: by default a divider at the footer's top. */
function scaffold(props: Obj, r: Rect, theme: PaintTheme, part: (name: string) => Rect | undefined): Painted {
  const at = part("footer");
  const divider = { color: roleColor(theme, "outlineVariant"), width: 1 };
  const footer: BoxPaint | undefined =
    at === undefined
      ? undefined
      : props["persistentFooterDecoration"] === undefined
        ? { ...at, border: { kind: "sides", top: divider } }
        : decorationPaint(props["persistentFooterDecoration"], at, theme);
  return {
    boxes: [
      { ...r, fill: resolveColor(props["backgroundColor"], theme) ?? roleColor(theme, "surface") },
      ...(footer === undefined ? [] : [footer]),
    ],
  };
}

/** Material 3's divider: a line of `thickness` (1) in `outlineVariant`, centred in its height, with its indents. */
function divider(vertical: boolean): Painter {
  return (props, r, theme) => {
    const thickness = num(props["thickness"]) ?? 1.0;
    const color = resolveColor(props["color"], theme) ?? roleColor(theme, "outlineVariant");
    const indent = num(props["indent"]) ?? 0;
    const endIndent = num(props["endIndent"]) ?? 0;
    const radii = borderRadius(props["radius"]);
    const line: Rect = vertical
      ? { x: r.x + (r.w - thickness) / 2, y: r.y + indent, w: thickness, h: Math.max(0, r.h - indent - endIndent) }
      : { x: r.x + indent, y: r.y + (r.h - thickness) / 2, w: Math.max(0, r.w - indent - endIndent), h: thickness };
    return { boxes: [{ ...line, fill: color, ...(radii === undefined ? {} : { radii }) }] };
  };
}

function clipRRect(props: Obj, r: Rect): Painted {
  const radii = borderRadius(props["borderRadius"]);
  return props["clipBehavior"] === "none" ? {} : { clip: { ...r, ...(radii === undefined ? {} : { radii }) } };
}

function opacity(props: Obj): Painted {
  const o = num(props["opacity"]);
  return o === undefined ? {} : { opacity: Math.min(1, Math.max(0, o)) };
}

const FITS: ReadonlySet<string> = new Set(["fill", "contain", "cover", "fitWidth", "fitHeight", "none", "scaleDown"]);
const ALIGNMENTS: Readonly<Record<string, readonly [number, number]>> = {
  topLeft: [-1, -1],
  topStart: [-1, -1],
  topCenter: [0, -1],
  topRight: [1, -1],
  topEnd: [1, -1],
  centerLeft: [-1, 0],
  centerStart: [-1, 0],
  center: [0, 0],
  centerRight: [1, 0],
  centerEnd: [1, 0],
  bottomLeft: [-1, 1],
  bottomStart: [-1, 1],
  bottomCenter: [0, 1],
  bottomRight: [1, 1],
  bottomEnd: [1, 1],
};

/** An `Alignment` by name or as `{x, y}`, centred when it is neither. */
function alignmentOf(v: unknown): readonly [number, number] {
  if (typeof v === "string") {
    return ALIGNMENTS[v] ?? [0, 0];
  }
  return isObj(v) ? [num(v["x"]) ?? 0, num(v["y"]) ?? 0] : [0, 0];
}

/** An `ImageSource` as the canvas paints it: an asset by id, or a network URL; nothing for an unbound source. */
export function imageOf(
  source: unknown,
  fit: unknown,
  alignment: unknown,
  fallback: BoxFitName,
): ImagePaint | undefined {
  if (!isObj(source)) {
    return undefined;
  }
  const asset = isObj(source["asset"]) ? source["asset"]["$asset"] : source["asset"];
  const url = typeof source["url"] === "string" ? source["url"] : undefined;
  if (typeof asset !== "string" && url === undefined) {
    return undefined;
  }
  const [alignX, alignY] = alignmentOf(alignment);
  return {
    ...(typeof asset === "string" ? { asset } : { url: url as string }),
    fit: typeof fit === "string" && FITS.has(fit) ? (fit as BoxFitName) : fallback,
    alignX,
    alignY,
  };
}

/**
 * `Image`: its source fitted to its box; Flutter fits an image with no fit by scaling it down. A `color` tints it,
 * blended as `colorBlendMode` says (`srcIn` by default, as Flutter's `Image`): a one-colour icon takes the colour.
 */
function image(props: Obj, r: Rect, theme: PaintTheme): Painted {
  const paint = imageOf(props["source"], props["fit"], props["alignment"], "scaleDown");
  if (paint === undefined) {
    return {};
  }
  const tint = resolveColor(props["color"], theme);
  const blend = props["colorBlendMode"];
  const tinted = tint === undefined ? paint : { ...paint, tint, ...(typeof blend === "string" ? { blend } : {}) };
  return { boxes: [{ ...r, image: tinted }] };
}

/**
 * `CircleAvatar` in Material 3: a circle in `primaryContainer` (its text in `onPrimaryContainer`), its background
 * image and then its foreground image covering it.
 */
function circleAvatar(props: Obj, r: Rect, theme: PaintTheme): Painted {
  const fill = resolveColor(props["backgroundColor"], theme) ?? roleColor(theme, "primaryContainer");
  const size = Math.min(r.w, r.h);
  const circle = { x: r.x + (r.w - size) / 2, y: r.y + (r.h - size) / 2, w: size, h: size, oval: true };
  const back = imageOf(props["backgroundImage"], "cover", "center", "cover");
  const front = imageOf(props["foregroundImage"], "cover", "center", "cover");
  return {
    boxes: [
      { ...circle, fill, ...(back === undefined ? {} : { image: back }) },
      ...(front === undefined ? [] : [{ ...circle, image: front }]),
    ],
  };
}

/**
 * A `Table`'s border, as `TableBorder.all` from the document's `BorderSide` and Flutter's `TableBorder.paint` draw it
 * over the cells (build log row 295): a line centred on each inner column and row edge the layout names
 * (`vline<i>`, `hline<i>`), then the outline inside the table's box.
 */
function table(props: Obj, r: Rect, theme: PaintTheme, part: (name: string) => Rect | undefined): Painted {
  const side = borderSide(props["border"], theme);
  if (side === undefined) {
    return { boxes: [] };
  }
  const { color: fill, width } = side;
  const lines: BoxPaint[] = [];
  for (let i = 1; ; i += 1) {
    const v = part(`vline${i}`);
    if (v === undefined) {
      break;
    }
    lines.push({ x: v.x - width / 2, y: v.y, w: width, h: v.h, fill, foreground: true });
  }
  for (let i = 1; ; i += 1) {
    const h = part(`hline${i}`);
    if (h === undefined) {
      break;
    }
    lines.push({ x: h.x, y: h.y - width / 2, w: h.w, h: width, fill, foreground: true });
  }
  return { boxes: [...lines, { ...r, border: { kind: "all", side }, foreground: true }] };
}

const painters: ReadonlyMap<string, Painter> = new Map<string, Painter>([
  ["Table", table],
  ["SegmentedButton", (props, r, theme) => segmentedPaint(props, r, theme) ?? {}],
  ["SecretInput", secretInputPaint],
  ["SecurePinPad", securePinPadPaint],
  ["CurrencyPicker", (props, r, theme, part) => pickerPaint(props, r, theme, "currency", part)],
  ["CountryPicker", (props, r, theme, part) => pickerPaint(props, r, theme, "country", part)],
  ["Stepper", (props, r, theme, part) => stepperPaint(props, r, theme, part) ?? {}],
  ["Image", image],
  ["CircleAvatar", circleAvatar],
  ["Container", container],
  ["AnimatedContainer", container],
  ["DecoratedBox", decoratedBox],
  ["ColoredBox", coloredBox],
  ["Card", card],
  ["Scaffold", scaffold],
  ["Divider", divider(false)],
  ["VerticalDivider", divider(true)],
  ["ClipRRect", (props, r) => clipRRect(props, r)],
  ["ClipOval", (props, r) => (props["clipBehavior"] === "none" ? {} : { clip: { ...r, oval: true } })],
  ["Opacity", (props) => opacity(props)],
  ["AnimatedOpacity", (props) => opacity(props)],
  ["FadeTransition", (props) => opacity(props)],
]);

/** Widgets that place, scroll, animate or listen, and draw nothing of their own. */
const LAYOUT_ONLY: ReadonlySet<string> = new Set([
  // A list tile without a surface of its own draws nothing.
  "ListTile",
  "ExpansionTile",
  "CheckboxListTile",
  "SwitchListTile",
  "RadioListTile",
  "Align",
  "AspectRatio",
  "Baseline",
  "Center",
  "Column",
  "ConstrainedBox",
  "Expanded",
  "FittedBox",
  "Flex",
  "Flexible",
  "FractionallySizedBox",
  "IndexedStack",
  "LimitedBox",
  "Padding",
  "Positioned",
  "PositionedDirectional",
  "Row",
  "SafeArea",
  "SizedBox",
  "Spacer",
  "Stack",
  "Transform",
  "Wrap",
  "CustomScrollView",
  "GridView",
  "ListView",
  "NestedScrollView",
  "PageView",
  "ReorderableListView",
  "Scrollbar",
  "SingleChildScrollView",
  "SliverFillRemaining",
  "SliverGrid",
  "SliverList",
  "SliverPadding",
  "SliverPersistentHeader",
  "SliverToBoxAdapter",
  "DataScope",
  "ForEach",
  "FormScope",
  "If",
  "Match",
  "Responsive",
  "Slot",
  "AnimatedAlign",
  "AnimatedCrossFade",
  "AnimatedPadding",
  "AnimatedPositioned",
  "AnimatedRotation",
  "AnimatedScale",
  "AnimatedSize",
  "AnimatedSlide",
  "AnimatedSwitcher",
  "Hero",
  "RotationTransition",
  "ScaleTransition",
  "SlideTransition",
  "Dismissible",
  "DragTarget",
  "Draggable",
  "GestureDetector",
  "InkWell",
  "InteractiveViewer",
  "RefreshIndicator",
]);

const TEXT_TYPES: ReadonlySet<string> = new Set(["Text", "RichText", "SelectableText"]);

/**
 * The colour of a text: its style's colour, else the one its component gives its texts, else the scheme's `onSurface`
 * (Material's default body colour).
 */
function textColor(node: PaintNode, theme: PaintTheme, inherited: Rgba | undefined): number {
  const style = node.props?.["style"];
  return (isObj(style) ? resolveColor(style["color"], theme) : undefined) ?? inherited ?? roleColor(theme, "onSurface");
}

function childrenOf(node: PaintNode): PaintNode[] {
  const slots = Object.values(node.slots ?? {}).flatMap((s) => (Array.isArray(s) ? s : [s as PaintNode]));
  return [...(node.children ?? []), ...slots].filter(
    (c): c is PaintNode => isObj(c) && typeof (c as { id?: unknown }).id === "string",
  );
}

/** Which kind of widget `type` is, for the canvas: a text, a painter, a layout widget, or one not painted yet. */
function roleOf(type: string, painted: boolean): NodePaint["role"] {
  if (TEXT_TYPES.has(type)) {
    return "text";
  }
  if (painted) {
    return "paint";
  }
  return LAYOUT_ONLY.has(type) ? "layout" : "placeholder";
}

/** The children an `IndexedStack` does not paint: every one but the one at `index`. */
function hiddenChild(node: PaintNode, i: number): boolean {
  return node.type === "IndexedStack" && i !== (num(node.props?.["index"]) ?? 0);
}

/**
 * The icon colour and size a widget gives the icons below it (Flutter's `IconTheme` of the Material 3 component), and
 * the colour it gives their texts (its `DefaultTextStyle`), when it sets one.
 */
interface IconContext {
  readonly color: Rgba;
  readonly size: number;
  readonly text?: Rgba;
  /** The colour a list tile gives the icon buttons in it (its `IconButtonTheme`). */
  readonly button?: Rgba;
}

/** The text colour of the components that set one for the texts below them. */
const TEXT_THEMES: Readonly<Record<string, ColorRole>> = {
  CircleAvatar: "onPrimaryContainer",
};

const ICON_THEMES: Readonly<Record<string, readonly [ColorRole, number]>> = {
  BottomAppBar: ["onSurfaceVariant", 24],
  NavigationBar: ["onSurfaceVariant", 24],
  NavigationRail: ["onSurfaceVariant", 24],
  NavigationDrawer: ["onSurfaceVariant", 24],
  SearchBar: ["onSurfaceVariant", 24],
  TextField: ["onSurfaceVariant", 24],
};

/**
 * The icon and text colours a component sets for what it holds, whatever the slot: a control's foreground, or an app
 * bar's foregroundColor, which Flutter's AppBar gives its title and its icons (build log #85).
 */
function ownForeground(node: PaintNode, theme: PaintTheme, above: IconContext): IconContext | undefined {
  // `CircleAvatar.foregroundColor` colours its texts and icons; a badge's `textColor` its label.
  const named = { CircleAvatar: "foregroundColor", Badge: "textColor" }[node.type ?? ""];
  const given = named === undefined ? undefined : resolveColor(node.props?.[named], theme);
  if (given !== undefined) {
    return { ...above, color: given, text: given };
  }
  const control = controlForeground(node, theme) ?? cupertinoForeground(node, theme);
  if (control !== undefined) {
    return {
      color:
        (node.type === "IconButton" && !disabledControl(node) ? above.button : undefined) ??
        control.icon ??
        above.color,
      size: control.iconSize ?? above.size,
      ...(control.text === undefined ? {} : { text: control.text }),
    };
  }
  return undefined;
}

/** What a widget sets for its child in `slot`: its own foreground, a chip's `deleteIconColor` for its delete icon. */
function slotForeground(
  node: PaintNode,
  slot: string | undefined,
  theme: PaintTheme,
  above: IconContext,
): IconContext | undefined {
  const own = ownForeground(node, theme, above);
  const deleted = slot === "deleteIcon" && CHIP_TYPES.has(node.type ?? "");
  const color = deleted ? resolveColor(node.props?.["deleteIconColor"], theme) : undefined;
  return own !== undefined && color !== undefined ? { ...own, color } : own;
}

/** The icon theme `node`'s child in `slot` sees: its component's, an app bar's leading icon in `onSurface`. */
function iconContextOf(node: PaintNode, slot: string | undefined, theme: PaintTheme, above: IconContext): IconContext {
  // An expansion tile's children are no part of its header: they keep the colours of where the tile sits.
  if (node.type === "MaterialBanner" && slot === "content" && isObj(node.props?.["contentTextStyle"])) {
    return { ...above, text: resolveColor(node.props["contentTextStyle"]["color"], theme) ?? 0xffffffff };
  }
  if (APP_BAR_TYPES.has(node.type ?? "")) {
    return appBarForeground(node, slot, theme) ?? above;
  }
  const own = slotForeground(node, slot, theme, above);
  if (TILE_TYPES.has(node.type ?? "") && (slot !== undefined || node.type !== "ExpansionTile")) {
    return tileForeground(node, slot, theme);
  }
  if (own !== undefined) {
    return own;
  }
  const entry = ICON_THEMES[node.type ?? ""];
  const text = TEXT_THEMES[node.type ?? ""];
  const withText = text === undefined ? above : { ...above, text: roleColor(theme, text) };
  if (entry === undefined) {
    return withText;
  }
  return { ...withText, color: roleColor(theme, entry[0]), size: entry[1] };
}

/** Flutter's default icon theme: 24 pixels, black at 87 % in a light theme and white in a dark one. */
function defaultIcons(theme: PaintTheme): IconContext {
  return { color: argbToRgba(theme.scheme.brightness === "dark" ? 0xffffffff : 0xdd000000), size: 24 };
}

/** What an `Icon` draws: its icon of a set, at its size, in its colour, else as its icon theme says. */
function iconOf(props: Obj, theme: PaintTheme, context: IconContext): IconPaint | undefined {
  const data = props["icon"];
  if (!isObj(data) || typeof data["name"] !== "string") {
    return undefined;
  }
  return {
    name: data["name"],
    set: data["set"] === "cupertino" ? "cupertino" : "material",
    size: num(props["size"]) ?? context.size,
    color: resolveColor(props["color"], theme) ?? context.color,
  };
}

/** A widget's children with their slots, in the order they are painted: an app bar's flexible space is under the rest. */
function slotEntries(node: PaintNode): [string | undefined, PaintNode][] {
  const { flexibleSpace, ...rest } = node.slots ?? {};
  const slots = Object.entries(flexibleSpace === undefined ? rest : { flexibleSpace, ...rest }).flatMap(([name, s]) =>
    (Array.isArray(s) ? s : [s as PaintNode]).map((c): [string | undefined, PaintNode] => [name, c]),
  );
  return [...(node.children ?? []).map((c): [string | undefined, PaintNode] => [undefined, c]), ...slots].filter(
    ([, c]) => isObj(c) && typeof (c as { id?: unknown }).id === "string",
  );
}

const BAR_SURFACES: ReadonlySet<string> = new Set([
  "AppBar",
  "SliverAppBar",
  "BottomAppBar",
  "Drawer",
  "NavigationDrawer",
  "CupertinoPageScaffold",
  "CupertinoTabScaffold",
]);

/** The data and media components `mediaPaint` draws. */
const MEDIA_TYPES: ReadonlySet<string> = new Set([
  "BarChart",
  "LineChart",
  "Sparkline",
  "PieChart",
  "StatusTimeline",
  "MapView",
  "OrderTrackerMap",
  "QrScanner",
  "BarcodeScanner",
  "KycCameraCapture",
  "VideoPlayer",
  "AudioPlayer",
  "QrCodeView",
  "LottieView",
  "RiveView",
  "NativeSlot",
  "ImageGallery",
]);

/** A `DropdownMenu` as its field draws it: its field's props and the text of its `label` widget (build log row 295). */
function dropdownPaintProps(node: PaintNode): Record<string, unknown> {
  const slots = (node as { slots?: Record<string, unknown> }).slots;
  const label = slots?.["label"] as { props?: { data?: unknown } } | undefined;
  const text = label?.props?.data;
  return { ...dropdownFieldProps(node.props ?? {}), ...(typeof text === "string" ? { labelText: text } : {}) };
}

/** What a widget that places its own parts paints: a Cupertino widget, a field, a search bar, a bar. */
function partsPaintOf(
  node: PaintNode,
  r: Rect,
  theme: PaintTheme,
  rects: ReadonlyMap<string, Rect>,
): Painted | undefined {
  const rectOf = (id: string) => rects.get(id);
  const cupertino = cupertinoPainterOf(node, theme);
  if (cupertino !== undefined) {
    return cupertino(node, r, theme, rectOf);
  }
  if (node.type === "DropdownMenu") {
    return fieldPaint(fieldModel(dropdownPaintProps(node)), node.id, r, theme, rectOf);
  }
  if (fieldTypes.has(node.type ?? "")) {
    return fieldPaint(fieldModel(node.props ?? {}), node.id, r, theme, rectOf);
  }
  if (node.type === "SearchBar" || node.type === "SearchAnchor") {
    return searchBarPaint(node.props ?? {}, r, theme);
  }
  const part = (name: string) => rectOf(`${node.id}#${name}`);
  return barPainters.get(node.type ?? "")?.(node, r, theme, rectOf) ?? mediaPaint(node, r, theme, part);
}

/** `Colors.black54`: the scrim under a drawer or a modal route (Material's `DrawerThemeData` and `ModalBarrier`). */
const SCRIM: Rgba = 0x0000008a;

/**
 * The widgets whose content is expected to run past their box (build log #94–#97): lists and strips that scroll
 * across, pagers whose next page waits past their edge, and scroll views squeezed into a fixed height. Each is
 * clipped to its box, as Flutter clips a scroll view (`hardEdge`), and shows a little of what follows, faded, so the
 * person sees it goes on: across, past its edge at the content's real size; down, over the last stretch inside its
 * box, where a continuation below would cover the widgets under it. The screen's own scroll view is drawn whole
 * instead, in a frame grown to hold it (STU-056, ADR-0111).
 */
const runsAcross: ReadonlySet<string> = new Set([
  "PageView",
  "TabBarView",
  "Carousel",
  "ImageGallery",
  "OnboardingPager",
  "FilterBar",
]);
const scrollViews: ReadonlySet<string> = new Set([
  "SingleChildScrollView",
  "ListView",
  "GridView",
  "CustomScrollView",
  "NestedScrollView",
  "ReorderableListView",
  ...runsAcross,
]);
/** Widgets that paint what overflows themselves (their own parts), so their own paint is clipped too. */
const ownParts: ReadonlySet<string> = new Set(["TabBar", "FilterBar"]);
/** Parts of a widget's laid-out rectangles that are not its content. */
const notContent = new Set(["viewport", "page", "scrim"]);

/** How much of a box's width its faded continuation may take past its edge; how far up from its foot a fade starts. */
const GHOST_SHARE = 0.4;
const FADE_MAX = 32;

/** Whether `node` scrolls across: its `scrollDirection`, a pager's or a strip's own, a scrollable tab bar. */
function scrollsAcross(node: PaintNode): boolean {
  const props = node.props ?? {};
  if (node.type === "TabBar") {
    return props["isScrollable"] === true;
  }
  return (
    props["scrollDirection"] === "horizontal" ||
    (props["scrollDirection"] === undefined && runsAcross.has(node.type ?? ""))
  );
}

/** The extent of `node`'s content: its children's rectangles and its own parts' (`<id>.…`, `<id>#…`). */
function contentOf(node: PaintNode, rects: ReadonlyMap<string, Rect>): Rect | undefined {
  const kids = slotEntries(node).flatMap(([, c]) => rects.get(c.id) ?? []);
  const parts = ownParts.has(node.type ?? "")
    ? [...rects].flatMap(([id, r]) =>
        (id.startsWith(`${node.id}.`) || id.startsWith(`${node.id}#`)) && !notContent.has(id.split("#")[1] ?? "")
          ? [r]
          : [],
      )
    : [];
  const all = [...kids, ...parts];
  if (all.length === 0) {
    return undefined;
  }
  const x = Math.min(...all.map((k) => k.x));
  const y = Math.min(...all.map((k) => k.y));
  return { x, y, w: Math.max(...all.map((k) => k.x + k.w)) - x, h: Math.max(...all.map((k) => k.y + k.h)) - y };
}

/** Across: the box, with the region past its edge where the content goes on, at most `GHOST_SHARE` of its width. */
function acrossClip(r: Rect, content: Rect | undefined): PaintClip {
  const reach = Math.round(r.w * GHOST_SHARE);
  const after = content === undefined ? 0 : content.x + content.w - (r.x + r.w);
  const before = content === undefined ? 0 : r.x - content.x;
  if (after > 0.5) {
    return { ...r, ghost: { x: r.x + r.w, y: r.y, w: Math.min(after, reach), h: r.h } };
  }
  if (before > 0.5) {
    const w = Math.min(before, reach);
    return { ...r, ghost: { x: r.x - w, y: r.y, w, h: r.h } };
  }
  return r;
}

/** Down, in a fixed height: the box above a fade at its foot, and the fade, where the content shows fainter. */
function downClip(r: Rect, content: Rect | undefined): PaintClip | undefined {
  if (content === undefined || content.y + content.h <= r.y + r.h + 0.5) {
    return undefined;
  }
  const band = Math.min(FADE_MAX, Math.round(r.h / 4));
  return { x: r.x, y: r.y, w: r.w, h: r.h - band, ghost: { x: r.x, y: r.y + r.h - band, w: r.w, h: band } };
}

/** The clip of a widget whose content runs past its box, with its faded continuation; undefined for any other. */
function scrollClip(node: PaintNode, r: Rect, rects: ReadonlyMap<string, Rect>): PaintClip | undefined {
  const type = node.type ?? "";
  const scrolls = scrollViews.has(type) || ownParts.has(type);
  if (!scrolls || node.props?.["clipBehavior"] === "none") {
    return undefined;
  }
  const content = contentOf(node, rects);
  if (scrollsAcross(node)) {
    return acrossClip(r, content);
  }
  // The screen's own vertical scroll view is drawn whole, in a frame grown to hold it (ADR-0111).
  return type === "TabBar" || rects.has(`${node.id}#page`) ? undefined : downClip(r, content);
}

/**
 * What a widget paints in its box `r`; a widget laid out over a scrim (a drawer shown open, a dialog or sheet page)
 * paints the scrim first, over everything below it (PC-12, PC-13).
 */
function paintOf(node: PaintNode, r: Rect, theme: PaintTheme, rects: ReadonlyMap<string, Rect>): Painted {
  const scrim = rects.get(`${node.id}#scrim`);
  const viewport = rects.get(`${node.id}#viewport`);
  // A scroll view of a live screen shows its content only inside its viewport (PC-15).
  const runs = viewport === undefined ? scrollClip(node, r, rects) : undefined;
  const clip = viewport ?? runs;
  const clipOwn = runs !== undefined && ownParts.has(node.type ?? "");
  const own =
    clip === undefined
      ? ownPaintOf(node, r, theme, rects)
      : { ...ownPaintOf(node, r, theme, rects), clip, ...(clipOwn ? { clipOwn } : {}) };
  if (scrim === undefined) {
    return own;
  }
  return { ...own, boxes: [{ ...scrim, fill: SCRIM }, ...routeSurface(node.id, theme, rects), ...(own.boxes ?? [])] };
}

/**
 * The surface a dialog or sheet page is presented on (PC-13): Material 3's dialog card (`surfaceContainerHigh`, 28
 * corners) or modal sheet (`surfaceContainerLow`, its top corners 28), from its route's `#dialog` or `#sheet` part.
 */
function routeSurface(id: string, theme: PaintTheme, rects: ReadonlyMap<string, Rect>): BoxPaint[] {
  const dialog = rects.get(`${id}#dialog`);
  if (dialog !== undefined) {
    return [{ ...dialog, fill: roleColor(theme, "surfaceContainerHigh"), radii: [28, 28, 28, 28] }];
  }
  const sheet = rects.get(`${id}#sheet`);
  return sheet === undefined
    ? []
    : [{ ...sheet, fill: roleColor(theme, "surfaceContainerLow"), radii: [28, 28, 0, 0] }];
}

/** The widgets a `clipBehavior` clips to their container. */
const CLIPPING: ReadonlySet<string> = new Set([
  "FilledButton",
  "FilledTonalButton",
  "ElevatedButton",
  "OutlinedButton",
  "TextButton",
  "FloatingActionButton",
]);

/** A control's boxes, and with a `clipBehavior` the clip of its content to its container's shape. */
function controlled(boxes: readonly BoxPaint[], node: PaintNode, r: Rect): Painted {
  const clips = node.props?.["clipBehavior"] !== undefined && node.props["clipBehavior"] !== "none";
  if (!(clips && CLIPPING.has(node.type ?? ""))) {
    return { boxes };
  }
  // A text button nothing fills has no box of its own: its container is its whole box.
  const { x, y, w, h, radii } = boxes[0] ?? { ...r, radii: undefined };
  return { boxes, clip: { x, y, w, h, ...(radii === undefined ? {} : { radii }) } };
}

/** `ProductCard`'s picture: covering the 4:3 top of its card (`AspectRatio` in the runtime's card). */
function productPicture(node: PaintNode, card: BoxPaint | undefined): readonly BoxPaint[] {
  const source = node.type === "ProductCard" ? node.props?.["image"] : undefined;
  const image = imageOf(source, "cover", "center", "cover");
  if (image === undefined || card === undefined) {
    return [];
  }
  const h = Math.min(card.h, (card.w * 3) / 4);
  return [{ x: card.x, y: card.y, w: card.w, h, radii: [12, 12, 0, 0], image }];
}

/** A chip's container, its checkmark and the scrim over its avatar; undefined for any other widget. */
function chipPaint(node: PaintNode, r: Rect, theme: PaintTheme, rects: ReadonlyMap<string, Rect>): Painted | undefined {
  if (!CHIP_TYPES.has(node.type ?? "")) {
    return undefined;
  }
  const avatar = node.slots?.["avatar"];
  const avatarId = isObj(avatar) && typeof avatar["id"] === "string" ? avatar["id"] : undefined;
  const marks = chipMarks(
    node,
    theme,
    rects.get(`${node.id}#checkmark`),
    avatarId === undefined ? undefined : rects.get(avatarId),
  );
  // The container is the chip's own height inside its tap target.
  const height = rects.get(`${node.id}#container`)?.h ?? 32;
  const remove = chipDelete(node, theme, rects.get(`${node.id}#delete`));
  const glyphs = remove === undefined ? marks.glyphs : [...marks.glyphs, remove];
  return { boxes: [...chipBoxes(node, r, theme, height), ...marks.boxes], glyphs };
}

/** What a widget paints in its box `r`: its parts, a surface, a Layer 2 component's, a control's, or its painter's. */
function ownPaintOf(node: PaintNode, r: Rect, theme: PaintTheme, rects: ReadonlyMap<string, Rect>): Painted {
  const type = node.type ?? "";
  const surface = barSurface(node, r, theme);
  const layer2 = layer2Paint(type, r, theme);
  const control = controlPainters.get(type);
  return (
    partsPaintOf(node, r, theme, rects) ??
    (type === "Drawer" ? drawerPaint(node.props ?? {}, r, theme) : undefined) ??
    (type === "BottomAppBar" ? bottomAppBarPaint(node.props ?? {}, r, theme) : undefined) ??
    (APP_BAR_TYPES.has(type) ? appBarPaint(node, r, theme, (id) => rects.get(id)) : undefined) ??
    commercePaint(node, r, theme) ??
    tilePaint(node, r, theme, rects.get(`${node.id}#control`)) ??
    chipPaint(node, r, theme, rects) ??
    (surface === undefined ? undefined : { boxes: surface }) ??
    (layer2 === undefined
      ? undefined
      : { boxes: [...layer2.boxes, ...productPicture(node, layer2.boxes[0])], parts: layer2.parts }) ??
    (control === undefined ? undefined : controlled(control(node, r, theme), node, r)) ??
    painters.get(type)?.(node.props ?? {}, r, theme, (name) => rects.get(`${node.id}#${name}`)) ??
    {}
  );
}

/** Whether a widget of `type` has a painter of its own (a placeholder is drawn for one that has none). */
function paintsItself(type: string): boolean {
  return (
    painters.has(type) ||
    controlPainters.has(type) ||
    fieldTypes.has(type) ||
    type === "SearchBar" ||
    type === "SearchAnchor" ||
    barPainters.has(type) ||
    BAR_SURFACES.has(type) ||
    cupertinoPainters.has(type) ||
    COMMERCE_TYPES.has(type) ||
    MEDIA_TYPES.has(type)
  );
}

/**
 * The glyph a widget draws: an `Icon`'s, at the text scale its box `r` was sized at when it follows it, the check of a
 * checked checkbox, or a close or back button's own (#69).
 */
function ownIcon(node: PaintNode, r: Rect, theme: PaintTheme, icons: IconContext): IconPaint | undefined {
  if (node.type === "Icon") {
    const icon = iconOf(node.props ?? {}, theme, icons);
    return icon === undefined || r.textScale === undefined ? icon : { ...icon, size: icon.size * r.textScale };
  }
  const button = buttonGlyph(node, theme);
  if (button !== undefined) {
    return { name: button.name, set: "material", size: button.size, color: button.color };
  }
  const mark = checkboxMark(node, theme);
  return mark === undefined ? undefined : { name: mark.name, set: "material", size: 18, color: mark.color };
}

/** `painted` with its clip under the turn of the widget's box `r`: a rotated widget clips its children rotated. */
function turnedClip(painted: Painted, r: Rect): Painted {
  return painted.clip === undefined || r.turn === undefined
    ? painted
    : { ...painted, clip: { ...painted.clip, turn: r.turn } };
}

/** Walks a screen's widgets in paint order and records how each is drawn. */
class TreePainter {
  readonly out = new Map<string, NodePaint>();
  private order = 0;

  /** The widgets that lay out texts of their own (`<id>#p<n>`): Layer 2 components. */
  private readonly partOwners: ReadonlySet<string>;

  constructor(
    private readonly rects: ReadonlyMap<string, Rect>,
    private readonly theme: PaintTheme,
  ) {
    // A box built for a list slot has no id; it owns nothing.
    const parts = [...rects.keys()].filter((k) => typeof k === "string" && k.includes("#p"));
    this.partOwners = new Set(parts.map((k) => k.slice(0, k.indexOf("#"))));
  }

  hide(node: PaintNode): void {
    if (this.rects.has(node.id)) {
      this.out.set(node.id, { role: "hidden", boxes: [], order: Math.max(0, this.order - 1), opacity: 0, clips: [] });
    }
    for (const child of childrenOf(node)) {
      this.hide(child);
    }
  }

  /**
   * How `node` is drawn: an icon, a text, a painted widget, a layout widget, or a placeholder; an image with no source
   * the canvas knows is a placeholder, and a component that lays out its own texts is drawn by them.
   */
  private roleOf(node: PaintNode, painted: Painted, icon: IconPaint | undefined): NodePaint["role"] {
    const type = node.type ?? "";
    if (icon !== undefined && type === "Icon") {
      return "icon";
    }
    if (this.rects.has(`${node.id}#scrim`)) {
      // A drawer or a page on a route paints its scrim and surface, whatever it is.
      return "paint";
    }
    if (TILE_TYPES.has(type) && (painted.boxes?.length ?? 0) + (painted.glyphs?.length ?? 0) > 0) {
      // A tile draws its control (#70) and its surface; without either it is layout only.
      return "paint";
    }
    const sourceless = type === "Image" && (painted.boxes?.length ?? 0) === 0;
    const role = roleOf(type, paintsItself(type) && !sourceless);
    return role === "placeholder" && this.partOwners.has(node.id) ? "layout" : role;
  }

  visit(node: PaintNode, opacity: number, clips: readonly PaintClip[], icons: IconContext): void {
    const r = this.rects.get(node.id);
    const painted: Painted = r === undefined ? {} : turnedClip(paintOf(node, r, this.theme, this.rects), r);
    if (r !== undefined) {
      const icon = ownIcon(node, r, this.theme, icons);
      const parts = painted.parts ?? (this.partOwners.has(node.id) ? layer2Parts(this.theme) : undefined);
      this.record(
        node,
        this.roleOf(node, painted, icon),
        { ...painted, ...(parts === undefined ? {} : { parts }) },
        opacity,
        clips,
        { icon, text: icons.text },
      );
    }
    const childOpacity = opacity * (painted.opacity ?? 1);
    const childClips = painted.clip === undefined ? clips : [...clips, painted.clip];
    slotEntries(node).forEach(([slot, child], i) => {
      if (hiddenChild(node, i)) {
        this.hide(child);
      } else {
        this.visit(
          child,
          childOpacity * (painted.slotOpacity?.[slot ?? ""] ?? 1),
          childClips,
          iconContextOf(node, slot, this.theme, icons),
        );
      }
    });
  }

  private record(
    node: PaintNode,
    role: NodePaint["role"],
    painted: Painted,
    opacity: number,
    clips: readonly PaintClip[],
    own: { readonly icon: IconPaint | undefined; readonly text: Rgba | undefined },
  ): void {
    const icon = own.icon;
    const draws = role !== "layout" && (role !== "paint" || (painted.boxes?.length ?? 0) > 0);
    this.out.set(node.id, {
      role,
      boxes: painted.boxes ?? [],
      order: draws ? this.order++ : Math.max(0, this.order - 1),
      opacity,
      clips: ownClips(painted, clips),
      ...(role === "text" ? { textColor: textColor(node, this.theme, own.text) } : {}),
      ...(icon === undefined ? {} : { icon }),
      ...(painted.texts === undefined || painted.texts.length === 0 ? {} : { texts: painted.texts }),
      ...(painted.glyphs === undefined || painted.glyphs.length === 0 ? {} : { glyphs: painted.glyphs }),
      ...(painted.parts === undefined ? {} : { partColors: painted.parts }),
      ...(painted.lines === undefined || painted.lines.length === 0 ? {} : { lines: painted.lines }),
    });
  }
}

/** The clips of a widget's own paint: its ancestors', and its own clip when it cuts its own parts too. */
function ownClips(painted: Painted, clips: readonly PaintClip[]): readonly PaintClip[] {
  return painted.clipOwn === true && painted.clip !== undefined ? [...clips, painted.clip] : clips;
}

/**
 * Paints the widget tree under `root` whose laid-out rectangles are `rects` (by widget id): each widget's boxes in paint
 * order, with the opacity and clips of its ancestors. Widgets without a rectangle are walked through, not painted.
 */
export function paintTree(
  root: PaintNode | null | undefined,
  rects: ReadonlyMap<string, Rect>,
  theme: PaintTheme,
): Map<string, NodePaint> {
  const painter = new TreePainter(rects, theme);
  if (root !== null && root !== undefined) {
    painter.visit(root, 1, [], defaultIcons(theme));
  }
  return painter.out;
}
