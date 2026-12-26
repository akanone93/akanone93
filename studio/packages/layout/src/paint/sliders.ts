// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What `Slider` and `RangeSlider` paint (STU-005), as Flutter's Material 3 sliders draw them
 * (`_SliderDefaultsM3Year2023`, `RoundedRectSliderTrackShape`): a 4 pixel track inset by the 24 pixel overlay radius
 * (by nothing when a `padding` is given), its active part 2 pixels taller, tick marks for `divisions`, and 20 pixel
 * thumbs centred on their value's place along the track. Right to left, the minimum is on the right.
 */

import { type ControlNode, disabledControl, withAlpha } from "./controls.ts";
import {
  type BoxPaint,
  deflate,
  edgeInsets,
  elevationShadows,
  type PaintTheme,
  type Rect,
  resolveColor,
  roleColor,
} from "./paint.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

const TRACK = 4;
const THUMB = 20;
const OVERLAY = 48;

/** The track's colours and box, and where a value lies along it. */
function frame(node: ControlNode, r: Rect, theme: PaintTheme) {
  const p = node.props ?? {};
  const off = disabledControl(node);
  const onSurface = roleColor(theme, "onSurface");
  const own = (name: string) => resolveColor(p[name], theme);
  const active = off ? withAlpha(onSurface, 0x61) : (own("activeColor") ?? roleColor(theme, "primary"));
  const inactive = off
    ? withAlpha(onSurface, 0x1f)
    : (own("inactiveColor") ?? roleColor(theme, "surfaceContainerHighest"));
  const min = num(p["min"]) ?? 0;
  const max = num(p["max"]) ?? 1;
  const divisions = num(p["divisions"]);
  const padded = p["padding"] !== undefined;
  const box = padded ? deflate(r, edgeInsets(p["padding"], theme.rtl === true)) : r;
  const inset = padded ? 0 : Math.max(OVERLAY, THUMB) / 2;
  const track = { x: box.x + inset, y: box.y + (box.h - TRACK) / 2, w: Math.max(0, box.w - 2 * inset), h: TRACK };
  /** A value's place from 0 to 1, on a division when the slider has them. */
  const fraction = (v: number) => {
    const t = max > min ? (Math.min(max, Math.max(min, v)) - min) / (max - min) : 0;
    return divisions !== undefined && divisions > 0 ? Math.round(t * divisions) / divisions : t;
  };
  const along = (t: number) => (theme.rtl === true ? 1 - t : t);
  const x = (t: number) => track.x + along(t) * track.w;
  return { p, off, active, inactive, min, max, divisions, track, fraction, along, x, theme };
}

type Frame = ReturnType<typeof frame>;

/** A part of the track from `left` to `right`, `grown` pixels taller, with round ends. */
function segment(f: Frame, left: number, right: number, fill: number, grown = 0): BoxPaint {
  const h = TRACK + grown;
  return {
    x: left,
    y: f.track.y - grown / 2,
    w: right - left,
    h,
    radii: [h / 2, h / 2, h / 2, h / 2],
    fill,
  };
}

/** The tick marks of a discrete slider, unless they would be closer than three of their widths. */
function ticks(f: Frame, isActive: (t: number) => boolean): BoxPaint[] {
  const { divisions, track, off, theme } = f;
  const room = track.w;
  if (divisions === undefined || divisions <= 0 || room / divisions < 3 * (TRACK / 2)) {
    return [];
  }
  const color = (on: boolean) => {
    if (off) {
      return withAlpha(roleColor(theme, "onSurface"), 0x61);
    }
    // `activeColor` colours the inactive ticks and `inactiveColor` the active ones.
    const own = resolveColor(f.p[on ? "inactiveColor" : "activeColor"], theme);
    return own ?? withAlpha(roleColor(theme, on ? "onPrimary" : "onSurfaceVariant"), 0x61);
  };
  return Array.from({ length: Math.floor(divisions) + 1 }, (_, i) => {
    const t = i / divisions;
    const cx = track.x + t * room;
    return {
      x: cx - 1,
      y: track.y + 1,
      w: 2,
      h: 2,
      oval: true,
      fill: color(isActive(f.theme.rtl === true ? 1 - t : t)),
    };
  });
}

function thumb(f: Frame, cx: number, name: "thumbColor" | "activeColor"): BoxPaint {
  const { theme, off } = f;
  const own = resolveColor(f.p[name], theme) ?? resolveColor(f.p["activeColor"], theme);
  const fill = off ? blendOnSurface(theme) : (own ?? roleColor(theme, "primary"));
  return {
    x: cx - THUMB / 2,
    y: f.track.y + TRACK / 2 - THUMB / 2,
    w: THUMB,
    h: THUMB,
    oval: true,
    fill,
    ...(off ? {} : { shadows: elevationShadows(1, roleColor(theme, "shadow")) }),
  };
}

/** A disabled thumb: `onSurface` at 38 % over `surface`, opaque. */
function blendOnSurface(theme: PaintTheme): number {
  const over = roleColor(theme, "onSurface");
  const under = roleColor(theme, "surface");
  const mix = (shift: number) =>
    Math.round(((over >>> shift) & 0xff) * (0x61 / 255) + ((under >>> shift) & 0xff) * (1 - 0x61 / 255));
  return ((mix(24) << 24) | (mix(16) << 16) | (mix(8) << 8) | 0xff) >>> 0;
}

/** A slider: inactive track, active track from the minimum to the value, its secondary track, ticks and thumb. */
export function slider(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const f = frame(node, r, theme);
  const value = f.fraction(num(f.p["value"]) ?? f.min);
  const at = f.x(value);
  const start = theme.rtl === true ? f.track.x + f.track.w : f.track.x;
  const out = [
    segment(f, f.track.x, f.track.x + f.track.w, f.inactive),
    segment(f, Math.min(start, at), Math.max(start, at), f.active, 2),
  ];
  const second = num(f.p["secondaryTrackValue"]);
  if (second !== undefined) {
    const end = f.track.x + f.along(f.fraction(second)) * f.track.w;
    if (theme.rtl === true ? end < at : end > at) {
      const color = f.off
        ? withAlpha(roleColor(theme, "onSurface"), 0x1f)
        : (resolveColor(f.p["secondaryActiveColor"], theme) ?? withAlpha(roleColor(theme, "primary"), 0x8a));
      out.push(segment(f, Math.min(at, end), Math.max(at, end), color));
    }
  }
  return [...out, ...ticks(f, (t) => t <= value), thumb(f, at, "thumbColor")];
}

/** A range slider: the track, the range between `values.start` and `values.end` over it, and a thumb at each end. */
export function rangeSlider(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const f = frame(node, r, theme);
  const values = isObj(f.p["values"]) ? f.p["values"] : {};
  const start = f.fraction(num(values["start"]) ?? f.min);
  const end = Math.max(start, f.fraction(num(values["end"]) ?? f.max));
  const [from, to] = [f.x(start), f.x(end)];
  return [
    segment(f, f.track.x, f.track.x + f.track.w, f.inactive),
    segment(f, Math.min(from, to), Math.max(from, to), f.active, 2),
    ...ticks(f, (t) => t >= start && t <= end),
    thumb(f, from, "activeColor"),
    thumb(f, to, "activeColor"),
  ];
}
