// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What Material 3's selection controls paint (STU-005): `Checkbox`, `Radio` and `Switch`, with the precedence of
 * Flutter's own `build`: the widget's colour for the state (a `WidgetState…` value), else its plain colour, else the
 * `_*DefaultsM3` role. A list tile draws the same control through these painters.
 */

import { type ControlNode, controlStates, withAlpha } from "./controls.ts";
import {
  type BoxPaint,
  borderSide,
  type ImagePaint,
  type PaintTheme,
  type Rect,
  type Rgba,
  resolveColor,
  roleColor,
  type SidePaint,
  shapePaint,
} from "./paint.ts";
import { resolveState, type WidgetStateName } from "./widget-state.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

type States = ReadonlySet<WidgetStateName>;

/** The alphas Flutter's `withOpacity` gives 0.12 and 0.38. */
const CONTAINER = 0x1f;
const CONTENT = 0x61;

/** A colour prop for `states`: a plain colour or a `WidgetState…` colour. */
const stateColor = (value: unknown, states: States, theme: PaintTheme): Rgba | undefined =>
  resolveColor(resolveState(value, states), theme);

/** A control's states with `selected` set as asked, and `error` when its `isError` is true. */
function statesOf(node: ControlNode, selected: boolean): States {
  const states = new Set(controlStates(node));
  states.delete("selected");
  if (selected) {
    states.add("selected");
  }
  if (node.props?.["isError"] === true) {
    states.add("error");
  }
  if (node.props?.["enabled"] === false) {
    states.add("disabled");
  }
  return states;
}

const touched = (states: States): boolean => states.has("pressed") || states.has("hovered") || states.has("focused");

const visible = (c: Rgba): boolean => (c & 0xff) !== 0;

/** `over` composited on the opaque `under`, as `Color.alphaBlend`. */
function blend(over: Rgba, under: Rgba): Rgba {
  const a = (over & 0xff) / 255;
  const mix = (shift: number) =>
    Math.round(((over >>> shift) & 0xff) * a + ((under >>> shift) & 0xff) * (1 - a)) & 0xff;
  return ((mix(24) << 24) | (mix(16) << 16) | (mix(8) << 8) | 0xff) >>> 0;
}

function centred(r: Rect, w: number, h: number): Rect {
  return { x: r.x + (r.w - w) / 2, y: r.y + (r.h - h) / 2, w, h };
}

/** A checkbox's value: unset is `null`, which a tristate box draws as its dash. */
function checkboxValue(node: ControlNode): boolean | null {
  const value = node.props?.["value"];
  if (value === true) {
    return true;
  }
  return (value ?? null) === null && node.props?.["tristate"] === true ? null : false;
}

/** A checkbox's fill: its `fillColor` for the state, else `activeColor` when checked, else Material's. */
function checkboxFill(node: ControlNode, states: States, theme: PaintTheme): Rgba {
  const p = node.props ?? {};
  const on = states.has("selected");
  const disabled = states.has("disabled");
  let fallback: Rgba = 0;
  if (on) {
    fallback = disabled
      ? withAlpha(roleColor(theme, "onSurface"), CONTENT)
      : roleColor(theme, states.has("error") ? "error" : "primary");
  }
  const active = disabled || !on ? undefined : resolveColor(p["activeColor"], theme);
  return stateColor(p["fillColor"], states, theme) ?? active ?? fallback;
}

/** A checkbox: an 18 pixel square (corners of 2, or its `shape`), outlined off, filled on; its check is an icon. */
export function checkbox(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const p = node.props ?? {};
  const on = checkboxValue(node) !== false;
  const states = statesOf(node, on);
  const fill = checkboxFill(node, states, theme);
  // A plain `side` is the outline of an unchecked box only.
  const own = on ? undefined : p["side"];
  const side = isObj(own) ? borderSide(own, theme) : defaultSide(states, theme);
  const square = centred(r, 18, 18);
  const corners = { radii: [2, 2, 2, 2] as const };
  const shape = isObj(p["shape"])
    ? shapePaint({ ...p["shape"], side: undefined }, square, theme, corners.radii)
    : corners;
  return [
    {
      ...square,
      ...shape,
      ...(visible(fill) ? { fill } : {}),
      ...(side === undefined || !visible(side.color) ? {} : { border: { kind: "all" as const, side } }),
    },
  ];
}

