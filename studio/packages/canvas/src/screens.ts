// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Screens laid out in the canvas worker (ADR-0013 Threading, Text): each
 * screen document goes through `@plux/layout` with the SkParagraph engine, and
 * the laid-out boxes become scene items — the device frame, the boxes inside
 * it, and a translucent region below the frame for content taller than the
 * device (STU-056).
 */

import {
  type BorderPaint,
  type BoxPaint,
  type FlexOverflow,
  type IconPaint,
  layoutScreen,
  type NodePaint,
  type ParagraphEngine,
  type Placed,
  type PlacedRun,
  TextDirection,
  type UnbuiltWidget,
  type ViewPadding,
  type WidgetNode,
} from "@plux/layout";
import { chromeItems } from "./chrome.ts";
import { makeRect, moveTurn, turnBounds, turnPoint, undoTurn } from "./geometry.ts";
import type {
  ClipSpec,
  DeviceChromeSpec,
  IconNames,
  ItemSpec,
  RectSpec,
  SceneOp,
  ScreenDocument,
  ScreenHeight,
  ScreenMove,
  ScreenStyle,
  SidesSpec,
  TextRunSpec,
  TurnSpec,
} from "./protocol.ts";
import { moveSpec, outlineOf, textHeight } from "./scene.ts";

/** The style a screen's items are made with: the plugin's, with the foot of this screen's frame (ADR-0111). */
interface FramedStyle extends ScreenStyle {
  /** The height of the screen's frame: the device's, or more where the page grew to hold its scroll content. */
  readonly frameHeight: number;
}

/** The scene id of a screen's device frame. */
export const frameId = (screen: string) => `screen:${screen}`;
/** The scene id of a screen's name above its frame. */
export const titleId = (screen: string) => `title:${screen}`;
/** The scene id of a screen's overflow region (STU-056). */
export const overflowId = (screen: string) => `overflow:${screen}`;

function boxItem(s: ScreenDocument, b: Placed, style: FramedStyle): ItemSpec {
  const beyond = b.y >= style.frameHeight;
  const common = {
    id: `${s.id}/${b.id}`,
    x: s.x + b.x,
    y: s.y + b.y,
    w: b.w,
    z: 2,
    ...(beyond ? {} : { frame: frameId(s.id) }),
  };
  if (b.kind === "text" && b.text !== undefined) {
    return {
      kind: "text",
      ...common,
      h: b.h,
      text: b.text,
      size: style.theme.fontSize * (b.textScale ?? 1),
      families: style.theme.fontFamilies,
      color: beyond ? style.overflowText : style.text,
    };
  }
  return {
    kind: "rect",
    ...common,
    h: b.h,
    radius: 8,
    fill: beyond ? style.overflowBox : b.kind === "placeholder" ? style.placeholder : style.box,
    stroke: { color: beyond ? style.overflowStroke : style.boxStroke, width: 1 },
    ...(b.text === undefined ? {} : { label: b.text }),
  };
}

/** The suffix of the scene id of a labelled box's label; a hit on the label is a hit on its box. */
export const LABEL_SUFFIX = "#label";

/**
 * The label of a labelled box (a button's text, an input's hint, a placeholder's widget type), centred in it on one
 * line at the theme's control text size, at the text scale it was measured at; a box too small to read a label in gets
 * none.
 */
function labelItem(s: ScreenDocument, b: Placed, style: FramedStyle): ItemSpec | null {
  const size = Math.round(style.theme.fontSize * 0.875) * (b.textScale ?? 1);
  if (b.kind === "text" || b.text === undefined || b.text === "" || b.h < size * 1.5 || b.w < size * 2) {
    return null;
  }
  const beyond = b.y >= style.frameHeight;
  const pad = Math.min(12, b.w / 8);
  return {
    kind: "text",
    id: `${s.id}/${b.id}${LABEL_SUFFIX}`,
    x: s.x + b.x + pad,
    y: s.y + b.y + (b.h - size * 1.36) / 2,
    w: b.w - 2 * pad,
    text: b.text,
    size,
    color: beyond ? style.overflowText : style.text,
    align: "center",
    maxLines: 1,
    families: style.theme.fontFamilies,
    z: 3,
    ...(beyond ? {} : { frame: frameId(s.id) }),
  };
}

/** The suffix of the scene ids of the boxes a widget paints; a hit on one is a hit on the widget. */
export const PAINT_SUFFIX = "#paint";

/** The depth a painted widget's items are drawn at: its paint order above the frame; foreground decorations above all. */
const PAINT_Z = 2;
const FOREGROUND_Z = 5000;

/** A turn on the screen as one in the world; none stays none. */
function turnIn(s: ScreenDocument, turn: TurnSpec | undefined): { turn?: TurnSpec } {
  return turn === undefined ? {} : { turn: moveTurn(turn, s.x, s.y) };
}

function clipsOf(s: ScreenDocument, paint: NodePaint): { clips?: ClipSpec[] } {
  return paint.clips.length === 0
    ? {}
    : {
        clips: paint.clips.map((c) => ({
          x: s.x + c.x,
          y: s.y + c.y,
          w: c.w,
          h: c.h,
          ...(c.radii === undefined ? {} : { radii: c.radii }),
          ...(c.oval === true ? { oval: true } : {}),
          ...turnIn(s, c.turn),
        })),
      };
}

