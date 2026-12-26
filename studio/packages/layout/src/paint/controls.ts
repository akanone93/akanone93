// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What Material 3's controls paint (STU-005): buttons, icon buttons, floating action buttons, chips, checkboxes,
 * radios, switches, sliders and progress indicators, with the defaults of Flutter's `_*DefaultsM3` (colour roles,
 * shapes, elevation). A control with no action is disabled, as on the device, where Flutter disables a button whose
 * `onPressed` is null: its container takes `onSurface` at 12 % and its content at 38 %. The control's laid-out box is
 * its tap target; the visible control is centred in it.
 */

import type { ColorRole } from "../material-color/scheme.ts";
import { chipBoxes } from "./chips.ts";
import { fab, fabForeground, iconButton, iconButtonForeground } from "./icon-buttons.ts";
import {
  type BoxPaint,
  elevationShadows,
  type PaintTheme,
  type Radii,
  type Rect,
  type Rgba,
  resolveColor,
  roleColor,
  shapePaint,
} from "./paint.ts";
import { circularProgress, linearProgress } from "./progress.ts";
import { checkbox, radio, switchPaint } from "./selection.ts";
import { rangeSlider, slider } from "./sliders.ts";
import { previewedState, resolveState, STATE_LAYER_OPACITY, type WidgetStateName } from "./widget-state.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const num = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);

/** A node as the control painters read it: its type, props and the actions it handles. */
export interface ControlNode {
  readonly type?: string;
  readonly props?: Obj;
  readonly events?: unknown;
  readonly slots?: unknown;
  /** Editor-only marks; `state` is the interaction state Studio previews (PC-21). */
  readonly "x-studio"?: unknown;
}

/** The actions that enable each control; a control handling none of them is disabled. */
const ACTIONS: Readonly<Record<string, readonly string[]>> = {
  FilledButton: ["onPressed", "onLongPress"],
  FilledTonalButton: ["onPressed", "onLongPress"],
  ElevatedButton: ["onPressed", "onLongPress"],
  OutlinedButton: ["onPressed", "onLongPress"],
  TextButton: ["onPressed", "onLongPress"],
  IconButton: ["onPressed", "onLongPress"],
  FloatingActionButton: ["onPressed"],
  ActionChip: ["onPressed"],
  FilterChip: ["onSelected"],
  ChoiceChip: ["onSelected"],
  InputChip: ["onPressed", "onSelected", "onDeleted"],
  Checkbox: ["onChanged"],
  Radio: ["onChanged"],
  Switch: ["onChanged"],
  Slider: ["onChanged"],
  RangeSlider: ["onChanged"],
};

/** The buttons whose `enabled` prop disables them while it is false (build log row 396). */
export const ENABLED_BUTTONS: ReadonlySet<string> = new Set([
  "FilledButton",
  "FilledTonalButton",
  "ElevatedButton",
  "OutlinedButton",
  "TextButton",
  "IconButton",
  "FloatingActionButton",
  "CupertinoButton",
]);

/**
 * Whether a button's `enabled` prop is literally false: the runtime then passes it no callbacks (build log row 396).
 * A condition the canvas cannot work out leaves the button enabled, as its default is.
 */
export function enabledOff(node: ControlNode): boolean {
  const name = node.type === "InputChip" ? "isEnabled" : "enabled";
  const gated = node.type === "InputChip" || ENABLED_BUTTONS.has(node.type ?? "");
  return gated && isObj(node.props) && node.props[name] === false;
}

/** Whether `node` is a control with no action, or a button whose `enabled` is false: Flutter draws it disabled. */
export function disabledControl(node: ControlNode): boolean {
  if (previewedState(node as Obj) === "disabled" || enabledOff(node)) {
    return true;
  }
  const actions = ACTIONS[node.type ?? ""];
  if (actions === undefined) {
    return false;
  }
  const events = isObj(node.events) ? node.events : {};
  return !actions.some((a) => events[a] !== undefined && events[a] !== null);
}

/** `rgba` with alpha `a` (0–255). */
export const withAlpha = (rgba: Rgba, a: number): Rgba => ((rgba & 0xffffff00) | a) >>> 0;
const DISABLED_CONTAINER = 0x1f;
const DISABLED_CONTENT = 0x61;

