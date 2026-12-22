// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What the progress indicators paint (STU-005), as Flutter's default (2023) Material 3 indicators draw them: a linear
 * one its track in `secondaryContainer` and its value in primary, both with its `borderRadius`; a circular one an arc
 * of 4 pixels centred on the oval of its box (`strokeAlign`), over its `backgroundColor` when it has one. Without a
 * value they show one moment of their animation: 40 % of the line, a quarter of the ring.
 */

import type { ControlNode } from "./controls.ts";
import {
  type BoxPaint,
  borderRadius,
  deflate,
  edgeInsets,
  type PaintTheme,
  type Rect,
  resolveColor,
  roleColor,
} from "./paint.ts";

const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);
const clamp01 = (v: number) => Math.min(1, Math.max(0, v));

/** A linear progress indicator; right to left it fills from the right. */
export function linearProgress(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const p = node.props ?? {};
  const t = clamp01(num(p["value"]) ?? 0.4);
  const radii = borderRadius(p["borderRadius"]);
  const round = radii === undefined ? {} : { radii };
  const track = resolveColor(p["backgroundColor"], theme) ?? roleColor(theme, "secondaryContainer");
  const value = resolveColor(p["color"], theme) ?? roleColor(theme, "primary");
  const x = theme.rtl === true ? r.x + r.w * (1 - t) : r.x;
  return [
    { ...r, ...round, fill: track },
    { x, y: r.y, w: r.w * t, h: r.h, ...round, fill: value },
  ];
}

/** A circular progress indicator: its stroke's centre `strokeAlign` half widths outside its box's oval. */
export function circularProgress(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const p = node.props ?? {};
  const inner = p["padding"] === undefined ? r : deflate(r, edgeInsets(p["padding"], theme.rtl === true));
  const size = Math.min(inner.w, inner.h);
  const stroke = num(p["strokeWidth"]) ?? 4;
  const align = num(p["strokeAlign"]) ?? 0;
  const value = num(p["value"]);
  const sweep = value === undefined ? 90 : clamp01(value) * 360;
  const d = size + stroke * (align + 1);
  const box = { x: inner.x + (inner.w - d) / 2, y: inner.y + (inner.h - d) / 2, w: d, h: d, oval: true };
  const cap = p["strokeCap"] ?? (value === undefined ? "square" : "butt");
  const track = resolveColor(p["backgroundColor"], theme);
  return [
    ...(track === undefined ? [] : [{ ...box, fill: track, arc: { start: 0, sweep: 360, width: stroke } }]),
    {
      ...box,
      fill: resolveColor(p["color"], theme) ?? roleColor(theme, "primary"),
      arc: { start: -90, sweep, width: stroke, ...(cap === "round" || cap === "square" ? { cap } : {}) },
    },
  ];
}