/** `_CheckboxDefaultsM3.side`. */
function defaultSide(states: States, theme: PaintTheme): SidePaint | undefined {
  const of = (color: Rgba): SidePaint => ({ color, width: 2 });
  const on = states.has("selected");
  if (states.has("disabled")) {
    return on ? undefined : of(withAlpha(roleColor(theme, "onSurface"), CONTENT));
  }
  if (on) {
    return undefined;
  }
  if (states.has("error")) {
    return of(roleColor(theme, "error"));
  }
  const active = states.has("pressed") || states.has("hovered") || states.has("focused");
  return of(roleColor(theme, active ? "onSurface" : "onSurfaceVariant"));
}

/** The check a checked checkbox draws over its box, as an icon (`check`, or `remove` for a tristate's null). */
export function checkboxMark(node: ControlNode, theme: PaintTheme): { name: string; color: Rgba } | undefined {
  const value = node.type === "Checkbox" ? checkboxValue(node) : false;
  if (value === false) {
    return undefined;
  }
  const states = statesOf(node, true);
  let color = roleColor(theme, states.has("error") ? "onError" : "onPrimary");
  if (states.has("disabled")) {
    color = roleColor(theme, "surface");
  }
  return { name: value === true ? "check" : "remove", color: resolveColor(node.props?.["checkColor"], theme) ?? color };
}

/** Whether a radio's value is its group's. */
export function radioOn(node: ControlNode): boolean {
  const p = node.props ?? {};
  return p["value"] !== undefined && JSON.stringify(p["value"]) === JSON.stringify(p["groupValue"]);
}

/** A radio's ring and dot colour: its `fillColor` for the state, else `activeColor` when selected, else Material's. */
function radioFill(node: ControlNode, states: States, theme: PaintTheme): Rgba {
  const p = node.props ?? {};
  const on = states.has("selected");
  const disabled = states.has("disabled");
  let fallback = roleColor(theme, on ? "primary" : "onSurfaceVariant");
  if (disabled) {
    fallback = withAlpha(roleColor(theme, "onSurface"), CONTENT);
  } else if (!on && touched(states)) {
    fallback = roleColor(theme, "onSurface");
  }
  const active = disabled || !on ? undefined : resolveColor(p["activeColor"], theme);
  return stateColor(p["fillColor"], states, theme) ?? active ?? fallback;
}

/**
 * A radio as Flutter paints it: its `backgroundColor` in a circle of radius 8, a 2 pixel side centred on that circle
 * (its `side`, else the fill colour), and when selected a dot of its `innerRadius`, 4.5.
 */
export function radio(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const p = node.props ?? {};
  const on = radioOn(node);
  const states = statesOf(node, on);
  const color = radioFill(node, states, theme);
  const background = stateColor(p["backgroundColor"], states, theme);
  const side = isObj(p["side"]) ? borderSide(p["side"], theme) : { color, width: 2 };
  const ring = { ...centred(r, 16 + (side?.width ?? 0), 16 + (side?.width ?? 0)), oval: true };
  const inner = num(resolveState(p["innerRadius"], states)) ?? 4.5;
  return [
    ...(background === undefined || !visible(background)
      ? []
      : [{ ...centred(r, 16, 16), oval: true, fill: background }]),
    { ...ring, ...(side === undefined ? {} : { border: { kind: "all" as const, side } }) },
    ...(on ? [{ ...centred(r, 2 * inner, 2 * inner), oval: true, fill: color }] : []),
  ];
}