/** A box of `w` by `h` centred in `r`, no larger than it. */
function centred(r: Rect, w: number, h: number): Rect {
  const cw = Math.min(w, r.w);
  const ch = Math.min(h, r.h);
  return { x: r.x + (r.w - cw) / 2, y: r.y + (r.h - ch) / 2, w: cw, h: ch };
}

const pill = (b: Rect): Radii => {
  const radius = b.h / 2;
  return [radius, radius, radius, radius];
};

/** The colour of the content (label and icon) of a control, by its state. */
export interface Foreground {
  readonly text?: Rgba;
  readonly icon?: Rgba;
  readonly iconSize?: number;
}

const BUTTON_CONTENT: Readonly<Record<string, ColorRole>> = {
  FilledButton: "onPrimary",
  FilledTonalButton: "onSecondaryContainer",
  ElevatedButton: "primary",
  OutlinedButton: "primary",
  TextButton: "primary",
};

/** Whether a chip is selected: a filter, choice or input chip's `selected`. */
const selectedChip = (node: ControlNode) => node.props?.["selected"] === true;

/**
 * The colours a control gives the texts and icons inside it (its `DefaultTextStyle` and `IconTheme` in Flutter), and
 * its icons' size; undefined when it gives none.
 */
export function controlForeground(node: ControlNode, theme: PaintTheme): Foreground | undefined {
  const type = node.type ?? "";
  const disabled = disabledControl(node);
  const role = (r: ColorRole) =>
    disabled ? withAlpha(roleColor(theme, "onSurface"), DISABLED_CONTENT) : roleColor(theme, r);
  const button = BUTTON_CONTENT[type];
  if (button !== undefined) {
    return styledForeground(node, theme, { text: role(button), icon: role(button), iconSize: 18 });
  }
  // A chip's `labelStyle.color` colours its label, whatever its state.
  const style = node.props?.["labelStyle"];
  const labelColor = isObj(style) ? resolveColor(style["color"], theme) : undefined;
  const labelled = (f: Foreground): Foreground => (labelColor === undefined ? f : { ...f, text: labelColor });
  switch (type) {
    case "IconButton":
    case "BackButton":
    case "CloseButton":
      return iconButtonForeground(node, theme);
    case "FloatingActionButton":
      return fabForeground(node, theme);
    case "ActionChip":
      return labelled({ text: role("onSurface"), icon: role("primary"), iconSize: 18 });
    case "Chip":
    case "FilterChip":
    case "ChoiceChip":
    case "InputChip": {
      const on = selectedChip(node) ? role("onSecondaryContainer") : role("onSurfaceVariant");
      return labelled({ text: on, icon: on, iconSize: 18 });
    }
    default:
      return undefined;
  }
}

/** The states a control is in on the canvas: disabled without an action, selected, and the one Studio previews. */
export function controlStates(node: ControlNode): ReadonlySet<WidgetStateName> {
  const states = new Set<WidgetStateName>();
  if (disabledControl(node)) {
    states.add("disabled");
  }
  if (node.props?.["selected"] === true || node.props?.["isSelected"] === true) {
    states.add("selected");
  }
  const shown = previewedState(node as Obj);
  if (shown !== undefined) {
    states.add(shown);
  }
  return states;
}

const styleOf = (node: ControlNode): Obj => (isObj(node.props?.["style"]) ? (node.props["style"] as Obj) : {});

/** A control's content colours with its `style`'s foreground and icon colours and icon size for its states. */
export function styledForeground(node: ControlNode, theme: PaintTheme, base: Foreground): Foreground {
  const style = styleOf(node);
  const states = controlStates(node);
  const fg = resolveColor(resolveState(style["foregroundColor"], states), theme);
  const icon = resolveColor(resolveState(style["iconColor"], states), theme) ?? fg;
  const size = num(resolveState(style["iconSize"], states));
  return {
    ...base,
    ...(fg === undefined ? {} : { text: fg }),
    ...(icon === undefined ? {} : { icon }),
    ...(size === undefined ? {} : { iconSize: size }),
  };
}

/**
 * A button's own look from its `style` (a `ButtonStyle`), over the defaults of its kind: background, outline, shape
 * and elevation for its states, and the state layer of a previewed pointer state — the overlay colour, else the
 * content colour, at the opacity Material 3 gives the state.
 */
