// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What the data and media components paint (STU-005, WGT-021, WGT-031): charts drawn from their (mock) data in the
 * scheme's colours — bars, lines, sparklines and pie wedges with a baseline and labels — and the previews of what only
 * the device shows: a map's tiles, a camera's viewfinder, a video's first frame, an audio player, a QR code, an
 * animation and a native slot, each with the glyph of what it stands for.
 */

import type { ColorRole } from "../material-color/scheme.ts";
import { atScale, type PaintText, type PartsPaint, type PlacedGlyph } from "./fields.ts";
import { assetOf } from "./media-source.ts";
import { type BoxPaint, type LinePaint, type PaintTheme, type Rect, type Rgba, roleColor } from "./paint.ts";
import { M3_TYPE_SCALE, type ResolvedText, typeScaleOf } from "./text-style.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** What a media painter returns: parts, and the line segments of a line chart. */
export interface MediaPaint extends PartsPaint {
  readonly lines: readonly LinePaint[];
}

/** `chartPalette` of the runtime: the colour of each series or slice, cycling. */
const SERIES: readonly ColorRole[] = [
  "primary",
  "tertiary",
  "secondary",
  "error",
  "primaryContainer",
  "onSurfaceVariant",
];
const seriesColor = (theme: PaintTheme, i: number): Rgba => roleColor(theme, SERIES[i % SERIES.length] as ColorRole);

const small = (theme: PaintTheme): ResolvedText => ({
  ...(typeScaleOf(theme).labelSmall ?? M3_TYPE_SCALE.labelSmall),
  italic: false,
});

const glyph = (at: Rect, name: string, size: number, color: Rgba): PlacedGlyph => ({
  x: at.x + (at.w - size) / 2,
  y: at.y + (at.h - size) / 2,
  w: size,
  h: size,
  name,
  set: "material",
  size,
  color,
});

const empty = (boxes: BoxPaint[] = [], glyphs: PlacedGlyph[] = [], texts: PaintText[] = []): MediaPaint => ({
  boxes,
  texts,
  glyphs,
  lines: [],
});

/** The values of each series of a chart, the longest first in length. */
function seriesOf(props: Obj): number[][] {
  const list = Array.isArray(props["series"]) ? props["series"] : [];
  return list.filter(isObj).map((s) => (Array.isArray(s["values"]) ? s["values"].map((v) => num(v) ?? 0) : []));
}

/**
 * The rect of a part of a component the layout names: a chart's `drawing`, its longest label at another text scale
 * (`axis`) and the dots of its key (`dot<i>`), a timeline's markers (`marker<i>`).
 */
export type PartRect = (name: string) => Rect | undefined;

/** A chart's plot in its drawing: above a row of labels, as high as the labels were measured at another text scale. */
function plotOf(props: Obj, r: Rect, axis: Rect | undefined): Rect {
  const under = axis?.textScale === undefined ? 20 : axis.h + 4;
  const bottom = Array.isArray(props["labels"]) ? under : 8;
  return { x: r.x + 8, y: r.y + 8, w: Math.max(0, r.w - 16), h: Math.max(0, r.h - 8 - bottom) };
}

/** The dots of a chart's key, each in its series' or slice's colour. */
function keyDots(count: number, theme: PaintTheme, part: PartRect): BoxPaint[] {
  return Array.from({ length: count }, (_, i) => part(`dot${i}`)).flatMap((at, i) =>
    at === undefined ? [] : [{ x: at.x, y: at.y, w: at.w, h: at.h, oval: true, fill: seriesColor(theme, i) }],
  );
}

/**
 * The labels under the plot, one for each value. At another text scale only every so many are drawn, as the runtime's
 * painter leaves out those that would run into each other, and none runs past the plot's end.
 */
function labelsOf(props: Obj, plot: Rect, count: number, theme: PaintTheme, axis: Rect | undefined): PaintText[] {
  const labels = Array.isArray(props["labels"]) ? props["labels"] : [];
  const step = count === 0 ? 0 : plot.w / count;
  const scaled = axis?.textScale !== undefined;
  const stride = scaled ? Math.max(1, Math.ceil((axis.w + 6) / Math.max(step, 1))) : 1;
  const last = scaled ? Math.max(plot.x, plot.x + plot.w - axis.w) : Number.POSITIVE_INFINITY;
  return labels.slice(0, count).flatMap((l, i): PaintText[] =>
    typeof l === "string" && i % stride === 0
      ? [
          {
            text: l,
            x: Math.min(plot.x + step * i, last),
            y: plot.y + plot.h + 4,
            w: step * stride,
            style: atScale(small(theme), axis),
            color: roleColor(theme, "onSurfaceVariant"),
          },
        ]
      : [],
  );
}

