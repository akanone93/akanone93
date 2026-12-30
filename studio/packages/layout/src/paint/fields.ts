// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What Material 3's text fields paint (STU-005, STA-020), with the defaults of Flutter's `_InputDecoratorDefaultsM3`:
 * the container (an underline, a filled box with an indicator, or an outline), the label resting in the input line or
 * floating above it, the value or else the hint, the prefix and suffix, the helper or error text, and the decoration's
 * icons — each at the part the scene laid out for it (`<id>#input`, `#hint`, `#subtext`, `#prefixIcon` …). An error
 * text turns the indicator, the label and the suffix icon to `error`.
 */

import type { ColorRole } from "../material-color/scheme.ts";
import {
  type BoxPaint,
  elevationShadows,
  type IconPaint,
  type PaintTheme,
  type Rect,
  type Rgba,
  resolveColor,
  roleColor,
  withOpacity,
} from "./paint.ts";
import { M3_TYPE_SCALE, ownTextStyle, type ResolvedText, type TypeRole, typeScaleOf } from "./text-style.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const str = (v: unknown): string | undefined => (typeof v === "string" && v !== "" ? v : undefined);

/** A text a widget draws itself, at a place it chose: a field's label or hint, a segment's label. */
export interface PaintText {
  readonly text: string;
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly style: ResolvedText;
  readonly color: Rgba;
  /** Centred in its width (a segment's label), or at its end (a right-to-left title); at its start when absent. */
  readonly align?: "center" | "end";
  /** How many lines it may take, when its measure took more than one; one when absent. */
  readonly lines?: number;
  /** The box it is cut at, as the device cuts it, instead of ending in an ellipsis. */
  readonly cut?: Rect;
}

/** `style` at the text scale the text in `at` was measured at (A11Y-005); `style` itself where it was not scaled. */
export function atScale(style: ResolvedText, at: Rect | undefined): ResolvedText {
  return at?.textScale === undefined ? style : { ...style, size: style.size * at.textScale };
}

/** How a text laid out in `at` is drawn: `style` at its measure's text scale, on the lines a scaled one took. */
export function asMeasured(style: ResolvedText, at: Rect): Pick<PaintText, "style" | "lines"> {
  const scaled = atScale(style, at);
  const lines = at.textScale === undefined ? 1 : Math.round(at.h / (scaled.size * scaled.height));
  return { style: scaled, ...(lines > 1 ? { lines } : {}) };
}

