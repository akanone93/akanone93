// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import { buttonGlyph, checkboxMark, controlForeground, controlPainters, withAlpha } from "./controls.ts";
import { cupertinoForeground, cupertinoPainters } from "./cupertino.ts";
import { argbToRgba, type PaintTheme } from "./paint.ts";
import { segmentedPaint } from "./segmented.ts";

const scheme = colorSchemeFromSeed(0xff6750a4, false);
const theme: PaintTheme = { scheme };
const role = (r: keyof typeof scheme) => argbToRgba(scheme[r] as number);
const changed = { onChanged: { steps: [] } };
const paint = (type: string, props: Record<string, unknown>, r = { x: 0, y: 0, w: 60, h: 48 }, events = changed) =>
  controlPainters.get(type)?.({ type, props, events }, r, theme) ?? [];
const RED = "#FF0000FF";
const red = 0xff0000ff;

describe("[STU-005] a control's own colours and sizes, in Flutter's precedence", () => {
  test("Checkbox: fillColor over activeColor; side only while unchecked; checkColor on the mark; isError", () => {
    expect(paint("Checkbox", { value: true, activeColor: RED })[0]?.fill).toBe(red);
    expect(paint("Checkbox", { value: true, activeColor: RED, fillColor: { value: "#00FF00FF" } })[0]?.fill).toBe(
      0x00ff00ff,
    );
    expect(paint("Checkbox", { value: false, side: { color: RED, width: 3 } })[0]?.border).toEqual({
      kind: "all",
      side: { color: red, width: 3 },
    });
    expect(paint("Checkbox", { value: true, side: { color: RED } })[0]?.border).toBeUndefined();
    expect(paint("Checkbox", { value: true, isError: true })[0]?.fill).toBe(role("error"));
    expect(paint("Checkbox", { tristate: true })[0]?.fill).toBe(role("primary"));
    const props = { value: true, checkColor: RED };
    expect(checkboxMark({ type: "Checkbox", props, events: changed }, theme)?.color).toBe(red);
  });

  test("Radio: a ring of radius 8 with its 2 pixel side centred on it, and a dot of innerRadius 4.5", () => {
    const [ring, dot] = paint("Radio", { value: "a", groupValue: "a" }, { x: 0, y: 0, w: 48, h: 48 });
    expect(ring).toMatchObject({ x: 15, w: 18, border: { side: { color: role("primary"), width: 2 } } });
    expect(dot).toMatchObject({ w: 9, fill: role("primary") });
    expect(paint("Radio", { value: "a", groupValue: "a", innerRadius: { value: 6 } })[1]?.w).toBe(12);
    expect(paint("Radio", { value: "a", backgroundColor: { value: RED } })[0]).toMatchObject({ w: 16, fill: red });
  });

  test("Switch: track, thumb and outline colours by state, and the thumb mixed over surface", () => {
    const off = paint("Switch", { value: false, inactiveTrackColor: RED, trackOutlineWidth: { value: 4 } });
    expect(off[0]?.fill).toBe(red);
    expect(off[1]?.border).toEqual({ kind: "all", side: { color: role("outline"), width: 4 } });
    expect(off[1]).toMatchObject({ x: 3, w: 54 });
    const on = paint("Switch", { value: true, activeThumbColor: RED });
    expect(on[0]?.fill).toBe(withAlpha(red, 0x80));
    expect(on[1]?.fill).toBe(red);
  });

  test("a CupertinoSwitch: its colours, the theme's primary with applyTheme, and its outline", () => {
    const of = (props: Record<string, unknown>) =>
      cupertinoPainters.get("CupertinoSwitch")?.(
        { id: "s", type: "CupertinoSwitch", props },
        { x: 0, y: 0, w: 51, h: 31 },
        theme,
        () => undefined,
      ).boxes ?? [];
    expect(of({ value: true, applyTheme: true })[0]?.fill).toBe(role("primary"));
    expect(of({ value: false, inactiveTrackColor: RED, thumbColor: "#00FF00FF" }).map((b) => b.fill)).toEqual([
      red,
      0x00ff00ff,
    ]);
    expect(of({ value: false, trackOutlineColor: { value: RED } })[1]?.border).toBeDefined();
  });

  test("Slider: its colours, its track 24 in (0 with a padding), ticks for divisions and a secondary track", () => {
    const box = { x: 0, y: 0, w: 248, h: 48 };
    const [inactive, active, thumb] = paint("Slider", { value: 0.5, activeColor: RED }, box);
    expect(inactive).toMatchObject({ x: 24, w: 200, h: 4, fill: role("surfaceContainerHighest") });
    expect(active).toMatchObject({ h: 6, fill: red });
    expect(thumb?.fill).toBe(red);
    expect(paint("Slider", { value: 0.5, padding: { all: 0 } }, box)[0]).toMatchObject({ x: 0, w: 248 });
    expect(paint("Slider", { value: 0, divisions: 4 }, box)).toHaveLength(8);
    const second = paint("Slider", { value: 0.25, secondaryTrackValue: 0.75, secondaryActiveColor: RED }, box)[2];
    expect(second).toMatchObject({ x: 74, w: 100, fill: red });
  });

  test("progress indicators: value and track colours, corners, and a stroke centred by strokeAlign", () => {
    const bar = paint("LinearProgressIndicator", {
      value: 0.5,
      color: RED,
      backgroundColor: "#00FF00FF",
      borderRadius: { all: 4 },
    });
    expect(bar.map((b) => [b.fill, b.radii?.[0]])).toEqual([
      [0x00ff00ff, 4],
      [red, 4],
    ]);
    const box = { x: 0, y: 0, w: 36, h: 36 };
    expect(paint("CircularProgressIndicator", { value: 0.5 }, box)[0]).toMatchObject({ x: -2, w: 40 });
    const inside = paint("CircularProgressIndicator", { strokeAlign: -1, strokeCap: "round" }, box)[0];
    expect(inside).toMatchObject({ x: 0, w: 36, arc: { cap: "round" } });
  });

  test("icon buttons: style over color over the role; a BackButton without an action is not disabled", () => {
    const fg = (props: Record<string, unknown>, events: object = { onPressed: {} }) =>
      controlForeground({ type: "IconButton", props, events }, theme);
    expect(fg({ color: RED, iconSize: 32 })).toEqual({ icon: red, iconSize: 32 });
    expect(fg({ color: RED, style: { foregroundColor: { value: "#00FF00FF" } } })?.icon).toBe(0x00ff00ff);
    expect(fg({ disabledColor: RED }, {})?.icon).toBe(red);
    expect(fg({ isSelected: true })?.icon).toBe(role("primary"));
    expect(buttonGlyph({ type: "BackButton", props: {} }, theme)).toEqual({
      name: "arrow_back",
      color: role("onSurfaceVariant"),
      size: 24,
    });
  });

  test("a floating action button: its colours, shape and disabled elevation", () => {
    const fab = paint("FloatingActionButton", { backgroundColor: RED, shape: { kind: "circle" } }, undefined, {
      onPressed: {},
    } as never)[0];
    expect(fab).toMatchObject({ fill: red, oval: true });
    const fg = controlForeground({ type: "FloatingActionButton", props: { foregroundColor: RED } }, theme);
    expect(fg?.icon).toBe(red);
  });
});