const baseline = (plot: Rect, theme: PaintTheme): BoxPaint => ({
  x: plot.x,
  y: plot.y + plot.h,
  w: plot.w,
  h: 1,
  fill: roleColor(theme, "outlineVariant"),
});

/** A bar chart: each value a bar in its series' colour, grouped by index, scaled to the largest value. */
function barChart(props: Obj, r: Rect, theme: PaintTheme, part: PartRect): MediaPaint {
  const series = seriesOf(props);
  const count = Math.max(0, ...series.map((s) => s.length));
  const max = Math.max(1e-9, ...series.flat());
  const axis = part("axis");
  const plot = plotOf(props, part("drawing") ?? r, axis);
  const group = count === 0 ? 0 : plot.w / count;
  const bar = series.length === 0 ? 0 : (group * 0.7) / series.length;
  const boxes: BoxPaint[] = [baseline(plot, theme)];
  series.forEach((values, s) => {
    values.forEach((v, i) => {
      const h = (Math.max(0, v) / max) * plot.h;
      const x = plot.x + group * i + group * 0.15 + bar * s;
      boxes.push({
        x,
        y: plot.y + plot.h - h,
        w: Math.max(1, bar - 2),
        h,
        radii: [4, 4, 0, 0],
        fill: seriesColor(theme, s),
      });
    });
  });
  if (series.length > 1) {
    boxes.push(...keyDots(series.length, theme, part));
  }
  return { boxes, texts: labelsOf(props, plot, count, theme, axis), glyphs: [], lines: [] };
}

/** A line chart or a sparkline: each series a 2 pixel line through its values, with a dot at each in a chart. */
function lineChart(
  values: number[][],
  props: Obj,
  r: Rect,
  theme: PaintTheme,
  dots: boolean,
  part: PartRect,
): MediaPaint {
  const count = Math.max(0, ...values.map((s) => s.length));
  const all = values.flat();
  const max = Math.max(...all, 1e-9);
  const min = Math.min(...all, 0);
  const axis = part("axis");
  const plot = dots ? plotOf(props, part("drawing") ?? r, axis) : { x: r.x + 2, y: r.y + 2, w: r.w - 4, h: r.h - 4 };
  const at = (v: number, i: number) => ({
    x: plot.x + (count <= 1 ? plot.w / 2 : (plot.w * i) / (count - 1)),
    y: plot.y + plot.h - ((v - min) / (max - min || 1)) * plot.h,
  });
  const lines: LinePaint[] = [];
  const boxes: BoxPaint[] = dots ? [baseline(plot, theme)] : [];
  values.forEach((s, k) => {
    const color = seriesColor(theme, k);
    s.forEach((v, i) => {
      const p = at(v, i);
      const next = s[i + 1];
      if (next !== undefined) {
        const q = at(next, i + 1);
        lines.push({ x1: p.x, y1: p.y, x2: q.x, y2: q.y, color, width: 2 });
      }
      if (dots) {
        boxes.push({ x: p.x - 3, y: p.y - 3, w: 6, h: 6, oval: true, fill: color });
      }
    });
  });
  if (values.length > 1) {
    boxes.push(...keyDots(values.length, theme, part));
  }
  return { boxes, texts: dots ? labelsOf(props, plot, count, theme, axis) : [], glyphs: [], lines };
}

/**
 * A pie chart, as the runtime's `PiePainter`: a wedge per slice in the series' colours, clockwise from 12 o'clock, 2
 * inside its box, with a line of the surface between them; a ring when there is nothing to show. Its key's dots.
 */