/** An icon a widget draws itself, in a box of its own. */
export interface PlacedGlyph extends IconPaint {
  /** Drawn over the widget's children, as a foreground box is. */
  readonly foreground?: boolean;
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

/** What a part-drawing widget paints: its boxes, and the texts and icons it places itself. */
export interface PartsPaint {
  readonly boxes: readonly BoxPaint[];
  readonly texts: readonly PaintText[];
  readonly glyphs: readonly PlacedGlyph[];
}

/** A field's decoration and value as the canvas reads them: a `TextField`'s `decoration`, or a menu's own props. */
export interface FieldModel {
  readonly label?: string;
  readonly hint?: string;
  readonly helper?: string;
  readonly error?: string;
  readonly value?: string;
  readonly prefix?: string;
  readonly suffix?: string;
  readonly counter?: string;
  readonly filled: boolean;
  readonly border: "underline" | "outline" | "none";
  readonly icons: Readonly<Record<"prefixIcon" | "suffixIcon" | "icon", unknown>>;
  /** The field's own `style`, which its text and its hint are in. */
  readonly style?: unknown;
  readonly textAlign?: string;
  readonly minLines?: number;
  readonly maxLines?: number;
  /** `enabled: false`: drawn faded. */
  readonly disabled?: boolean;
}

/** The style of a field's input: `bodyLarge` with the field's own over it (`TextField.build`). */
export function inputStyleOf(model: FieldModel, theme: PaintTheme | undefined): ResolvedText {
  const large = typeScaleOf(theme).bodyLarge ?? M3_TYPE_SCALE.bodyLarge;
  return { ...large, italic: false, ...ownTextStyle(model.style, theme) };
}

/**
 * A `DropdownMenu`'s field as a text field's flat props: outlined, its hint, helper and error, and the label of the
 * entry its `initialSelection` names as the text (build log row 295). Its `label` widget is added by the caller.
 */
export function dropdownFieldProps(props: Obj): Obj {
  const entries = Array.isArray(props["dropdownMenuEntries"]) ? props["dropdownMenuEntries"].filter(isObj) : [];
  const chosen = props["initialSelection"];
  const selected =
    chosen === undefined ? undefined : entries.find((e) => JSON.stringify(e["value"]) === JSON.stringify(chosen));
  const copy = (name: string) => (typeof props[name] === "string" ? { [name]: props[name] } : {});
  return {
    border: "outline",
    ...copy("hintText"),
    ...copy("helperText"),
    ...copy("errorText"),
    ...(typeof selected?.["label"] === "string" ? { text: selected["label"] } : {}),
  };
}

/** The field model of a `TextField` or `TextFormField` node, or of a field-like composite's flat props. */
export function fieldModel(props: Obj): FieldModel {
  const d = isObj(props["decoration"]) ? props["decoration"] : props;
  const border = isObj(d["border"]) ? d["border"]["kind"] : d["border"];
  const pick = (name: string) => {
    const v = str(d[name]);
    return v === undefined ? {} : { [name]: v };
  };
  const count = (name: "minLines" | "maxLines") =>
    typeof props[name] === "number" && props[name] > 0 ? { [name]: props[name] } : {};
  const enabled = props["enabled"] ?? (d === props ? undefined : d["enabled"]);
  const typed = str(props["value"]) ?? str(props["text"]) ?? str(props["initialValue"]);
  const value = typed === undefined ? undefined : obscured(props, typed);
  return {
    ...rename(pick("labelText"), "label"),
    ...rename(pick("hintText"), "hint"),
    ...rename(pick("helperText"), "helper"),
    ...rename(pick("errorText"), "error"),
    ...rename(pick("prefixText"), "prefix"),
    ...rename(pick("suffixText"), "suffix"),
    ...counterOf(props, typed ?? ""),
    ...rename(pick("counterText"), "counter"),
    // `TextFormField.forceErrorText` is the error the field shows, over its decoration's.
    ...(str(props["forceErrorText"]) === undefined ? {} : { error: str(props["forceErrorText"]) as string }),
    ...(value === undefined ? {} : { value }),
    filled: d["filled"] === true,
    border: border === "outline" ? "outline" : border === "none" ? "none" : "underline",
    icons: { prefixIcon: d["prefixIcon"], suffixIcon: d["suffixIcon"], icon: d["icon"] },
    ...(isObj(props["style"]) ? { style: props["style"] } : {}),
    ...(str(props["textAlign"]) === undefined ? {} : { textAlign: str(props["textAlign"]) as string }),
    ...count("minLines"),
    ...count("maxLines"),
    ...(enabled === false ? { disabled: true } : {}),
  };
}

/** What an obscured field shows: its `obscuringCharacter` (a bullet) for each character typed. */
function obscured(props: Obj, typed: string): string {
  if (props["obscureText"] !== true) {
    return typed;
  }
  return (str(props["obscuringCharacter"]) ?? "\u2022").repeat([...typed].length);
}

/** The counter `maxLength` adds under a field: how many characters it holds of how many it takes. */
function counterOf(props: Obj, typed: string): { counter?: string } {
  const max = props["maxLength"];
  return typeof max === "number" && max > 0 ? { counter: `${[...typed].length}/${max}` } : {};
}

function rename(o: Obj, to: string): Obj {
  const v = Object.values(o)[0];
  return v === undefined ? {} : { [to]: v };
}

/** The decoration of a field, flattened as the scene's text field reads it, and the icon parts it lays out. */
export function fieldSceneProps(model: FieldModel): Obj {
  const set = (name: string, v: string | undefined) => (v === undefined ? {} : { [name]: v });
  return {
    ...set("labelText", model.label),
    ...set("hintText", model.hint),
    ...set("helperText", model.helper),
    ...set("errorText", model.error),
    ...set("prefixText", model.prefix),
    ...set("suffixText", model.suffix),
    ...set("counterText", model.counter),
    ...set("text", model.value),
    ...(model.filled ? { filled: true } : {}),
    ...(model.border === "outline" ? { border: "outline" } : {}),
    ...(model.minLines === undefined ? {} : { minLines: model.minLines }),
    ...(model.maxLines === undefined ? {} : { maxLines: model.maxLines }),
  };
}

/** Where a field's text and hint stand in their width: `end` at the right, whichever way the page reads. */
function alignOf(model: FieldModel, rtl: boolean): Pick<PaintText, "align"> {
  const at = model.textAlign ?? "start";
  if (at === "center") {
    return { align: "center" };
  }
  return at === "right" || ((at === "end") !== rtl && at !== "left") ? { align: "end" } : {};
}

/**
 * The field's container and texts. `rectOf` gives the rect of each part the scene laid out; `r` is the field's own
 * box (its decorator, then its helper line).
 */
export function fieldPaint(
  model: FieldModel,
  id: string,
  r: Rect,
  theme: PaintTheme,
  rectOf: (id: string) => Rect | undefined,
): PartsPaint {
  const part = (name: string) => rectOf(`${id}#${name}`);
  // `_InputDecoratorDefaultsM3`: a disabled field's texts, icons and line are the surface's text colour at 38%.
  const faded = withOpacity(roleColor(theme, "onSurface"), 0.38);
  const color = (role: ColorRole) => (model.disabled === true ? faded : roleColor(theme, role));
  const error = model.error !== undefined;
  const subtext = part("subtext");
  const box: Rect = subtext === undefined ? r : { ...r, h: Math.max(0, subtext.y - r.y - 4) };
  const scale = typeScaleOf(theme);
  const style = (role: TypeRole): ResolvedText => ({ ...(scale[role] ?? M3_TYPE_SCALE[role]), italic: false });
  const input = part("input");
  const texts: PaintText[] = [];
  const own = inputStyleOf(model, theme);
  const text = (t: string | undefined, at: Rect | undefined, role: TypeRole, c: Rgba) => {
    if (t !== undefined && at !== undefined) {
      const w = Math.max(at.w, r.x + r.w - at.x);
      // The texts beside the input are in its style, as the hint is.
      const base = role === "bodyLarge" ? own : style(role);
      texts.push({ text: t, x: at.x, y: at.y, w, style: atScale(base, at), color: c });
    }
  };
  const typed = (t: string | undefined, at: Rect | undefined, c: Rgba) => {
    if (t === undefined || at === undefined) {
      return;
    }
    const field = part("field") ?? { ...at, w: Math.max(at.w, r.x + r.w - at.x) };
    const drawn = atScale(own, at);
    const lines = Math.min(model.maxLines ?? 1, Math.round(at.h / (drawn.size * drawn.height)));
    const align = alignOf(model, theme.rtl === true);
    texts.push({
      text: t,
      x: field.x,
      y: at.y,
      w: field.w,
      style: drawn,
      color: c,
      ...align,
      ...(lines > 1 ? { lines } : {}),
    });
  };
  const ownColor = isObj(model.style) ? resolveColor(model.style["color"], theme) : undefined;
  typed(model.value, input, ownColor ?? color("onSurface"));
  if (model.value === undefined && model.label === undefined) {
    typed(model.hint, part("hint") ?? input, color("onSurfaceVariant"));
  }
  const boxes: BoxPaint[] = [...containerOf(model, box, theme, error)];
  // A floating label starts where the content does, before a prefix.
  const prefix = part("prefixText");
  const start = input === undefined ? undefined : { ...input, x: Math.min(input.x, prefix?.x ?? input.x) };
  const [large, small] = [atScale(style("bodyLarge"), input), atScale(style("bodySmall"), input)];
  const label = labelPaint(model, box, start, theme, error, large, small);
  texts.push(...label.texts);
  boxes.push(...label.boxes);
  text(model.prefix, part("prefixText"), "bodyLarge", color("onSurfaceVariant"));
  text(model.suffix, part("suffixText"), "bodyLarge", color("onSurfaceVariant"));
  text(
    model.error ?? model.helper,
    subtext,
    "bodySmall",
    error ? roleColor(theme, "error") : color("onSurfaceVariant"),
  );
  text(model.counter, part("counter"), "bodySmall", color("onSurfaceVariant"));
  return { boxes, texts, glyphs: glyphsOf(model, part, theme, error) };
}

/**
 * The field's label: resting in the input line in `bodyLarge` while the field is empty, else floating above it in
 * `bodySmall` — over the outline, which leaves a gap for it.
 */
function labelPaint(
  model: FieldModel,
  box: Rect,
  input: Rect | undefined,
  theme: PaintTheme,
  error: boolean,
  large: ResolvedText,
  small: ResolvedText,
): { texts: PaintText[]; boxes: BoxPaint[] } {
  if (model.label === undefined || input === undefined) {
    return { texts: [], boxes: [] };
  }
  const color =
    model.disabled === true
      ? withOpacity(roleColor(theme, "onSurface"), 0.38)
      : roleColor(theme, error ? "error" : "onSurfaceVariant");
  if (model.value === undefined) {
    return { texts: [{ text: model.label, x: input.x, y: input.y, w: box.w, style: large, color }], boxes: [] };
  }
  const outline = model.border === "outline";
  const y = outline ? box.y - (small.size * small.height) / 2 : box.y + 8;
  const gap = model.label.length * small.size * 0.6 + 8;
  return {
    texts: [{ text: model.label, x: input.x, y, w: box.w, style: small, color }],
    // Drawn over the outline (a painted box: corners of 0 keep it out of the batch drawn below).
    boxes: outline
      ? [{ x: input.x - 4, y: box.y - 1, w: gap, h: 2, radii: [0, 0, 0, 0], fill: roleColor(theme, "surface") }]
      : [],
  };
}

/** The colour of a field's line when it is not its own: faded on a disabled one, `error` on an error. */
function lineOf(model: FieldModel, theme: PaintTheme, error: boolean): Rgba | null {
  if (model.disabled === true) {
    return withOpacity(roleColor(theme, "onSurface"), model.border === "outline" ? 0.12 : 0.38);
  }
  return error ? roleColor(theme, "error") : null;
}

/**
 * The field's container: an underline, a filled box with its indicator, or an outline, in `error` on an error; faded
 * on a disabled field, its outline to 12% and its fill to 4%.
 */
function containerOf(model: FieldModel, box: Rect, theme: PaintTheme, error: boolean): BoxPaint[] {
  const fill =
    model.disabled === true
      ? withOpacity(roleColor(theme, "onSurface"), 0.04)
      : roleColor(theme, "surfaceContainerHighest");
  const line = lineOf(model, theme, error);
  if (model.border === "none") {
    return model.filled ? [{ ...box, fill }] : [];
  }
  if (model.border === "outline") {
    const side = { color: line ?? roleColor(theme, "outline"), width: 1 };
    return [{ ...box, radii: [4, 4, 4, 4], border: { kind: "all", side } }];
  }
  const bottom = { color: line ?? roleColor(theme, "onSurfaceVariant"), width: 1 };
  return [
    {
      ...box,
      ...(model.filled ? { fill, radii: [4, 4, 0, 0] as const } : {}),
      border: { kind: "sides", bottom },
    },
  ];
}

/** The colour of an icon in a field: faded on a disabled one, `error` for the suffix icon of an error. */
function iconColorOf(model: FieldModel, theme: PaintTheme, error: boolean): Rgba {
  return model.disabled === true
    ? withOpacity(roleColor(theme, "onSurface"), 0.38)
    : roleColor(theme, error ? "error" : "onSurfaceVariant");
}

/** The decoration's icons and a menu's arrow, in `onSurfaceVariant` (an error's suffix icon in `error`). */
function glyphsOf(
  model: FieldModel,
  part: (name: string) => Rect | undefined,
  theme: PaintTheme,
  error: boolean,
): PlacedGlyph[] {
  const out: PlacedGlyph[] = [];
  for (const name of ["prefixIcon", "suffixIcon", "icon", "arrow"] as const) {
    const at = part(name);
    const data = name === "arrow" ? { name: "arrow_drop_down" } : model.icons[name];
    if (at !== undefined && isObj(data) && typeof data["name"] === "string") {
      out.push({
        ...at,
        name: data["name"],
        set: data["set"] === "cupertino" ? "cupertino" : "material",
        size: Math.min(24, at.w, at.h),
        color: iconColorOf(model, theme, error && name === "suffixIcon"),
      });
    }
  }
  return out;
}

/**
 * Material 3's `SearchBar`: a 56 pixel pill in `surfaceContainerHigh` at elevation 6, a search icon at its start and
 * its value, or else its hint, in `bodyLarge` at the text scale the bar was laid out with.
 */
export function searchBarPaint(props: Obj, r: Rect, theme: PaintTheme): PartsPaint {
  const value = str(props["value"]);
  const shown = value ?? str(props["hintText"]);
  const large = atScale({ ...(typeScaleOf(theme).bodyLarge ?? M3_TYPE_SCALE.bodyLarge), italic: false }, r);
  const lineHeight = large.size * large.height;
  return {
    boxes: [
      {
        ...r,
        radii: [r.h / 2, r.h / 2, r.h / 2, r.h / 2],
        fill: roleColor(theme, "surfaceContainerHigh"),
        shadows: elevationShadows(6, roleColor(theme, "shadow")),
      },
    ],
    texts:
      shown === undefined
        ? []
        : [
            {
              text: shown,
              x: r.x + 56,
              y: r.y + (r.h - lineHeight) / 2,
              w: Math.max(0, r.w - 72),
              style: large,
              color: roleColor(theme, value === undefined ? "onSurfaceVariant" : "onSurface"),
            },
          ],
    glyphs: [
      {
        x: r.x + 16,
        y: r.y + (r.h - 24) / 2,
        w: 24,
        h: 24,
        name: "search",
        set: "material",
        size: 24,
        color: roleColor(theme, "onSurface"),
      },
    ],
  };
}

/** The widget types drawn as fields. */
export const fieldTypes: ReadonlySet<string> = new Set(["TextField", "TextFormField", "Autocomplete", "DropdownMenu"]);