describe("[STU-005] segmented, menu and Cupertino button properties", () => {
  const box = { x: 0, y: 0, w: 200, h: 48 };
  const segments = [
    { value: "a", label: "A" },
    { value: "b", label: "B" },
  ];

  test("SegmentedButton: the style's colours by state and its side; expandedInsets take room from the track", () => {
    const drawn = segmentedPaint(
      {
        segments,
        selected: ["a"],
        expandedInsets: { all: 10 },
        style: { backgroundColor: { selected: RED, value: "#00FF00FF" }, side: { color: RED, width: 2 } },
      },
      box,
      theme,
    );
    expect(drawn?.boxes[0]).toMatchObject({ x: 10, w: 90, fill: red });
    expect(drawn?.boxes[1]?.fill).toBe(0x00ff00ff);
    expect(drawn?.boxes.at(-1)).toMatchObject({ x: 10, w: 180, border: { side: { color: red, width: 2 } } });
  });

  test("a menu button without a child shows more_vert", () => {
    expect(buttonGlyph({ type: "PopupMenuButton", props: {} }, theme)?.name).toBe("more_vert");
    expect(buttonGlyph({ type: "MenuAnchor", props: {} }, theme)?.name).toBe("more_vert");
    expect(buttonGlyph({ type: "MenuAnchor", slots: { child: ["x"] } }, theme)).toBeUndefined();
  });

  test("CupertinoButton: borderRadius, disabledColor and foregroundColor", () => {
    const node = {
      id: "b",
      type: "CupertinoButton",
      events: { onPressed: {} },
      props: {
        color: RED,
        disabledColor: "#00FF00FF",
        borderRadius: { all: 3 },
        foregroundColor: "#0000FFFF",
        enabled: false,
      },
    };
    const boxes = cupertinoPainters.get("CupertinoButton")?.(node, box, theme, () => undefined).boxes;
    expect(boxes?.[0]).toMatchObject({ radii: [3, 3, 3, 3], fill: 0x00ff00ff });
    expect(cupertinoForeground(node, theme)?.text).toBe(0x0000ffff);
  });

  test("a momentary CupertinoSlidingSegmentedControl draws no thumb", () => {
    const of = (isMomentary: boolean) =>
      cupertinoPainters.get("CupertinoSlidingSegmentedControl")?.(
        {
          id: "s",
          type: "CupertinoSlidingSegmentedControl",
          props: { groupValue: "a", values: ["a"], isMomentary },
          slots: { segments: [{ id: "one" }] },
        } as never,
        box,
        theme,
        () => box,
      ).boxes.length;
    expect(of(true)).toBe(1);
    expect(of(false)).toBeGreaterThan(1);
  });
});
