// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What the data and media components paint (STU-005, WGT-021, WGT-031): charts drawn from their (mock) data in the
 * scheme's colours — bars and lines with their axes, sparklines and pie wedges — and the previews of what only
 * the device shows: a map's tiles, a camera's viewfinder, a video's first frame, an audio player, a QR code, an
 * animation and a native slot, each with the glyph of what it stands for.
 */

import type { ColorRole } from "../material-color/scheme.ts";
import { chartAxis, chartLabels, chartNumber, chartSeries, labelPart, tickPart } from "./chart-axis.ts";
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

/**
 * The rect of a part of a component the layout names: a chart's `drawing`, the sizes of its axes' texts (`tick<i>`,
 * `label<i>`) and the dots of its key (`dot<i>`), a timeline's markers (`marker<i>`).
 */
export type PartRect = (name: string) => Rect | undefined;

/** The dots of a chart's key, each in its series' or slice's colour. */
function keyDots(count: number, theme: PaintTheme, part: PartRect): BoxPaint[] {
  return Array.from({ length: count }, (_, i) => part(`dot${i}`)).flatMap((at, i) =>
    at === undefined ? [] : [{ x: at.x, y: at.y, w: at.w, h: at.h, oval: true, fill: seriesColor(theme, i) }],
  );
}

/** A text of a chart's axes and the size the layout measured it at; about that size without a layout. */
interface AxisText {
  readonly text: string;
  readonly w: number;
  readonly h: number;
  readonly style: ResolvedText;
}

function axisText(text: string, at: Rect | undefined, theme: PaintTheme): AxisText {
  const style = atScale(small(theme), at);
  const { w, h } = at ?? { w: text.length * style.size * 0.6, h: style.size * style.height };
  return { text, w, h, style };
}

/** The plot of a chart: where a value and a position lie in it, and what its axes draw. */
interface Plot {
  readonly count: number;
  /** The width of a position: a bar chart's share of the plot, or from one point of a line to the next. */
  readonly slot: number;
  readonly xOf: (i: number) => number;
  readonly yOf: (v: number) => number;
  readonly grid: readonly BoxPaint[];
  readonly texts: readonly PaintText[];
}

/**
 * The axes of a chart, as the runtime's `CartesianPainter` draws them in either text direction: a line across the plot
 * at each tick of the value axis, its number left of the plot, and the labels centred under their positions, as many as
 * fit side by side. Undefined where the texts leave the plot no room.
 */
function plotOf(
  props: Obj,
  series: number[][],
  bars: boolean,
  r: Rect,
  theme: PaintTheme,
  part: PartRect,
): Plot | undefined {
  const at = part("drawing") ?? r;
  const axis = chartAxis(series);
  const numbers = axis.ticks.map((t, i) => axisText(chartNumber(t, theme.locale), part(tickPart(i)), theme));
  const labels = chartLabels(props).map((l, i) => axisText(l, part(labelPart(i)), theme));
  const widest = (texts: readonly AxisText[]) => texts.reduce((m, t) => Math.max(m, t.w), 0);
  const count = series.reduce((m, s) => Math.max(m, s.length), labels.length);
  const left = at.x + widest(numbers) + 6;
  const top = at.y + (numbers[0]?.h ?? 8) / 2 + 2;
  const width = at.x + at.w - 8 - left;
  const under = labels.length === 0 ? 6 : labels.reduce((m, t) => Math.max(m, t.h), 0) + 8;
  const bottom = at.y + at.h - under;
  if (width <= 0 || bottom <= top) {
    return undefined;
  }
  const slot = count <= 1 ? width : width / (bars ? count : count - 1);
  const xOf = (i: number) => left + (bars ? slot * (i + 0.5) : count <= 1 ? width / 2 : slot * i);
  const yOf = (v: number) => bottom - ((v - axis.min) / (axis.max - axis.min)) * (bottom - top);
  const stride = Math.max(1, Math.ceil((widest(labels) + 6) / Math.max(slot, 1)));
  const color = roleColor(theme, "onSurfaceVariant");
  const placed = ({ text, w, style }: AxisText, x: number, y: number): PaintText => ({ text, x, y, w, style, color });
  return {
    count,
    slot,
    xOf,
    yOf,
    grid: axis.ticks.map((t) => ({
      x: left,
      y: yOf(t) - 0.5,
      w: width,
      h: 1,
      fill: roleColor(theme, "outlineVariant"),
    })),
    texts: [
      ...numbers.map((n, i) => placed(n, left - 6 - n.w, yOf(axis.ticks[i] ?? 0) - n.h / 2)),
      ...labels.flatMap((l, i) => {
        const x = Math.min(Math.max(xOf(i) - l.w / 2, at.x), Math.max(at.x, at.x + at.w - l.w));
        return i % stride === 0 && l.text !== "" ? [placed(l, x, bottom + 4)] : [];
      }),
    ],
  };
}