/** `_SwitchDefaultsM3`: the thumb, track and outline of a switch nothing colours. */
function switchDefaults(states: States, theme: PaintTheme) {
  const on = states.has("selected");
  const onSurface = roleColor(theme, "onSurface");
  if (states.has("disabled")) {
    return {
      thumb: on ? roleColor(theme, "surface") : withAlpha(onSurface, CONTENT),
      track: withAlpha(on ? onSurface : roleColor(theme, "surfaceContainerHighest"), CONTAINER),
      outline: on ? undefined : withAlpha(onSurface, CONTAINER),
    };
  }
  const off = touched(states) ? "onSurfaceVariant" : "outline";
  const thumb = on ? (touched(states) ? "primaryContainer" : "onPrimary") : off;
  return {
    thumb: roleColor(theme, thumb),
    track: roleColor(theme, on ? "primary" : "surfaceContainerHighest"),
    outline: on ? undefined : roleColor(theme, "outline"),
  };
}

/** The colours of a switch for its states, in `_SwitchPainter`'s precedence. */
function switchColors(node: ControlNode, theme: PaintTheme) {
  const p = node.props ?? {};
  const on = p["value"] === true;
  const states = statesOf(node, on);
  const fallback = switchDefaults(states, theme);
  // A disabled switch ignores `activeThumbColor` and takes `inactiveThumbColor` in both positions.
  const thumbName = on && !states.has("disabled") ? "activeThumbColor" : "inactiveThumbColor";
  const plainThumb = resolveColor(p[thumbName], theme);
  const plainTrack = resolveColor(p[on ? "activeTrackColor" : "inactiveTrackColor"], theme);
  // An active thumb colour tints the active track at half alpha.
  const tint = on && plainThumb !== undefined ? withAlpha(plainThumb, 0x80) : undefined;
  return {
    on,
    thumb: stateColor(p["thumbColor"], states, theme) ?? plainThumb ?? fallback.thumb,
    track: stateColor(p["trackColor"], states, theme) ?? plainTrack ?? tint ?? fallback.track,
    outline: stateColor(p["trackOutlineColor"], states, theme) ?? fallback.outline,
    outlineWidth: num(resolveState(p["trackOutlineWidth"], states)) ?? 2,
  };
}

/** A thumb's picture, covering it. */
export function thumbImage(source: unknown): ImagePaint | undefined {
  if (!isObj(source)) {
    return undefined;
  }
  const asset = isObj(source["asset"]) ? source["asset"]["$asset"] : source["asset"];
  const from =
    typeof asset === "string" ? { asset } : typeof source["url"] === "string" ? { url: source["url"] } : null;
  return from === null ? undefined : { ...from, fit: "cover", alignX: 0, alignY: 0 };
}

/**
 * A switch: a 52 by 32 track with its outline centred 1 pixel inside it, a 24 pixel thumb at the end when on, a 16
 * pixel one at the start when off (24 with a thumb image).
 */
export function switchPaint(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const c = switchColors(node, theme);
  const track = centred(r, 52, 32);
  const source = node.props?.[c.on ? "activeThumbImage" : "inactiveThumbImage"];
  const image = thumbImage(source);
  const size = c.on || node.props?.["inactiveThumbImage"] !== undefined ? 24 : 16;
  const rtl = theme.rtl === true;
  const cx = c.on !== rtl ? track.x + track.w - 16 : track.x + 16;
  const thumb = { x: cx - size / 2, y: track.y + (track.h - size) / 2, w: size, h: size, oval: true };
  const inset = 1 - c.outlineWidth / 2;
  const outline =
    c.outline === undefined || !visible(c.outline) || c.outlineWidth <= 0
      ? undefined
      : {
          x: track.x + inset,
          y: track.y + inset,
          w: track.w - 2 * inset,
          h: track.h - 2 * inset,
          radii: [16, 16, 16, 16] as const,
          border: { kind: "all" as const, side: { color: c.outline, width: c.outlineWidth } },
        };
  return [
    { ...track, radii: [16, 16, 16, 16], fill: c.track },
    ...(outline === undefined ? [] : [outline]),
    { ...thumb, fill: blend(c.thumb, roleColor(theme, "surface")), ...(image === undefined ? {} : { image }) },
  ];
}