/** The clips of a text's item: its widget's and, where its lines run on past its box, the box the device cuts them at. */
function textClipsOf(s: ScreenDocument, b: Placed, paint: NodePaint): { clips?: ClipSpec[] } {
  const own = clipsOf(s, paint);
  if (b.textStyle?.softWrap !== false || b.textStyle.overflow === "visible") {
    return own;
  }
  return { clips: [...(own.clips ?? []), { x: s.x + b.x, y: s.y + b.y, w: b.w, h: b.h, ...turnIn(s, b.turn) }] };
}

function sidesOf(border: Extract<BorderPaint, { kind: "sides" }>): SidesSpec {
  const { top, right, bottom, left } = border;
  return {
    ...(top === undefined ? {} : { top }),
    ...(right === undefined ? {} : { right }),
    ...(bottom === undefined ? {} : { bottom }),
    ...(left === undefined ? {} : { left }),
  };
}

/**
 * The style fields of a screen text's item: the style it was measured in, else the theme's, its sizes at the text scale
 * it was measured at (A11Y-005). As in Flutter's `TextScaler`, the tracking and the line height's factor are not scaled.
 */
function textStyleOf(b: Placed, style: ScreenStyle) {
  const t = b.textStyle;
  const scale = b.textScale ?? 1;
  if (t === undefined) {
    return { size: style.theme.fontSize * scale, families: style.theme.fontFamilies };
  }
  return {
    size: t.size * scale,
    families: t.family === undefined ? style.theme.fontFamilies : [t.family, ...style.theme.fontFamilies],
    ...(t.weight === 400 ? {} : { weight: t.weight }),
    ...(t.italic ? { italic: true } : {}),
    ...(t.letterSpacing === 0 ? {} : { letterSpacing: t.letterSpacing }),
    height: t.height,
    ...(t.decoration === undefined ? {} : { decoration: t.decoration }),
    ...(t.align === undefined ? {} : { align: t.align }),
    ...(t.maxLines === undefined ? {} : { maxLines: t.maxLines }),
    ...(t.overflow === undefined ? {} : { overflow: t.overflow }),
    ...(t.softWrap === undefined ? {} : { softWrap: t.softWrap }),
    ...(t.spans === undefined ? {} : { spans: t.spans.map((r) => runOf(r, scale)) }),
  };
}

/** A rich text's run as the canvas draws it, at the text's scale; a run without a colour takes the text's. */
function runOf(r: PlacedRun, scale: number): TextRunSpec {
  return {
    text: r.text,
    size: r.size * scale,
    weight: r.weight,
    italic: r.italic,
    letterSpacing: r.letterSpacing,
    height: r.height,
    ...(r.color === undefined ? {} : { color: r.color }),
    ...(r.decoration === undefined ? {} : { decoration: r.decoration }),
    ...(r.family === undefined ? {} : { family: r.family }),
  };
}

/** Icon names as glyphs: the code point and families of an icon, and whether right-to-left text mirrors it. */
interface IconGlyphs {
  glyph(
    icon: IconPaint,
  ): { readonly text: string; readonly families: readonly string[]; readonly mirrored: boolean } | undefined;
}

function iconGlyphs(icons: IconNames): IconGlyphs {
  const mirrored = new Set(icons.mirrored);
  return {
    glyph(icon) {
      const point = icons[icon.set][icon.name];
      return point === undefined
        ? undefined
        : {
            text: String.fromCodePoint(point),
            families: icons.families[icon.set],
            mirrored: mirrored.has(`${icon.set} ${icon.name}`),
          };
    },
  };
}

/**
 * An icon as Flutter's `Icon` draws it: its glyph at its size, a line one size high, centred in the icon's box; an
 * empty box over the bounds selects it.
 */
function iconItems(
  s: ScreenDocument,
  b: Placed,
  paint: NodePaint,
  icon: IconPaint,
  glyph: { readonly text: string; readonly families: readonly string[]; readonly mirrored: boolean },
  style: FramedStyle,
): ItemSpec[] {
  const frame = b.y >= style.frameHeight ? {} : { frame: frameId(s.id) };
  const z = PAINT_Z + paint.order;
  const faded = paint.opacity < 1 ? { opacity: paint.opacity } : {};
  return [
    { kind: "rect", id: `${s.id}/${b.id}`, x: s.x + b.x, y: s.y + b.y, w: b.w, h: b.h, radius: 0, z, ...frame },
    {
      kind: "text",
      id: `${s.id}/${b.id}${PAINT_SUFFIX}glyph`,
      x: s.x + b.x + (b.w - icon.size) / 2,
      y: s.y + b.y + (b.h - icon.size) / 2,
      w: icon.size,
      text: glyph.text,
      size: icon.size,
      height: 1,
      align: "center",
      color: icon.color,
      families: glyph.families,
      ...(glyph.mirrored && style.textDirection === TextDirection.rtl ? { mirror: true } : {}),
      ...faded,
      ...clipsOf(s, paint),
      z: z + 0.5,
      ...frame,
    },
  ];
}

/** The image key of an app asset: the host sets its bytes under it (`setImages`). */
export const assetImageKey = (asset: string): string => `asset:${asset}`;

/**
 * A box's image as the canvas draws it: an asset by its key, fitted, over the surface container while it loads; a
 * network image is the device's to load, so the box shows the placeholder only.
 */
function imageOf(box: BoxPaint, style: ScreenStyle): Partial<RectSpec> {
  const image = box.image;
  if (image === undefined) {
    return {};
  }
  const placeholder = box.fill === undefined ? { placeholder: style.box } : {};
  return {
    ...(image.asset === undefined ? {} : { image: assetImageKey(image.asset) }),
    imageFit: {
      fit: image.fit,
      alignX: image.alignX,
      alignY: image.alignY,
      ...placeholder,
      ...(image.tint === undefined ? {} : { tint: image.tint }),
      ...(image.blend === undefined ? {} : { blend: image.blend }),
    },
  };
}