function pieChart(props: Obj, r: Rect, theme: PaintTheme, part: PartRect): MediaPaint {
  const slices = (Array.isArray(props["slices"]) ? props["slices"] : [])
    .filter(isObj)
    .map((s) => Math.max(0, num(s["value"]) ?? 0));
  const total = slices.reduce((a, b) => a + b, 0);
  const at = part("drawing") ?? r;
  const size = Math.max(0, Math.min(at.w, at.h) - 4);
  const box = { x: at.x + (at.w - size) / 2, y: at.y + (at.h - size) / 2, w: size, h: size, oval: true };
  const dots = keyDots(slices.length, theme, part);
  if (total <= 0) {
    const side = { color: roleColor(theme, "outlineVariant"), width: 2 };
    return empty([{ ...box, border: { kind: "all", side } }, ...dots]);
  }
  const [cx, cy] = [box.x + size / 2, box.y + size / 2];
  const lines: LinePaint[] = [];
  let start = -90;
  const boxes = slices.map((v, i): BoxPaint => {
    const sweep = (v / total) * 360;
    const wedge = { ...box, fill: seriesColor(theme, i), arc: { start, sweep } };
    const angle = (start * Math.PI) / 180;
    if (sweep > 0) {
      const [x2, y2] = [cx + (Math.cos(angle) * size) / 2, cy + (Math.sin(angle) * size) / 2];
      lines.push({ x1: cx, y1: cy, x2, y2, color: roleColor(theme, "surface"), width: 1.5 });
    }
    start += sweep;
    return wedge;
  });
  return { ...empty([...boxes, ...dots]), lines };
}

/** The fill, icon, its size and colour of a timeline's marker by its step's state (`buildStatusTimeline`). */
const MARKERS: Readonly<Record<string, readonly [ColorRole, string, number, ColorRole]>> = {
  done: ["primary", "check", 16, "onPrimary"],
  failed: ["error", "close", 16, "onError"],
  current: ["primary", "circle", 8, "onPrimary"],
};

/** A `StatusTimeline`'s markers, and the line from each to the next: in primary after a step that is done. */
function timeline(props: Obj, theme: PaintTheme, part: PartRect): MediaPaint {
  const steps = (Array.isArray(props["steps"]) ? props["steps"] : []).filter(isObj);
  const boxes: BoxPaint[] = [];
  const glyphs: PlacedGlyph[] = [];
  steps.forEach((step, i) => {
    const at = part(`marker${i}`);
    if (at === undefined) {
      return;
    }
    const [fill, icon, size, on] = MARKERS[String(step["state"])] ?? ["outlineVariant", undefined, 0, "onPrimary"];
    boxes.push({ x: at.x, y: at.y, w: at.w, h: at.h, oval: true, fill: roleColor(theme, fill) });
    if (icon !== undefined) {
      glyphs.push(glyph(at, icon, size, roleColor(theme, on)));
    }
    const next = part(`marker${i + 1}`);
    if (next !== undefined) {
      const y = at.y + at.h;
      const color = roleColor(theme, step["state"] === "done" ? "primary" : "outlineVariant");
      boxes.push({ x: at.x + at.w / 2 - 1, y, w: 2, h: Math.max(0, next.y - y), fill: color });
    }
  });
  return empty(boxes, glyphs);
}

/** A map's preview: its tiles' ground with a grid of streets, and a pin at its centre. */
function mapPreview(r: Rect, theme: PaintTheme): MediaPaint {
  const boxes: BoxPaint[] = [{ ...r, fill: roleColor(theme, "surfaceContainerHighest") }];
  const line = roleColor(theme, "outlineVariant");
  for (let x = r.x + 40; x < r.x + r.w; x += 56) {
    boxes.push({ x, y: r.y, w: 2, h: r.h, fill: line });
  }
  for (let y = r.y + 32; y < r.y + r.h; y += 48) {
    boxes.push({ x: r.x, y, w: r.w, h: 2, fill: line });
  }
  return empty(boxes, [glyph(r, "location_on", 36, roleColor(theme, "primary"))]);
}