export function styledButton(node: ControlNode, theme: PaintTheme, box: BoxPaint, painted: boolean): BoxPaint[] {
  const style = styleOf(node);
  if (Object.keys(style).length === 0 && previewedState(node as Obj) === undefined) {
    return painted ? [box] : [];
  }
  const states = controlStates(node);
  const fill = resolveColor(resolveState(style["backgroundColor"], states), theme);
  const shape = resolveState(style["shape"], states);
  const outline = shapePaint({ side: resolveState(style["side"], states) }, box, theme, pill(box)).border;
  const elevation = num(resolveState(style["elevation"], states));
  const own: BoxPaint = {
    ...box,
    ...(fill === undefined ? {} : { fill }),
    ...(shape === undefined ? {} : shapePaint(shape, box, theme, box.radii ?? pill(box))),
    ...(outline === undefined ? {} : { border: outline }),
    ...(elevation === undefined ? {} : { shadows: elevationShadows(elevation, roleColor(theme, "shadow")) }),
  };
  const layer = stateLayer(node, theme, own);
  return layer === undefined ? [own] : [own, layer];
}

/** The state layer over a control in the pointer state Studio previews, if any. */
function stateLayer(node: ControlNode, theme: PaintTheme, box: BoxPaint): BoxPaint | undefined {
  const shown = previewedState(node as Obj);
  const opacity = shown === undefined ? undefined : STATE_LAYER_OPACITY[shown];
  if (opacity === undefined) {
    return undefined;
  }
  const states = controlStates(node);
  const overlay = resolveColor(resolveState(styleOf(node)["overlayColor"], states), theme);
  const base = overlay ?? controlForeground(node, theme)?.text ?? roleColor(theme, "primary");
  const { fill: _fill, gradient: _gradient, shadows: _shadows, border: _border, ...shape } = box;
  return { ...shape, fill: withAlpha(base, Math.round(255 * opacity)) };
}

/** A Material 3 common button: a pill 40 high in its tap target, then its own `style`. */
function button(kind: string, node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  const b = centred(r, r.w, 40);
  const [box] = defaultButton(kind, node, b, theme);
  return styledButton(node, theme, box ?? { ...b, radii: pill(b) }, box !== undefined);
}

/** A common button's default look by its kind. */
function defaultButton(kind: string, node: ControlNode, b: Rect, theme: PaintTheme): BoxPaint[] {
  const shape = { ...b, radii: pill(b) };
  if (disabledControl(node)) {
    const off = withAlpha(roleColor(theme, "onSurface"), DISABLED_CONTAINER);
    if (kind === "OutlinedButton") {
      return [{ ...shape, border: { kind: "all", side: { color: off, width: 1 } } }];
    }
    return kind === "TextButton" ? [] : [{ ...shape, fill: off }];
  }
  switch (kind) {
    case "FilledButton":
      return [{ ...shape, fill: roleColor(theme, "primary") }];
    case "FilledTonalButton":
      return [{ ...shape, fill: roleColor(theme, "secondaryContainer") }];
    case "ElevatedButton":
      return [
        {
          ...shape,
          fill: roleColor(theme, "surfaceContainerLow"),
          shadows: elevationShadows(1, roleColor(theme, "shadow")),
        },
      ];
    case "OutlinedButton":
      return [{ ...shape, border: { kind: "all", side: { color: roleColor(theme, "outline"), width: 1 } } }];
    default:
      return [];
  }
}

/**
 * A badge in `error` (or its `backgroundColor`) at the top end of what it badges, where Flutter's `_Badge` puts it: a
 * 6 pixel dot, or with a label a pill 16 high offset by (4, 4) and lifted by half its height. The label's text is not
 * laid out yet; its pill is drawn at its smallest width. A badge without a child fills its own box.
 */
function badge(node: ControlNode, r: Rect, theme: PaintTheme): BoxPaint[] {
  if (node.props?.["isLabelVisible"] === false) {
    return [];
  }
  const label = isObj(node.slots) && node.slots["label"] !== undefined;
  const fill = resolveColor(node.props?.["backgroundColor"], theme) ?? roleColor(theme, "error");
  if (isObj(node.slots) && node.slots["child"] === undefined) {
    // A badge whose slots hold no child is the badge alone: its whole box is the pill (or the dot).
    return [{ ...r, ...(label ? { radii: pill(r) } : { oval: true }), fill }];
  }
  return [badgeOnChild(node.props ?? {}, r, theme, label, fill)];
}