/** A widget's glyph over the boxes it paints (a checkbox's check over its box). */
function glyphItems(
  s: ScreenDocument,
  b: Placed,
  paint: NodePaint,
  icon: IconPaint,
  glyph: { readonly text: string; readonly families: readonly string[]; readonly mirrored: boolean },
  style: FramedStyle,
): ItemSpec[] {
  const frame = b.y >= style.frameHeight ? {} : { frame: frameId(s.id) };
  return [
    ...iconItems(s, b, paint, icon, glyph, style),
    ...paint.boxes.map((box, i) => paintedBox(s, b, paint, box, i, frame, style)),
  ];
}

/** One painted box of a widget as a scene item. */
function paintedBox(
  s: ScreenDocument,
  b: Placed,
  paint: NodePaint,
  box: BoxPaint,
  i: number,
  frame: object,
  style: ScreenStyle,
): ItemSpec {
  const border = box.border;
  return {
    kind: "rect",
    id: `${s.id}/${b.id}${PAINT_SUFFIX}${i}`,
    x: s.x + box.x,
    y: s.y + box.y,
    w: box.w,
    h: box.h,
    radius: 0,
    ...(box.radii === undefined ? {} : { radii: box.radii }),
    ...(box.oval === true ? { oval: true } : {}),
    ...(box.fill === undefined ? {} : { fill: box.fill }),
    ...(box.gradient === undefined
      ? {}
      : {
          gradient: {
            ...box.gradient,
            from: [s.x + box.gradient.from[0], s.y + box.gradient.from[1]],
            to: [s.x + box.gradient.to[0], s.y + box.gradient.to[1]],
          },
        }),
    ...(box.shadows === undefined ? {} : { shadows: box.shadows }),
    ...(box.arc === undefined ? {} : { arc: box.arc }),
    ...imageOf(box, style),
    ...(border === undefined ? {} : border.kind === "all" ? { stroke: border.side } : { sides: sidesOf(border) }),
    ...(paint.opacity < 1 ? { opacity: paint.opacity } : {}),
    ...clipsOf(s, paint),
    z: box.foreground === true ? FOREGROUND_Z + paint.order : PAINT_Z + paint.order,
    ...frame,
  };
}

/**
 * The scene items of a widget laid out with a paint theme (STU-005): the boxes it paints, its text in its colour, a
 * neutral box for a widget not painted yet, and an empty box over its bounds for selection and hit testing.
 */
function paintedItems(
  s: ScreenDocument,
  b: Placed,
  paint: NodePaint,
  style: FramedStyle,
  glyphs?: IconGlyphs,
): ItemSpec[] {
  if (paint.role === "hidden") {
    return [];
  }
  const glyph = paint.icon === undefined ? undefined : glyphs?.glyph(paint.icon);
  if (paint.icon !== undefined && glyph !== undefined) {
    return glyphItems(s, b, paint, paint.icon, glyph, style);
  }
  const beyond = b.y >= style.frameHeight;
  const frame = beyond ? {} : { frame: frameId(s.id) };
  const z = PAINT_Z + paint.order;
  const own = { id: `${s.id}/${b.id}`, x: s.x + b.x, y: s.y + b.y, w: b.w, z, ...frame };
  if (paint.role === "text" && b.text !== undefined) {
    return [
      {
        kind: "text",
        ...own,
        h: b.h,
        text: b.text,
        ...textStyleOf(b, style),
        color: paint.textColor ?? style.text,
        ...(paint.opacity < 1 ? { opacity: paint.opacity } : {}),
        ...textClipsOf(s, b, paint),
      },
    ];
  }
  if (paint.role === "placeholder") {
    const placeholder = boxItem(s, b, style);
    const label = labelItem(s, b, style);
    const faded = { z, ...(paint.opacity < 1 ? { opacity: paint.opacity } : {}), ...clipsOf(s, paint) };
    return [
      { ...placeholder, ...faded } as ItemSpec,
      ...(label === null ? [] : [{ ...label, ...faded, z: z + 0.5 } as ItemSpec]),
    ];
  }
  return [
    { kind: "rect", ...own, h: b.h, radius: 0 },
    ...paint.boxes.map((box, i) => paintedBox(s, b, paint, box, i, frame, style)),
    ...webImageGlyphs(s, b, paint, style, glyphs, frame),
    ...partItems(s, b, paint, style, glyphs, frame),
  ];
}

/**
 * A text a component laid out itself (`<id>#p<n>`, a Layer 2 component's), drawn in the style it was measured in and
 * in its owner's colour for titles or the rest; undefined for any other box.
 */
function textPartItem(
  s: ScreenDocument,
  b: Placed,
  paints: ReadonlyMap<string, NodePaint>,
  style: FramedStyle,
): ItemSpec | undefined {
  const cut = typeof b.id === "string" ? b.id.indexOf("#p") : -1;
  if (cut < 0 || b.kind !== "text" || b.text === undefined || b.textStyle === undefined) {
    return undefined;
  }
  const owner = paints.get(b.id.slice(0, cut));
  const colors = owner?.partColors;
  const color = colors === undefined ? style.text : b.textStyle.size >= 16 ? colors.title : colors.body;
  return {
    kind: "text",
    id: `${s.id}/${b.id}`,
    x: s.x + b.x,
    y: s.y + b.y,
    w: b.w,
    h: b.h,
    text: b.text,
    ...textStyleOf(b, style),
    color,
    ...(owner === undefined ? {} : { z: PAINT_Z + owner.order + 0.5, ...textClipsOf(s, b, owner) }),
    ...(b.y >= style.frameHeight ? {} : { frame: frameId(s.id) }),
    z: PAINT_Z + (owner?.order ?? 0) + 0.5,
  } as ItemSpec;
}