/** A camera's preview: dark, with a viewfinder's four white corners and its hint. */
function scannerPreview(props: Obj, r: Rect, theme: PaintTheme): MediaPaint {
  const side = Math.min(r.w, r.h) * 0.6;
  const v = { x: r.x + (r.w - side) / 2, y: r.y + (r.h - side) / 2, w: side, h: side };
  const white = 0xffffffff;
  const arm = Math.max(12, side / 6);
  const corners: BoxPaint[] = [
    [v.x, v.y, arm, 3],
    [v.x, v.y, 3, arm],
    [v.x + v.w - arm, v.y, arm, 3],
    [v.x + v.w - 3, v.y, 3, arm],
    [v.x, v.y + v.h - 3, arm, 3],
    [v.x, v.y + v.h - arm, 3, arm],
    [v.x + v.w - arm, v.y + v.h - 3, arm, 3],
    [v.x + v.w - 3, v.y + v.h - arm, 3, arm],
  ].map(([x, y, w, h]) => ({ x: x as number, y: y as number, w: w as number, h: h as number, fill: white }));
  const hint = typeof props["overlayHint"] === "string" ? props["overlayHint"] : undefined;
  const body = { ...(typeScaleOf(theme).bodyMedium ?? M3_TYPE_SCALE.bodyMedium), italic: false };
  const texts: PaintText[] =
    hint === undefined ? [] : [{ text: hint, x: r.x + 16, y: v.y + v.h + 16, w: r.w - 32, style: body, color: white }];
  return empty([{ ...r, fill: 0x121212ff }, ...corners], [], texts);
}

/** The painters of the data and media components, by type; `part` is the rect of a part the layout named. */
export function mediaPaint(
  node: { type?: string; props?: Obj },
  r: Rect,
  theme: PaintTheme,
  part: PartRect = () => undefined,
): MediaPaint | undefined {
  const props = node.props ?? {};
  const onVariant = roleColor(theme, "onSurfaceVariant");
  switch (node.type) {
    case "BarChart":
      return barChart(props, r, theme, part);
    case "LineChart":
      return lineChart(seriesOf(props), props, r, theme, true, part);
    case "Sparkline":
      return lineChart(
        [Array.isArray(props["values"]) ? props["values"].map((v) => num(v) ?? 0) : []],
        props,
        r,
        theme,
        false,
        part,
      );
    case "PieChart":
      return pieChart(props, r, theme, part);
    case "StatusTimeline":
      return timeline(props, theme, part);
    case "MapView":
    case "OrderTrackerMap":
      return mapPreview(r, theme);
    case "QrScanner":
    case "BarcodeScanner":
    case "KycCameraCapture":
      return scannerPreview(props, r, theme);
    // An empty url plays nothing: the player shows its error state, as for an `asset:` key the plugin does not list
    // (AST-005).
    case "VideoPlayer":
      return empty(
        [{ ...r, fill: 0x000000ff }],
        [glyph(r, props["url"] === "" ? "error_outline" : "play_circle", Math.min(56, r.h / 2), 0xffffffff)],
      );
    case "AudioPlayer":
      return empty(
        [{ ...r, radii: [12, 12, 12, 12], fill: roleColor(theme, "surfaceContainerHighest") }],
        [
          glyph(
            { x: r.x + 8, y: r.y, w: 40, h: r.h },
            props["url"] === "" ? "error_outline" : "play_arrow",
            24,
            roleColor(theme, props["url"] === "" ? "error" : "primary"),
          ),
        ],
      );
    case "QrCodeView":
      return empty([{ ...r, fill: 0xffffffff }], [glyph(r, "qr_code_2", Math.min(r.w, r.h) * 0.9, 0x000000ff)]);
    case "LottieView":
    case "RiveView":
      return empty(
        [{ ...r, radii: [12, 12, 12, 12], fill: roleColor(theme, "surfaceContainerHighest") }],
        [glyph(r, "animation", 32, onVariant)],
      );
    case "NativeSlot":
      return empty(
        [
          {
            ...r,
            radii: [12, 12, 12, 12],
            border: { kind: "all", side: { color: roleColor(theme, "outline"), width: 1 } },
          },
        ],
        [glyph(r, "extension", 28, onVariant)],
      );
    case "ImageGallery": {
      const first = Array.isArray(props["images"]) ? props["images"][0] : undefined;
      const asset = assetOf(first);
      return empty([
        {
          ...r,
          radii: [12, 12, 12, 12],
          fill: roleColor(theme, "surfaceContainerHighest"),
          ...(asset === undefined ? {} : { image: { asset, fit: "cover" as const, alignX: 0, alignY: 0 } }),
        },
      ]);
    }
    default:
      return undefined;
  }
}
