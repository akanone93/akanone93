// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import { cupertinoForeground, cupertinoPainterOf } from "./cupertino.ts";
import { argbToRgba, type PaintTheme } from "./paint.ts";

const light: PaintTheme = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
const dark: PaintTheme = { scheme: colorSchemeFromSeed(0xff6750a4, true) };
const pressed = { onPressed: { steps: [] } };
const paint = (node: object, r = { x: 0, y: 0, w: 60, h: 40 }, theme = light) => {
  const n = { id: "n", ...node };
  return cupertinoPainterOf(n, theme)?.(n, r, theme, () => undefined);
};

describe("[STU-005] [WGT-011] Cupertino widgets with iOS's colours", () => {
  test("a switch: a 51 by 31 track, system green when on, the white thumb at its end", () => {
    const on = paint({ type: "CupertinoSwitch", props: { value: true } })?.boxes ?? [];
    expect(on[0]).toMatchObject({ x: 4.5, y: 4.5, w: 51, h: 31, fill: 0x34c759ff });
    expect(on[1]).toMatchObject({ x: 26.5, w: 27, oval: true, fill: 0xffffffff });
    expect(paint({ type: "CupertinoSwitch", props: { value: true } }, undefined, dark)?.boxes[0]?.fill).toBe(
      0x30d158ff,
    );
    expect(paint({ type: "CupertinoSwitch", props: { value: false } })?.boxes[1]?.x).toBe(6.5);
  });

  test("a button: its label in primary, on its colour too; disabled in the tertiary label colour", () => {
    expect(paint({ type: "CupertinoButton", events: pressed })?.boxes).toEqual([]);
    const label = (props: object, events: object = pressed, theme = light) =>
      cupertinoForeground({ id: "b", type: "CupertinoButton", events, props: props as never }, theme);
    // `_style` is plain with a colour as well, so only `CupertinoButton.filled` takes the contrasting colour.
    expect(label({})?.text).toBe(argbToRgba(light.scheme.primary));
    expect(label({ color: "#007AFF" })?.text).toBe(argbToRgba(light.scheme.primary));
    expect(label({}, {})?.text).toBe(0x3c3c434c);
    expect(label({}, {}, dark)?.text).toBe(0xebebf54c);
  });

  test("a button's corners and icons follow its size: 12 and 20.4 large, 40 and 18 small, 40 and 20.4 medium", () => {
    const of = (sizeStyle?: string) => {
      const node = { type: "CupertinoButton", events: pressed, props: { color: "#007AFF", sizeStyle } };
      return [
        paint(node)?.boxes[0]?.radii?.[0],
        Math.round((cupertinoForeground({ id: "b", ...node }, light)?.iconSize ?? 0) * 10) / 10,
      ];
    };
    expect(paint({ type: "CupertinoButton", events: pressed, props: { color: "#007AFF" } })?.boxes[0]).toMatchObject({
      radii: [12, 12, 12, 12],
      fill: 0x007affff,
    });
    expect([of(), of("large"), of("medium"), of("small")]).toEqual([
      [12, 20.4],
      [12, 20.4],
      [40, 20.4],
      [40, 18],
    ]);
    const square = { color: "#007AFF", borderRadius: { all: 0 } };
    expect(paint({ type: "CupertinoButton", events: pressed, props: square })?.boxes[0]?.radii).toEqual([0, 0, 0, 0]);
  });

  test("a button whose enabled is false is drawn disabled with its action (build log row 396)", () => {
    const off = { events: pressed, props: { color: "#007AFF", enabled: false } };
    expect(paint({ type: "CupertinoButton", ...off })?.boxes[0]?.fill).toBe(0x74748014);
    expect(paint({ type: "CupertinoButton", ...off }, undefined, dark)?.boxes[0]?.fill).toBe(0x7676802d);
    expect(cupertinoForeground({ id: "b", type: "CupertinoButton", ...off }, light)?.text).toBe(0x3c3c434c);
    const on = { events: pressed, props: { color: "#007AFF", enabled: true } };
    expect(paint({ type: "CupertinoButton", ...on })?.boxes[0]?.fill).toBe(0x007affff);
  });

  test("a text field shows its placeholder in the placeholder colour", () => {
    const field = paint(
      { type: "CupertinoTextField", props: { placeholder: "Search" } },
      { x: 0, y: 0, w: 200, h: 36 },
    );
    expect(field?.boxes[0]).toMatchObject({ radii: [5, 5, 5, 5] });
    expect(field?.texts[0]).toMatchObject({ text: "Search", x: 7, color: 0x3c3c434c });
  });

  test("adaptive Material controls are drawn the iOS way under the Cupertino preview only", () => {
    const sw = { type: "Switch", props: { value: true, adaptive: true } };
    expect(paint(sw)).toBeUndefined();
    expect(paint(sw, undefined, { ...light, platform: "cupertino" })?.boxes[0]).toMatchObject({
      w: 51,
      fill: 0x34c759ff,
    });
    const plain = { type: "Switch", props: { value: true } };
    expect(paint(plain, undefined, { ...light, platform: "cupertino" })).toBeUndefined();
  });
});