/** The texts and icons a widget places itself (a field's label, hint and icons), over its boxes. */
function partItems(
  s: ScreenDocument,
  b: Placed,
  paint: NodePaint,
  style: ScreenStyle,
  glyphs: IconGlyphs | undefined,
  frame: object,
): ItemSpec[] {
  const z = PAINT_Z + paint.order + 0.5;
  const fade = { ...(paint.opacity < 1 ? { opacity: paint.opacity } : {}), ...clipsOf(s, paint) };
  const texts = (paint.texts ?? []).map(
    (t, i): ItemSpec => ({
      kind: "text",
      id: `${s.id}/${b.id}${PAINT_SUFFIX}t${i}`,
      x: s.x + t.x,
      y: s.y + t.y,
      w: t.w,
      ...(t.lines === undefined ? {} : { h: t.lines * t.style.size * t.style.height }),
      text: t.text,
      size: t.style.size,
      families: t.style.family === undefined ? style.theme.fontFamilies : [t.style.family, ...style.theme.fontFamilies],
      ...(t.style.weight === 400 ? {} : { weight: t.style.weight }),
      ...(t.style.letterSpacing === 0 ? {} : { letterSpacing: t.style.letterSpacing }),
      height: t.style.height,
      maxLines: t.lines ?? 1,
      ...(t.align === undefined ? {} : { align: t.align }),
      color: t.color,
      ...fade,
      ...(t.cut === undefined
        ? {}
        : {
            overflow: "clip",
            clips: [
              ...(fade.clips ?? []),
              { x: s.x + t.cut.x, y: s.y + t.cut.y, w: t.cut.w, h: t.cut.h, ...turnIn(s, b.turn) },
            ],
          }),
      z,
      ...frame,
    }),
  );
  const icons = (paint.glyphs ?? []).flatMap((g, i): ItemSpec[] => {
    const glyph = glyphs?.glyph(g);
    return glyph === undefined
      ? []
      : [
          {
            kind: "text",
            id: `${s.id}/${b.id}${PAINT_SUFFIX}g${i}`,
            x: s.x + g.x + (g.w - g.size) / 2,
            y: s.y + g.y + (g.h - g.size) / 2,
            w: g.size,
            text: glyph.text,
            size: g.size,
            height: 1,
            align: "center",
            color: g.color,
            families: glyph.families,
            ...fade,
            z: g.foreground === true ? FOREGROUND_Z + paint.order + 0.5 : z,
            ...frame,
          },
        ];
  });
  const lines = (paint.lines ?? []).map(
    (l, i): ItemSpec => ({
      kind: "link",
      id: `${s.id}/${b.id}${PAINT_SUFFIX}l${i}`,
      from: { x: s.x + l.x1, y: s.y + l.y1 },
      to: { x: s.x + l.x2, y: s.y + l.y2 },
      stroke: { color: l.color, width: l.width },
      z,
    }),
  );
  return [...texts, ...icons, ...lines];
}

/** A web image's placeholder carries an image glyph: the canvas does not load it (the device does). */
function webImageGlyphs(
  s: ScreenDocument,
  b: Placed,
  paint: NodePaint,
  style: ScreenStyle,
  glyphs: IconGlyphs | undefined,
  frame: object,
): ItemSpec[] {
  return paint.boxes.flatMap((box, i): ItemSpec[] => {
    const size = Math.min(24, box.w * 0.5, box.h * 0.5);
    const glyph =
      box.image?.url === undefined || size < 8
        ? undefined
        : glyphs?.glyph({ name: "image", set: "material", size, color: style.text });
    if (glyph === undefined) {
      return [];
    }
    return [
      {
        kind: "text",
        id: `${s.id}/${b.id}${PAINT_SUFFIX}${i}web`,
        x: s.x + box.x + (box.w - size) / 2,
        y: s.y + box.y + (box.h - size) / 2,
        w: size,
        text: glyph.text,
        size,
        height: 1,
        align: "center",
        color: ((style.text & 0xffffff00) | 0x8a) >>> 0,
        families: glyph.families,
        ...clipsOf(s, paint),
        z: PAINT_Z + paint.order + 0.5,
        ...frame,
      },
    ];
  });
}

/** The corner radius of a device frame without chrome: a generic phone's. */
export const DEFAULT_FRAME_RADIUS = 32;

/** The header above a frame (PC-11): the screen's name at the start, its route and kind after it, muted. */
function headerItems(s: ScreenDocument, style: ScreenStyle): ItemSpec[] {
  const { width } = style.theme;
  if (style.title === undefined || s.title === "") {
    return [];
  }
  const meta = s.meta === undefined || s.meta === "" ? undefined : s.meta;
  // The name takes what the meta leaves, at least half the width; the meta ends at the frame's end.
  const metaWidth = meta === undefined ? 0 : Math.min(width * 0.5, meta.length * 7 + 8);
  const items: ItemSpec[] = [
    {
      kind: "text",
      id: titleId(s.id),
      x: s.x + 4,
      y: s.y - 30,
      w: width - 8 - metaWidth,
      text: s.title,
      size: 15,
      weight: "bold",
      color: style.title,
      maxLines: 1,
      families: style.theme.fontFamilies,
      z: 2,
    },
  ];
  if (meta !== undefined) {
    items.push({
      kind: "text",
      id: `${titleId(s.id)}${META_SUFFIX}`,
      x: s.x + width - 4 - metaWidth,
      y: s.y - 28,
      w: metaWidth,
      text: meta,
      size: 12,
      color: style.meta ?? style.title,
      align: "end",
      maxLines: 1,
      families: style.theme.fontFamilies,
      z: 2,
    });
  }
  return items;
}

