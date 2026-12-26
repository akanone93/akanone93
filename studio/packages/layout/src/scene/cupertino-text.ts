// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The text styles of a Cupertino widget (STU-005): what `CupertinoTheme.of(context).textTheme` gives on the page, and
 * how a widget puts one of them in the place of the style around it.
 */

import { cupertinoTextTheme } from "../flutter/cupertino.ts";
import type { RenderBox } from "../index.ts";
import type { PaintTheme } from "../paint/paint.ts";
import type { TypeSpec } from "../paint/text-style.ts";
import { type CupertinoContext, type Defaults, withDefaultText } from "./cupertino-common.ts";
import type { SceneNode, SceneText } from "./scene.ts";

type Style = Defaults & { readonly fontSize: number };
type Styles = Readonly<Record<keyof typeof cupertinoTextTheme, Style>>;

/** `kTextHeightNone`: the line height is the font's own. */
const FONT_HEIGHT = 0;

/** `_kDefault…TextStyle` of cupertino/text_theme.dart. */
const DEFAULTS: Styles = {
  textStyle: { fontSize: 17, letterSpacing: -0.41 },
  actionTextStyle: { fontSize: 17, letterSpacing: -0.41 },
  actionSmallTextStyle: { fontSize: 15, letterSpacing: -0.23 },
  tabLabelTextStyle: { fontSize: 10, fontWeight: 500, letterSpacing: -0.24 },
  navTitleTextStyle: { fontSize: 17, fontWeight: 600, letterSpacing: -0.41 },
  navLargeTitleTextStyle: { fontSize: 34, fontWeight: 700, letterSpacing: 0.38 },
  navActionTextStyle: { fontSize: 17, letterSpacing: -0.41 },
  pickerTextStyle: { fontSize: 21, fontWeight: 400, letterSpacing: -0.6 },
  dateTimePickerTextStyle: { fontSize: 21, fontWeight: 400, letterSpacing: 0.4 },
};

/** `style` under the app's typography token `own`, which sets all but its size (the runtime's `cupertinoOf`). */
const under = (style: Style, own: TypeSpec | undefined): Style =>
  own === undefined
    ? style
    : {
        ...style,
        fontWeight: own.weight,
        letterSpacing: own.letterSpacing,
        height: own.height,
        ...(own.family === undefined ? {} : { fontFamily: own.family }),
      };

/** The text styles of a painted page's `CupertinoTheme`; a conformance scene runs under the goldens' plain ones. */
export function cupertinoStyles(ctx: CupertinoContext): Styles {
  const paint: PaintTheme | undefined = ctx.text?.paint;
  if (paint === undefined) {
    return cupertinoTextTheme;
  }
  const own = paint.typography;
  return {
    ...DEFAULTS,
    textStyle: under(DEFAULTS.textStyle, own?.bodyLarge),
    navTitleTextStyle: under(DEFAULTS.navTitleTextStyle, own?.titleLarge),
    navLargeTitleTextStyle: under(DEFAULTS.navLargeTitleTextStyle, own?.displaySmall),
  };
}

/** `text` without the metrics of the style around it: only the families stay, and the line height is the font's own. */
function cleared(text: SceneText): SceneText {
  const { base, ...rest } = text;
  if (base === undefined) {
    return rest;
  }
  const { fontFamily, fontFamilyFallback } = base;
  return {
    ...rest,
    base: {
      ...(fontFamily === undefined ? {} : { fontFamily }),
      ...(fontFamilyFallback === undefined ? {} : { fontFamilyFallback }),
      ...(text.paint === undefined ? {} : { height: FONT_HEIGHT, letterSpacing: 0, fontWeight: 400 }),
    },
  };
}

/**
 * Builds `slot` below a `DefaultTextStyle(style: …)`: `style` takes the place of the ambient style, so a text in a
 * Material page keeps none of `bodyMedium`'s tracking or line height.
 */
export function buildStyled(
  ctx: CupertinoContext,
  slot: SceneNode,
  style: Defaults,
  text: SceneText | null = ctx.text,
): RenderBox {
  return ctx.build(withDefaultText(slot, style), text === null ? null : cleared(text));
}

/** A line of text a widget makes up itself, in `style`. */
export function label(ctx: CupertinoContext, text: string, style: Defaults): RenderBox {
  const box = buildStyled(ctx, { id: "", type: "Text", props: { text } }, style);
  box.debugId = null;
  return box;
}
