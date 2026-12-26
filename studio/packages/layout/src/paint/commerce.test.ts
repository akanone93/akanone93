// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import { commercePaint } from "./commerce.ts";

const theme = { scheme: colorSchemeFromSeed(0xff6750a4, false) };

describe("[STU-005] stars and the quantity stepper as the device draws them (E-A1-04)", () => {
  test("RatingBar: 20 px stars in halves, from the right in right-to-left", () => {
    const bar = { type: "RatingBar", props: { value: 2.4, max: 4 } };
    const r = { x: 0, y: 0, w: 80, h: 20 };
    expect(commercePaint(bar, r, theme)?.glyphs.map((g) => [g.name, g.x])).toEqual([
      ["star", 0],
      ["star", 20],
      ["star_half", 40],
      ["star_border", 60],
    ]);
    expect(commercePaint(bar, r, { ...theme, rtl: true })?.glyphs[0]?.x).toBe(60);
  });

  test("RatingInput: a star centred in each 48 px button", () => {
    const paint = commercePaint(
      { type: "RatingInput", props: { value: 1, max: 2 } },
      { x: 0, y: 0, w: 96, h: 48 },
      theme,
    );
    expect(paint?.glyphs.map((g) => [g.name, g.x, g.y])).toEqual([
      ["star", 12, 12],
      ["star_border", 60, 12],
    ]);
  });

  test("QuantityStepper: round buttons around the quantity, the one that can do nothing disabled", () => {
    const node = { type: "QuantityStepper", props: { value: 0 }, events: { onChanged: {} } };
    const paint = commercePaint(node, { x: 0, y: 0, w: 136, h: 48 }, theme);
    expect(paint?.boxes.map((b) => [b.x, b.y, b.w, b.oval])).toEqual([
      [4, 4, 40, true],
      [92, 4, 40, true],
    ]);
    expect(paint?.boxes[0]?.fill).not.toBe(paint?.boxes[1]?.fill);
    expect(paint?.texts.map((t) => t.text)).toEqual(["0"]);
  });
});