/** The suffix of the scene id of a screen's route and kind after its name; a hit on it is a hit on the header. */
export const META_SUFFIX = "#meta";

/**
 * The scene items of one laid-out screen. Its frame is `frameHeight` high: the device's height, or more where the page
 * grew to hold its scroll content (ADR-0111), with a mark at each side where the device's view ends. Content below the
 * frame, of a box that does not scroll, is drawn in the overflow region (STU-056).
 */
function screenItems(
  s: ScreenDocument,
  boxes: readonly Placed[],
  heights: { readonly content: number; readonly frame: number },
  plain: ScreenStyle,
  glyphs?: IconGlyphs,
): ItemSpec[] {
  const style: FramedStyle = { ...plain, frameHeight: Math.max(plain.deviceHeight, heights.frame) };
  const { width } = style.theme;
  const items: ItemSpec[] = [
    {
      kind: "frame",
      id: frameId(s.id),
      name: s.title,
      x: s.x,
      y: s.y,
      w: width,
      h: style.frameHeight,
      radius: style.chrome?.radius ?? DEFAULT_FRAME_RADIUS,
      fill: style.frame,
      stroke: { color: style.frameStroke, width: 2 },
      shadow: true,
      z: 1,
    },
    ...headerItems(s, style),
  ];
  if (style.chrome !== undefined) {
    items.push(
      ...chromeItems(
        s,
        style.chrome,
        frameId(s.id),
        { width, height: style.frameHeight },
        boxes,
        style.frame,
        style.theme.fontFamilies,
        style.textDirection === TextDirection.rtl,
      ),
    );
  }
  items.push(...foldItems(s, style));
  const overflow = Math.max(0, heights.content - style.frameHeight);
  if (overflow > 0) {
    items.push({
      kind: "rect",
      id: overflowId(s.id),
      x: s.x,
      y: s.y + style.frameHeight,
      w: width,
      h: overflow,
      radius: 0,
      fill: style.overflowFill,
      stroke: { color: style.overflowStroke, width: 1 },
      z: 1,
    });
  }
  items.push(...emptyWrapperItems(s, boxes, style));
  const paints = new Map(boxes.flatMap((b) => (b.paint === undefined ? [] : [[b.id, b.paint] as const])));
  const radius = style.chrome?.radius ?? DEFAULT_FRAME_RADIUS;
  const corners = { x: s.x, y: s.y, w: width, h: style.frameHeight, r: radius };
  for (const b of boxes) {
    const made = boxItems(s, b, paints, style, glyphs).map((item) => turnedItem(item, turnIn(s, b.turn).turn));
    items.push(...made.map((item) => inCorners(item, corners)), ...ghostItems(s, paintOfItems(b, paints), made));
  }
  return items;
}

/**
 * An item of a widget under `turn` (STU-005): a box or a text is drawn under it, as is all it draws itself with; a line
 * goes from where the turn takes its start to where it takes its end, as wide as the turn scales it.
 */
function turnedItem(item: ItemSpec, turn: TurnSpec | undefined): ItemSpec {
  if (turn === undefined || item.kind === "frame") {
    return item;
  }
  if (item.kind !== "link") {
    return { ...item, turn };
  }
  const [a, b, c, d] = turn;
  const at = ({ x, y }: { readonly x: number; readonly y: number }) => {
    const [tx, ty] = turnPoint(turn, x, y);
    return { x: tx, y: ty };
  };
  const width = item.stroke.width * Math.sqrt(Math.abs(a * d - b * c));
  return { ...item, from: at(item.from), to: at(item.to), stroke: { ...item.stroke, width } };
}

/** The scene id of a mark at the side of a grown screen's frame, where the device's view ends (ADR-0111). */
export const foldId = (screen: string, side: "start" | "end") => `fold:${screen}:${side}`;

/** How far a fold mark reaches out from the frame's side, and how far it stands off it, in world units. */
const FOLD_MARK = { length: 10, gap: 4, thickness: 2 } as const;

/**
 * The marks of a grown frame (ADR-0111): a short line just outside each side of the frame at the device's height,
 * where a device's view ends before it scrolls, so the frame's content is never covered. None at the device's height.
 */
function foldItems(s: ScreenDocument, style: FramedStyle): ItemSpec[] {
  if (style.frameHeight <= style.deviceHeight) {
    return [];
  }
  const { length, gap, thickness } = FOLD_MARK;
  const y = s.y + style.deviceHeight - thickness / 2;
  const mark = (side: "start" | "end", x: number): ItemSpec => ({
    kind: "rect",
    id: foldId(s.id, side),
    x,
    y,
    w: length,
    h: thickness,
    radius: thickness / 2,
    fill: style.frameStroke,
    z: 1,
  });
  return [mark("start", s.x - gap - length), mark("end", s.x + style.theme.width + gap)];
}

/** The least width and height, in world units, of the outline of an empty wrapper (#68). */
const EMPTY_WRAPPER_MIN = 24;