/** `Badge.alignment` as physical fractions; `AlignmentDirectional.topEnd` by default. */
function badgeAlignment(value: unknown, rtl: boolean): { readonly x: number; readonly y: number } {
  if (!isObj(value)) {
    return { x: rtl ? -1 : 1, y: -1 };
  }
  const start = num(value["start"]) ?? 0;
  return { x: num(value["x"]) ?? (rtl ? -start : start), y: num(value["y"]) ?? 0 };
}

/**
 * `_RenderBadge`: the dot or pill at `alignment` of what it badges (`topEnd` by default), a pill moved by `offset`
 * (4 towards the end and 4 up by default) plus Flutter's 8 down, and lifted by half its height.
 */
function badgeOnChild(props: Obj, r: Rect, theme: PaintTheme, label: boolean, fill: Rgba): BoxPaint {
  const rtl = theme.rtl === true;
  const size = label ? (num(props["largeSize"]) ?? 16) : (num(props["smallSize"]) ?? 6);
  const { x: ax, y: ay } = badgeAlignment(props["alignment"], rtl);
  const offset = isObj(props["offset"]) ? props["offset"] : { dx: rtl ? -4 : 4, dy: -4 };
  const x = r.x + ((ax + 1) / 2) * (r.w - size) + (label ? (num(offset["dx"]) ?? 0) : 0);
  const moved = label ? (num(offset["dy"]) ?? 0) + 8 - size / 2 : 0;
  const box = { x, y: r.y + ((ay + 1) / 2) * r.h + moved, w: size, h: size };
  return { ...box, ...(label ? { radii: pill(box) } : { oval: true }), fill, foreground: true };
}

type ControlPainter = (node: ControlNode, r: Rect, theme: PaintTheme) => BoxPaint[];

/** The painters of the controls, by widget type. */
export const controlPainters: ReadonlyMap<string, ControlPainter> = new Map<string, ControlPainter>([
  ...Object.keys(BUTTON_CONTENT).map((k): [string, ControlPainter] => [k, (n, r, t) => button(k, n, r, t)]),
  ["IconButton", iconButton],
  // Icon buttons whose glyph is their own (#69): `buttonGlyph` gives the icon.
  ["CloseButton", iconButton],
  ["BackButton", iconButton],
  ["FloatingActionButton", fab],
  ["Chip", (n, r, t) => chipBoxes(n, r, t, 32)],
  ["ActionChip", (n, r, t) => chipBoxes(n, r, t, 32)],
  ["FilterChip", (n, r, t) => chipBoxes(n, r, t, 32)],
  ["ChoiceChip", (n, r, t) => chipBoxes(n, r, t, 32)],
  ["InputChip", (n, r, t) => chipBoxes(n, r, t, 32)],
  ["Checkbox", checkbox],
  ["Radio", radio],
  ["Switch", switchPaint],
  ["Slider", slider],
  ["RangeSlider", rangeSlider],
  ["LinearProgressIndicator", linearProgress],
  ["CircularProgressIndicator", circularProgress],
  ["Badge", badge],
]);

/** The glyphs of the icon buttons that bring their own (#69): Material's `close` and `arrow_back`. */
const BUTTON_GLYPHS: Readonly<Record<string, string>> = { CloseButton: "close", BackButton: "arrow_back" };

/** Menu buttons show Material's `more_vert` when they are given no `child` of their own. */
const MENU_BUTTONS: ReadonlySet<string> = new Set(["PopupMenuButton", "MenuAnchor"]);

function glyphName(node: ControlNode): string | undefined {
  const type = node.type ?? "";
  if (!MENU_BUTTONS.has(type)) {
    return BUTTON_GLYPHS[type];
  }
  return isObj(node.slots) && node.slots["child"] !== undefined ? undefined : "more_vert";
}

/** The glyph a `CloseButton` or `BackButton` draws, in an icon button's colour and size; undefined for any other. */
export function buttonGlyph(
  node: ControlNode,
  theme: PaintTheme,
): { name: string; color: Rgba; size: number } | undefined {
  const name = glyphName(node);
  if (name === undefined) {
    return undefined;
  }
  const { icon, iconSize } = iconButtonForeground(node, theme);
  return icon === undefined ? undefined : { name, color: icon, size: iconSize ?? 24 };
}
export { checkboxMark } from "./selection.ts";
