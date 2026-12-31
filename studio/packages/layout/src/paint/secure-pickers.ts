// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Likenesses of three Layer 2 components that drew as grey boxes (build log #127), as their packages build them on a
 * device: `SecurePinPad` (`plux_flutter`'s secure widgets) and `CurrencyPicker` and `CountryPicker`
 * (`plux_components`). The scene lays each out at the device's size; this draws its parts, at another text scale where
 * and as large as the scene laid them out (`scaled-parts.ts`).
 */

import { secretLengths } from "../widgets/scaled-parts.ts";
import { asMeasured, atScale, type PaintText, type PartsPaint, type PlacedGlyph } from "./fields.ts";
import { type BoxPaint, type PaintTheme, type Rect, type Rgba, roleColor } from "./paint.ts";
import { M3_TYPE_SCALE, type ResolvedText, type TypeRole, typeScaleOf } from "./text-style.ts";

type Obj = Record<string, unknown>;
/** The rect of a part the scene laid out (`key`, `name0`), by name. */
type PartOf = (name: string) => Rect | undefined;

const styleOf = (theme: PaintTheme, role: TypeRole): ResolvedText => ({
  ...(typeScaleOf(theme)[role] ?? M3_TYPE_SCALE[role]),
  italic: false,
});

/** A box `x` from the start of `r`, `w` wide, at its mirror image in a right-to-left screen. */
function fromStart(r: Rect, x: number, w: number, rtl: boolean): number {
  return rtl ? r.x + r.w - x - w : r.x + x;
}

/** The pin pad's dot cell, the dot inside it, the gap under the dots and a key, as the runtime builds them. */
const CELL = 26;
const DOT = 14;
const GAP = 16;
const KEY_W = 80;
const KEY_H = 60;
/** The keys row by row; "" is the blank cell left of 0, and the last is delete. */
const KEYS = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "", "0", "⌫"];

/**
 * `SecurePinPad`: `length` empty rings of 14 pixels in `onSurface`, each in a 26-pixel cell, centred; 16 below them
 * four rows of three 80 by 60 keys with their digits in `headlineSmall`, the last row a blank, 0 and delete. The
 * canvas draws the digits in order; a pad with `randomizeLayout` shuffles them on the device only. A right-to-left
 * screen lays each row from the right, as a `Row` does. The digits, and delete, which is a character on the device,
 * follow the text scale the keys were laid out with (`#key`); the keys do not, so a line higher than one starts at its
 * top.
 */
export function securePinPadPaint(props: Obj, r: Rect, theme: PaintTheme, part?: PartOf): PartsPaint {
  const length = Math.min(12, Math.max(0, Math.trunc(typeof props["length"] === "number" ? props["length"] : 4)));
  const ink = roleColor(theme, "onSurface");
  const rtl = theme.rtl === true;
  const boxes: BoxPaint[] = [];
  const dotsStart = (r.w - length * CELL) / 2;
  for (let i = 0; i < length; i += 1) {
    const x = fromStart(r, dotsStart + i * CELL + (CELL - DOT) / 2, DOT, rtl);
    boxes.push({
      x,
      y: r.y + (CELL - DOT) / 2,
      w: DOT,
      h: DOT,
      oval: true,
      border: { kind: "all", side: { color: ink, width: 1.5 } },
    });
  }
  const key = part?.("key");
  const style = atScale(styleOf(theme, "headlineSmall"), key);
  const lineHeight = Math.min(KEY_H, style.size * style.height);
  const erase = 24 * (key?.textScale ?? 1);
  const keysStart = (r.w - 3 * KEY_W) / 2;
  const texts: PaintText[] = [];
  const glyphs: PlacedGlyph[] = [];
  KEYS.forEach((label, i) => {
    const x = fromStart(r, keysStart + (i % 3) * KEY_W, KEY_W, rtl);
    const y = r.y + CELL + GAP + Math.floor(i / 3) * KEY_H;
    if (label === "⌫") {
      glyphs.push({
        name: "backspace",
        set: "material",
        size: erase,
        color: ink,
        x: x + (KEY_W - erase) / 2,
        y: y + (KEY_H - erase) / 2,
        w: erase,
        h: erase,
      });
    } else if (label !== "") {
      texts.push({ text: label, x, y: y + (KEY_H - lineHeight) / 2, w: KEY_W, style, color: ink, align: "center" });
    }
  });
  return { boxes, texts, glyphs };
}