/** The nodes of a screen's tree by id, and whether each holds content (a slotted or child node). */
function contentOf(
  root: WidgetNode | null | undefined,
): Map<string, { readonly type: string; readonly empty: boolean }> {
  const out = new Map<string, { type: string; empty: boolean }>();
  const visit = (n: WidgetNode | null | undefined): void => {
    if (n === null || n === undefined || typeof n !== "object") {
      return;
    }
    const slotted = Object.values(n.slots ?? {}).flatMap((v) => (Array.isArray(v) ? v : [v])) as WidgetNode[];
    const kids = [...slotted, ...(n.children ?? [])].filter((k) => k !== null && k !== undefined);
    if (typeof n.id === "string") {
      out.set(n.id, { type: n.type ?? "", empty: kids.length === 0 });
    }
    for (const k of kids) {
      visit(k);
    }
  };
  visit(root);
  return out;
}

/**
 * Outlines for the wrappers that hold nothing and are laid out too small to see — an empty `Card`, `Container` or
 * `Padding` has no size in Flutter (#68). Each is dashed, at least `EMPTY_WRAPPER_MIN` on a side from where the widget
 * sits, and its own item (`<screen>/<node>#empty`), so the layout is unchanged and a click on it selects the widget.
 */
function emptyWrapperItems(s: ScreenDocument, boxes: readonly Placed[], style: FramedStyle): ItemSpec[] {
  if (style.wrappers === undefined || style.wrappers.length === 0) {
    return [];
  }
  const wrappers = new Set(style.wrappers);
  const nodes = contentOf(s.root);
  return boxes.flatMap((b): ItemSpec[] => {
    const node = typeof b.id === "string" ? nodes.get(b.id) : undefined;
    if (node === undefined || !node.empty || !wrappers.has(node.type)) {
      return [];
    }
    if (b.w >= EMPTY_WRAPPER_MIN && b.h >= EMPTY_WRAPPER_MIN) {
      return [];
    }
    // The outline is a mark of the canvas, not the widget's: it stays upright, where a turned wrapper is seen.
    const at = turnBounds(makeRect(b.x, b.y, b.x + b.w, b.y + b.h), b.turn);
    return [
      {
        kind: "rect",
        id: `${s.id}/${b.id}#empty`,
        x: s.x + at.l,
        y: s.y + at.t,
        w: Math.max(at.r - at.l, EMPTY_WRAPPER_MIN),
        h: Math.max(at.b - at.t, EMPTY_WRAPPER_MIN),
        radius: 4,
        stroke: { color: style.boxStroke, width: 1, dash: 4 },
        // Over the widget's own paint and its ancestors', so the outline is what a click finds there.
        z: b.paint === undefined ? 3 : PAINT_Z + b.paint.order + 0.5,
        ...(b.y >= style.frameHeight ? {} : { frame: frameId(s.id) }),
      },
    ];
  });
}

/**
 * A page's box that reaches into a corner of its device frame is clipped to the frame's rounded corners, as the
 * display cuts it (an app bar's or an image's full-bleed fill); the others keep the batched path.
 */
function inCorners(item: ItemSpec, f: { x: number; y: number; w: number; h: number; r: number }): ItemSpec {
  if (item.kind !== "rect" || item.frame === undefined || f.r <= 0) {
    return item;
  }
  const box = item.turn === undefined ? undefined : outlineOf(item, makeRect(0, 0, 0, 0));
  const left = (box?.l ?? item.x) < f.x + f.r;
  const right = (box?.r ?? item.x + item.w) > f.x + f.w - f.r;
  const top = (box?.t ?? item.y) < f.y + f.r;
  const bottom = (box?.b ?? item.y + item.h) > f.y + f.h - f.r;
  if (!((left || right) && (top || bottom))) {
    return item;
  }
  const clip: ClipSpec = { x: f.x, y: f.y, w: f.w, h: f.h, radii: [f.r, f.r, f.r, f.r] };
  return { ...item, clips: [clip, ...(item.clips ?? [])] };
}

/**
 * How a list's continuation past its edge fades: the share of the ghost region each band takes, nearest the edge first,
 * and how opaque the items are in it.
 */
const GHOST_BANDS: readonly { readonly share: number; readonly opacity: number }[] = [
  { share: 0.6, opacity: 0.45 },
  { share: 0.4, opacity: 0.18 },
];