/** A bar chart: each value a bar in its series' colour, side by side by index, from the zero line. */
function barChart(props: Obj, r: Rect, theme: PaintTheme, part: PartRect): MediaPaint {
  const series = chartSeries(props);
  const key = series.length > 1 ? keyDots(series.length, theme, part) : [];
  const plot = plotOf(props, series, true, r, theme, part);
  if (plot === undefined) {
    return empty(key);
  }
  const { slot, xOf, yOf } = plot;
  const w = (slot * 0.8) / series.length;
  const bars = series.flatMap((values, s) =>
    values.map((v, i): BoxPaint => {
      const y = Math.min(yOf(v), yOf(0));
      const h = Math.abs(yOf(v) - yOf(0));
      return { x: xOf(i) - slot * 0.4 + w * s, y, w, h, fill: seriesColor(theme, s) };
    }),
  );
  return empty([...plot.grid, ...bars, ...key], [], [...plot.texts]);
}

/** The points of `values` joined by a line 2 wide. */
function joined(points: readonly { readonly x: number; readonly y: number }[], color: Rgba): LinePaint[] {
  return points.slice(1).map((q, i) => {
    const p = points[i] ?? q;
    return { x1: p.x, y1: p.y, x2: q.x, y2: q.y, color, width: 2 };
  });
}

/** A line chart: each series a line through its values, with a dot at each. */
function lineChart(props: Obj, r: Rect, theme: PaintTheme, part: PartRect): MediaPaint {
  const series = chartSeries(props);
  const key = series.length > 1 ? keyDots(series.length, theme, part) : [];
  const plot = plotOf(props, series, false, r, theme, part);
  if (plot === undefined) {
    return empty(key);
  }
  const points = series.map((values) => values.map((v, i) => ({ x: plot.xOf(i), y: plot.yOf(v) })));
  const dots = points.flatMap((of, s) =>
    of.map(({ x, y }): BoxPaint => ({ x: x - 3, y: y - 3, w: 6, h: 6, oval: true, fill: seriesColor(theme, s) })),
  );
  return {
    ...empty([...plot.grid, ...dots, ...key], [], [...plot.texts]),
    lines: points.flatMap((of, s) => joined(of, seriesColor(theme, s))),
  };
}

/** The space a sparkline keeps to its box on every side, and the radius of the dot at its last value. */
const SPARK_PAD = 3;

/**
 * A sparkline, as the runtime's `SparklinePainter`: a line through its values from the lowest at the foot to the highest
 * at the top, flat in the middle when they are equal, and a dot at the last.
 */
function sparkline(props: Obj, r: Rect, theme: PaintTheme): MediaPaint {
  const values = Array.isArray(props["values"]) ? props["values"].map((v) => num(v) ?? 0) : [];
  const low = Math.min(...values);
  const span = Math.max(...values) - low;
  const [w, h] = [r.w - 2 * SPARK_PAD, r.h - 2 * SPARK_PAD];
  const points = values.map((v, i) => ({
    x: r.x + (values.length === 1 ? r.w / 2 : SPARK_PAD + (w * i) / (values.length - 1)),
    y: r.y + (span === 0 ? r.h / 2 : SPARK_PAD + h * (1 - (v - low) / span)),
  }));
  const color = seriesColor(theme, 0);
  const dots = points.slice(-1).map(({ x, y }): BoxPaint => {
    const size = 2 * SPARK_PAD;
    return { x: x - SPARK_PAD, y: y - SPARK_PAD, w: size, h: size, oval: true, fill: color };
  });
  return { ...empty(dots), lines: joined(points, color) };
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
      return lineChart(props, r, theme, part);
    case "Sparkline":
      return sparkline(props, r, theme);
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