/**
 * `SecretInput`: as a `SecurePinPad`, with a check in the blank place where a shorter secret can be confirmed. The
 * keypad is the phone's own view, which is laid out left to right on every screen.
 */
export function secretInputPaint(props: Obj, r: Rect, theme: PaintTheme, part?: PartOf): PartsPaint {
  const { least, most } = secretLengths((name) => (typeof props[name] === "number" ? props[name] : undefined));
  const pad = securePinPadPaint({ length: most }, r, { ...theme, rtl: false }, part);
  const erase = pad.glyphs[0];
  if (least === most || erase === undefined) {
    return pad;
  }
  return { ...pad, glyphs: [{ ...erase, name: "check", x: erase.x - 2 * KEY_W }, ...pad.glyphs] };
}

/** The picker's search field, the room around it, a list tile and the tile's start padding and lead, as Material 3. */
const FIELD = 56;
const PAD = 8;
const TILE = 72;
const INSET = 16;
const LEAD = 40;

/** The currencies a picker lists without `currencies` and without locale data, as the runtime's. */
const COMMON_CURRENCIES = ["CHF", "EUR", "GBP", "JPY", "USD"];
/** The territories the canvas lists for a `CountryPicker`: a few, where the device lists every one. */
const SAMPLE_TERRITORIES = ["AT", "CH", "DE", "FR", "GB", "US"];

/** One entry: its code, the name shown and the lead before it. */
export interface PickerEntry {
  readonly code: string;
  readonly name: string;
  readonly lead: string;
}

/** A code's English name as Intl gives it, or the code. */
function englishName(code: string, type: "currency" | "region"): string {
  try {
    return new Intl.DisplayNames(["en"], { type }).of(code) ?? code;
  } catch {
    return code;
  }
}

/** The hint of a picker's search field. */
export function pickerHint(props: Obj): string {
  return typeof props["searchHint"] === "string" ? props["searchHint"] : "Search";
}