interface Rect {
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

/**
 * The bands of a ghost region, the one touching the clip first: past its right or left edge (a list that runs across),
 * or below it (the fade at the foot of a list in a fixed height), each band fainter than the one before.
 */
function ghostBands(clip: Rect, ghost: Rect): { readonly opacity: number; readonly rect: Rect }[] {
  const side = ghost.y >= clip.y + clip.h - 0.5 ? "below" : ghost.x + ghost.w <= clip.x + 0.5 ? "left" : "right";
  let from = 0;
  return GHOST_BANDS.map((band) => {
    const along = side === "below" ? ghost.h : ghost.w;
    const size = along * band.share;
    const at = from;
    from += size;
    const rect =
      side === "below"
        ? { x: ghost.x, y: ghost.y + at, w: ghost.w, h: size }
        : side === "right"
          ? { x: ghost.x + at, y: ghost.y, w: size, h: ghost.h }
          : { x: ghost.x + ghost.w - at - size, y: ghost.y, w: size, h: ghost.h };
    return { opacity: band.opacity, rect };
  });
}

/**
 * The faded copies of a box's items past the edge of the list that clips it (its clip's `ghost`): the same items at
 * their real size, clipped to each band of the ghost region in turn, fainter further out. They belong to no frame, so
 * they are neither read out nor cut to the device's corners; a click on one is a click on its widget (`~`).
 */
function ghostItems(s: ScreenDocument, paint: NodePaint | undefined, made: readonly ItemSpec[]): ItemSpec[] {
  const at = paint?.clips.findIndex((c) => c.ghost !== undefined) ?? -1;
  const ghost = at < 0 ? undefined : paint?.clips[at]?.ghost;
  const clip = at < 0 ? undefined : paint?.clips[at];
  if (ghost === undefined || clip === undefined) {
    return [];
  }
  const list = turnIn(s, clip.turn);
  const bands = ghostBands(clip, ghost).map((b) => ({
    opacity: b.opacity,
    rect: { x: s.x + b.rect.x, y: s.y + b.rect.y, w: b.rect.w, h: b.rect.h, ...list },
  }));
  return made.flatMap((item) => {
    // An item clipped as its widget's paint says, one clip for each: the list's clip is at the same place. A text cut
    // at its own box has that clip after them.
    const kind = item.kind === "rect" || item.kind === "text";
    if (!kind || item.clips === undefined || item.clips.length < (paint?.clips.length ?? 0)) {
      return [];
    }
    const { frame: _frame, ...free } = item;
    // Only what reaches into the region is copied: the items wholly inside the list draw nothing there.
    const h = item.kind === "rect" ? item.h : textHeight(item);
    // The region is in the list's own upright coordinates: an item turned inside the list is looked at in those.
    const own = turnBounds(makeRect(item.x, item.y, item.x + item.w, item.y + h), item.turn);
    const box = turnBounds(own, list.turn === undefined ? undefined : undoTurn(list.turn));
    const reaches = (b: Rect) => box.l < b.x + b.w && box.r > b.x && box.t < b.y + b.h && box.b > b.y;
    return bands.flatMap((band, k): ItemSpec[] =>
      reaches(band.rect)
        ? [
            {
              ...free,
              id: `${item.id}~ghost${k}`,
              clips: (item.clips ?? []).map((c, i) => (i === at ? band.rect : c)),
              opacity: (item.opacity ?? 1) * band.opacity,
            },
          ]
        : [],
    );
  });
}

/** The paint a box's items are clipped by: its own, or for a part of a widget (`<id>#p…`), its widget's. */
function paintOfItems(b: Placed, paints: ReadonlyMap<string, NodePaint>): NodePaint | undefined {
  const cut = typeof b.id === "string" ? b.id.indexOf("#p") : -1;
  return b.paint ?? (cut < 0 ? undefined : paints.get(b.id.slice(0, cut)));
}

/** The scene items of one laid-out box of a screen. */
function boxItems(
  s: ScreenDocument,
  b: Placed,
  paints: ReadonlyMap<string, NodePaint>,
  style: FramedStyle,
  glyphs: IconGlyphs | undefined,
): ItemSpec[] {
  const part = style.paint === undefined ? undefined : textPartItem(s, b, paints, style);
  if (part !== undefined) {
    return [part];
  }
  if (b.paint !== undefined) {
    return paintedItems(s, b, b.paint, style, glyphs);
  }
  // On a painted screen a box no widget of the document owns — a part the scene built in a widget's place
  // (`Container`'s padding, a destination's icon) — is neither drawn nor selected; its widget draws it.
  if (style.paint !== undefined && (typeof b.id !== "string" || b.id.includes("#") || b.kind !== "text")) {
    return [];
  }
  const label = labelItem(s, b, style);
  return [boxItem(s, b, style), ...(label === null ? [] : [label])];
}

/** Lays `screens` out with `engine` and returns the ops that replace the scene with them. */
export function layoutScreens(
  screens: readonly ScreenDocument[],
  style: ScreenStyle,
  engine: ParagraphEngine,
): { ops: SceneOp[]; heights: ScreenHeight[] } {
  return new ScreenLayouts().replaceAll(screens, style, engine);
}

function layOut(s: ScreenDocument, style: ScreenStyle, engine: ParagraphEngine, glyphs?: IconGlyphs): Laid {
  try {
    return layOutContent(s, style, engine, glyphs);
  } catch {
    // A screen the layout cannot lay out keeps its frame and title; the others are drawn as ever.
    return { items: screenItems(s, [], { content: 0, frame: style.deviceHeight }, style, glyphs), height: 0 };
  }
}

/** A laid-out screen: its items, its content and frame heights and, live, its scroll views' extents. */
interface Laid {
  readonly items: ItemSpec[];
  readonly height: number;
  /** The height of its frame, when the layout gave one (ADR-0111). */
  readonly frameHeight?: number;
  readonly scrolls?: readonly { readonly node: string; readonly max: number }[];
  readonly overflowing?: readonly string[];
  readonly unbuilt?: readonly UnbuiltWidget[];
  readonly flexOverflows?: readonly FlexOverflow[];
}

/** A screen's height entry, with its scroll extents when it has any. */
function heightOf(id: string, laid: Laid): ScreenHeight {
  return {
    id,
    contentHeight: laid.height,
    ...(laid.frameHeight === undefined ? {} : { frameHeight: laid.frameHeight }),
    ...(laid.scrolls === undefined || laid.scrolls.length === 0 ? {} : { scrolls: laid.scrolls }),
    ...(laid.overflowing === undefined ? {} : { overflowing: laid.overflowing }),
    ...(laid.unbuilt === undefined ? {} : { unbuilt: laid.unbuilt }),
    ...(laid.flexOverflows === undefined ? {} : { flexOverflows: laid.flexOverflows }),
  };
}

function layOutContent(s: ScreenDocument, style: ScreenStyle, engine: ParagraphEngine, glyphs?: IconGlyphs): Laid {
  const { boxes, contentHeight, frameHeight, scrolls, overflowing, unbuilt, flexOverflows } = layoutScreen(s.root, {
    engine,
    theme: style.theme,
    title: s.title,
    deviceHeight: style.deviceHeight,
    ...(style.textScale === undefined ? {} : { textScale: style.textScale }),
    ...(style.textDirection === undefined ? {} : { textDirection: style.textDirection }),
    ...(style.locale === undefined ? {} : { locale: style.locale }),
    ...(style.paint === undefined ? {} : { paint: { ...style.paint, rtl: style.textDirection === TextDirection.rtl } }),
    ...(style.chrome === undefined ? {} : { viewPadding: viewPaddingOf(style.chrome) }),
    ...(style.live === true ? { live: true } : {}),
  });
  return {
    items: screenItems(s, boxes, { content: contentHeight, frame: frameHeight }, style, glyphs),
    height: contentHeight,
    frameHeight,
    ...(scrolls === undefined ? {} : { scrolls }),
    ...(overflowing === undefined ? {} : { overflowing }),
    ...(unbuilt === undefined ? {} : { unbuilt }),
    ...(flexOverflows === undefined ? {} : { flexOverflows }),
  };
}

/** The insets the device's system areas take from the page (`MediaQuery.padding`). */
function viewPaddingOf(chrome: DeviceChromeSpec): ViewPadding {
  return { top: chrome.top, right: chrome.right, bottom: chrome.bottom, left: chrome.left };
}

/** Two item specs draw the same: they are plain data from `screenItems`, so their JSON compares them. */
const sameItem = (a: ItemSpec, b: ItemSpec): boolean => JSON.stringify(a) === JSON.stringify(b);

/** Pushes removals of the items gone from `before` to `removals`, and adds and replacements to `changes`. */
function diffItems(
  before: ReadonlyMap<string, ItemSpec>,
  after: ReadonlyMap<string, ItemSpec>,
  removals: SceneOp[],
  changes: SceneOp[],
): void {
  for (const id of before.keys()) {
    if (!after.has(id)) {
      removals.push({ op: "remove", id });
    }
  }
  for (const item of after.values()) {
    const old = before.get(item.id);
    if (old === undefined) {
      changes.push({ op: "add", item });
    } else if (!sameItem(old, item)) {
      changes.push({ op: "replace", item });
    }
  }
}

/**
 * The laid-out screens the worker holds, by screen (STU-121): a full
 * replacement lays every screen out, an update lays out only the screens it
 * names and answers with the ops that turn their old items into the new ones —
 * unchanged items are not touched, so only the tiles under a change redraw.
 */
export class ScreenLayouts {
  private readonly byScreen = new Map<string, ReadonlyMap<string, ItemSpec>>();
  private readonly glyphs: IconGlyphs | undefined;

  constructor(icons?: IconNames) {
    this.glyphs = icons === undefined ? undefined : iconGlyphs(icons);
  }
  /** How many screens were laid out since construction; tests read it. */
  laidOut = 0;

  /** Lays every screen out; the ops clear the scene first. */
  replaceAll(
    screens: readonly ScreenDocument[],
    style: ScreenStyle,
    engine: ParagraphEngine,
  ): { ops: SceneOp[]; heights: ScreenHeight[] } {
    this.byScreen.clear();
    const ops: SceneOp[] = [{ op: "clear" }];
    const heights: ScreenHeight[] = [];
    for (const s of screens) {
      const laid = layOut(s, style, engine, this.glyphs);
      const { items } = laid;
      this.laidOut++;
      heights.push(heightOf(s.id, laid));
      this.byScreen.set(s.id, new Map(items.map((item) => [item.id, item])));
      for (const item of items) {
        ops.push({ op: "add", item });
      }
    }
    return { ops, heights };
  }

  /**
   * Lays out only `screens`, drops `removed` and translates the items of the screens that only `moved`; the ops change
   * only the items that differ.
   */
  update(
    screens: readonly ScreenDocument[],
    removed: readonly string[],
    style: ScreenStyle,
    engine: ParagraphEngine,
    moved: readonly ScreenMove[] = [],
  ): { ops: SceneOp[]; heights: ScreenHeight[] } {
    const ops: SceneOp[] = [];
    const heights: ScreenHeight[] = [];
    for (const id of removed) {
      for (const itemId of this.byScreen.get(id)?.keys() ?? []) {
        ops.push({ op: "remove", id: itemId });
      }
      this.byScreen.delete(id);
    }
    for (const m of moved) {
      const items = this.byScreen.get(m.id);
      if (items === undefined || (m.dx === 0 && m.dy === 0)) {
        continue;
      }
      const after = new Map<string, ItemSpec>();
      for (const [id, item] of items) {
        after.set(id, moveSpec(item, m.dx, m.dy));
        ops.push({ op: "move", id, dx: m.dx, dy: m.dy });
      }
      this.byScreen.set(m.id, after);
    }
    const changes: SceneOp[] = [];
    for (const s of screens) {
      const laid = layOut(s, style, engine, this.glyphs);
      const { items } = laid;
      this.laidOut++;
      heights.push(heightOf(s.id, laid));
      const after = new Map(items.map((item) => [item.id, item]));
      diffItems(this.byScreen.get(s.id) ?? new Map<string, ItemSpec>(), after, ops, changes);
      this.byScreen.set(s.id, after);
    }
    ops.push(...changes);
    return { ops, heights };
  }
}