/** The entries a picker of `kind` lists, sorted by name. */
export function pickerEntries(props: Obj, kind: "currency" | "country"): PickerEntry[] {
  const only = Array.isArray(props["currencies"])
    ? props["currencies"].filter((c): c is string => typeof c === "string")
    : undefined;
  const codes = kind === "currency" ? (only ?? COMMON_CURRENCIES) : SAMPLE_TERRITORIES;
  return codes
    .map((code) => ({ code, name: englishName(code, kind === "currency" ? "currency" : "region"), lead: code }))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/** Where a picker draws its search field. */
interface FieldParts {
  readonly field: Rect;
  readonly icon: Rect;
  readonly hint: Rect;
}

/** Where a picker draws one of its rows, `check` when it is the selected one. */
interface RowParts {
  readonly lead: Rect;
  readonly name: Rect;
  readonly code: Rect;
  readonly check?: Rect | undefined;
}

/** What a picker's parts are placed by without a text scale: its box, its text styles, its direction. */
interface PickerFrame {
  readonly r: Rect;
  readonly large: ResolvedText;
  readonly medium: ResolvedText;
  readonly rtl: boolean;
}

function fieldParts({ r, large, rtl }: PickerFrame): FieldParts {
  const field: Rect = { x: r.x + PAD, y: r.y + PAD, w: Math.max(0, r.w - 2 * PAD), h: FIELD };
  const w = Math.max(0, field.w - 60);
  const h = large.size * large.height;
  return {
    field,
    icon: { x: fromStart(field, 12, 24, rtl), y: field.y + (FIELD - 24) / 2, w: 24, h: 24 },
    hint: { x: fromStart(field, 48, w, rtl), y: field.y + (FIELD - h) / 2, w, h },
  };
}

/** The parts of row `i`, or undefined for a row that is not whole in the box. */
function rowParts({ r, large, medium, rtl }: PickerFrame, i: number, selected: boolean): RowParts | undefined {
  const top = r.y + FIELD + 2 * PAD;
  if (i >= Math.floor((r.y + r.h - top) / TILE)) {
    return undefined;
  }
  const y = top + i * TILE;
  const textStart = INSET + LEAD + INSET;
  const w = Math.max(0, r.w - textStart - INSET - (selected ? 40 : 0));
  const x = fromStart(r, textStart, w, rtl);
  const nameH = large.size * large.height;
  const codeH = medium.size * medium.height;
  const textTop = y + (TILE - nameH - codeH) / 2;
  return {
    lead: { x: fromStart(r, INSET, LEAD, rtl), y: y + (TILE - nameH) / 2, w: LEAD, h: codeH },
    name: { x, y: textTop, w, h: nameH },
    code: { x, y: textTop + nameH, w, h: codeH },
    check: { x: fromStart(r, r.w - INSET - 24, 24, rtl), y: y + (TILE - 24) / 2, w: 24, h: 24 },
  };
}

/** The search field where the scene laid it out, or undefined without a text scale. */
function laidField(part: PartOf): FieldParts | undefined {
  const [field, icon, hint] = [part("field"), part("icon"), part("hint")];
  return field === undefined || icon === undefined || hint === undefined ? undefined : { field, icon, hint };
}

/** The parts of row `i` where the scene laid them out, or undefined for a row that is not whole in the box `r`. */
function laidRow(part: PartOf, r: Rect, i: number): RowParts | undefined {
  const [row, lead, name, code] = [part(`row${i}`), part(`lead${i}`), part(`name${i}`), part(`code${i}`)];
  if (row === undefined || lead === undefined || name === undefined || code === undefined) {
    return undefined;
  }
  return row.y + row.h > r.y + r.h ? undefined : { lead, name, code, check: part(`check${i}`) };
}

/**
 * `CurrencyPicker` and `CountryPicker`: a search field 8 pixels in — a search icon and the hint, over the underline —
 * then two-line list tiles: the lead (the currency's code; a territory's code where the device shows its flag), the
 * name in `bodyLarge` and the code in `bodyMedium` under it, the selected one in `primary` with a check at its end. The
 * canvas has no locale data, so it names them in English; the device names them in its locale and lists every
 * territory. At another text scale the field and the rows are drawn where the scene laid them out, a row's lead in the
 * tile's own `labelSmall`.
 */
export function pickerPaint(
  props: Obj,
  r: Rect,
  theme: PaintTheme,
  kind: "currency" | "country",
  part: PartOf = () => undefined,
): PartsPaint {
  const rtl = theme.rtl === true;
  const muted = roleColor(theme, "onSurfaceVariant");
  const frame: PickerFrame = { r, large: styleOf(theme, "bodyLarge"), medium: styleOf(theme, "bodyMedium"), rtl };
  const laid = laidField(part);
  const { field, icon, hint } = laid ?? fieldParts(frame);
  const align = rtl ? { align: "end" as const } : {};
  const glyph = (name: string, at: Rect, color: Rgba): PlacedGlyph => {
    const { x, y, w, h } = at;
    return { name, set: "material", size: 24, color, x, y, w, h };
  };
  const place = (text: string, at: Rect, style: ResolvedText, color: Rgba): PaintText => {
    const { x, y, w } = at;
    return { text, x, y, w, ...asMeasured(style, at), color };
  };
  const underline = { kind: "sides" as const, bottom: { color: muted, width: 1 } };
  const boxes: BoxPaint[] = [{ x: field.x, y: field.y, w: field.w, h: field.h, border: underline }];
  const glyphs: PlacedGlyph[] = [glyph("search", icon, muted)];
  const texts: PaintText[] = [{ ...place(pickerHint(props), hint, frame.large, muted), ...align }];
  const leadStyle = laid === undefined ? frame.medium : styleOf(theme, "labelSmall");
  for (const [i, entry] of pickerEntries(props, kind).entries()) {
    const selected = entry.code === props["value"];
    const at = laid === undefined ? rowParts(frame, i, selected) : laidRow(part, r, i);
    if (at === undefined) {
      break;
    }
    const strong = roleColor(theme, selected ? "primary" : "onSurface");
    const weak = selected ? strong : muted;
    texts.push(
      place(entry.lead, at.lead, leadStyle, weak),
      { ...place(entry.name, at.name, frame.large, strong), ...align },
      { ...place(entry.code, at.code, frame.medium, weak), ...align },
    );
    if (selected && at.check !== undefined) {
      glyphs.push(glyph("check", at.check, strong));
    }
  }
  return { boxes, texts, glyphs };
}
