// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import {
  argbToRgba,
  borderRadius,
  decorationPaint,
  edgeInsets,
  type PaintTheme,
  parseHexColor,
  resolveColor,
  roleColor,
} from "./paint.ts";
import { type PaintNode, paintTree } from "./painters.ts";

const scheme = colorSchemeFromSeed(0xff6750a4, false);
const theme: PaintTheme = { scheme, tokens: { "color.brand": 0x112233ff } };
const hex = (digits: string) => `#${digits}`;
const rect = { x: 10, y: 20, w: 200, h: 100 };

describe("[STU-005] paint values as the runtime reads them", () => {
  test("colour literals are RRGGBB or RRGGBBAA; tokens resolve to scheme roles or theme tokens", () => {
    expect(parseHexColor(hex("6750A4"))).toBe(0x6750a4ff);
    expect(parseHexColor(hex("F4433633"))).toBe(0xf4433633);
    expect(parseHexColor("red")).toBeUndefined();
    expect(resolveColor({ $token: "color.primary" }, theme)).toBe(argbToRgba(scheme.primary));
    expect(resolveColor({ $token: "color.brand" }, theme)).toBe(0x112233ff);
    expect(resolveColor({ $expr: "state.c" }, theme)).toBeUndefined();
  });

  test("insets swap start and end in a right-to-left screen; radii come per corner or for all", () => {
    expect(edgeInsets({ start: 4, end: 8, vertical: 2 })).toEqual([4, 2, 8, 2]);
    expect(edgeInsets({ start: 4, end: 8, vertical: 2 }, true)).toEqual([8, 2, 4, 2]);
    expect(borderRadius({ all: 12 })).toEqual([12, 12, 12, 12]);
    expect(borderRadius({ topLeft: { circular: 6 } })).toEqual([6, 0, 0, 0]);
    expect(borderRadius({ all: 0 })).toBeUndefined();
  });

  test("a BoxDecoration paints its fill, gradient, border, shadows and shape", () => {
    const paint = decorationPaint(
      {
        color: hex("FFFFFF"),
        gradient: { kind: "linear", colors: [hex("000000"), { $token: "color.primary" }] },
        borderRadius: { all: 8 },
        border: { all: { width: 2, color: hex("FF0000") } },
        boxShadow: [{ color: hex("00000033"), offset: { dx: 0, dy: 4 }, blurRadius: 8 }],
      },
      rect,
      theme,
    );
    expect(paint).toMatchObject({ ...rect, fill: 0xffffffff, radii: [8, 8, 8, 8] });
    expect(paint?.gradient).toMatchObject({ kind: "linear", from: [10, 70], to: [210, 70] });
    expect(paint?.border).toEqual({ kind: "all", side: { color: 0xff0000ff, width: 2 } });
    expect(paint?.shadows).toEqual([{ color: 0x00000033, dx: 0, dy: 4, blur: 8, spread: 0 }]);
    expect(decorationPaint({ shape: "circle", color: hex("FFFFFF") }, rect, theme)?.oval).toBe(true);
    expect(decorationPaint({}, rect, theme)).toBeUndefined();
  });
});

describe("[STU-005] what each widget paints, in paint order", () => {
  const rects = new Map(
    ["scaffold", "col", "card", "text", "box", "clip", "inner", "fade", "faded", "stack", "a", "b"].map((id, i) => [
      id,
      { x: 0, y: i * 10, w: 100, h: 10 },
    ]),
  );
  const tree: PaintNode = {
    id: "scaffold",
    type: "Scaffold",
    slots: {
      body: {
        id: "col",
        type: "Column",
        children: [
          { id: "card", type: "Card", children: [{ id: "text", type: "Text", props: { data: "Hi" } }] },
          { id: "box", type: "Container", props: { margin: { all: 2 }, color: { $token: "color.tertiary" } } },
          {
            id: "clip",
            type: "ClipRRect",
            props: { borderRadius: { all: 4 } },
            children: [{ id: "inner", type: "ColoredBox", props: { color: hex("00FF00") } }],
          },
          { id: "fade", type: "Opacity", props: { opacity: 0.5 }, children: [{ id: "faded", type: "DataTable" }] },
          {
            id: "stack",
            type: "IndexedStack",
            props: { index: 1 },
            children: [
              { id: "a", type: "Text", props: { data: "first" } },
              { id: "b", type: "Text", props: { data: "second" } },
            ],
          },
        ],
      },
    },
  };
  const paints = paintTree(tree, rects, theme);

  test("the scaffold paints the surface; layout widgets paint nothing; texts take onSurface", () => {
    expect(paints.get("scaffold")?.boxes[0]?.fill).toBe(argbToRgba(scheme.surface));
    expect(paints.get("col")?.role).toBe("layout");
    expect(paints.get("text")).toMatchObject({ role: "text", textColor: argbToRgba(scheme.onSurface) });
  });

  test("a card is Material 3's: inside a 4-pixel margin, 12-pixel corners, surfaceContainerLow, elevation 1", () => {
    const box = paints.get("card")?.boxes[0];
    expect(box).toMatchObject({ x: 4, y: 24, w: 92, h: 2, radii: [12, 12, 12, 12] });
    expect(box?.fill).toBe(argbToRgba(scheme.surfaceContainerLow));
    expect(box?.shadows).toHaveLength(3);
  });

  test("a container paints its colour inside its margin", () => {
    expect(paints.get("box")?.boxes[0]).toMatchObject({ x: 2, y: 42, w: 96, h: 6, fill: argbToRgba(scheme.tertiary) });
  });

  test("clips and opacity reach the descendants; an unpainted widget is a placeholder", () => {
    expect(paints.get("inner")?.clips).toEqual([{ x: 0, y: 50, w: 100, h: 10, radii: [4, 4, 4, 4] }]);
    expect(paints.get("faded")).toMatchObject({ role: "placeholder", opacity: 0.5 });
  });

  test("a scroll view that runs across clips its content to its box; a vertical one shows it whole (STU-056)", () => {
    const strip = (direction?: string): PaintNode => ({
      id: "sv",
      type: "SingleChildScrollView",
      props: direction === undefined ? {} : { scrollDirection: direction },
      slots: {
        child: {
          id: "row",
          type: "Row",
          children: [{ id: "far", type: "ColoredBox", props: { color: hex("00FF00") } }],
        },
      },
    });
    const at = new Map([
      ["sv", { x: 0, y: 0, w: 390, h: 100 }],
      ["row", { x: 0, y: 0, w: 900, h: 100 }],
      ["far", { x: 600, y: 0, w: 300, h: 100 }],
    ]);
    // What runs past the strip shows faded beyond its edge, at most 40 % of its width (the clip's ghost).
    expect(paintTree(strip("horizontal"), at, theme).get("far")?.clips).toEqual([
      { x: 0, y: 0, w: 390, h: 100, ghost: { x: 390, y: 0, w: 156, h: 100 } },
    ]);
    expect(paintTree(strip(), at, theme).get("far")?.clips).toEqual([]);
    // Squeezed into a fixed height, a vertical one fades over its foot, inside its box.
    const tall = new Map([...at, ["row", { x: 0, y: 0, w: 390, h: 300 }]]);
    expect(paintTree(strip(), tall, theme).get("far")?.clips).toEqual([
      { x: 0, y: 0, w: 390, h: 75, ghost: { x: 0, y: 75, w: 390, h: 25 } },
    ]);
    const pages: PaintNode = { id: "sv", type: "PageView", children: [{ id: "far", type: "ColoredBox" }] };
    // A page view's next page waits past its edge, shown faded as well.
    expect(paintTree(pages, at, theme).get("far")?.clips).toEqual([
      { x: 0, y: 0, w: 390, h: 100, ghost: { x: 390, y: 0, w: 156, h: 100 } },
    ]);
  });

  test("an app bar's foregroundColor colours its title and its icons (#85)", () => {
    const bar: PaintNode = {
      id: "bar",
      type: "AppBar",
      props: { foregroundColor: { $token: "color.onPrimary" } },
      slots: {
        title: { id: "title", type: "Text", props: { data: "Apply" } },
        actions: [{ id: "act", type: "Icon", props: { icon: { name: "translate" } } }],
      },
    };
    const at = new Map(["bar", "title", "act"].map((id, i) => [id, { x: 0, y: i * 10, w: 100, h: 10 }]));
    const painted = paintTree(bar, at, theme);
    const on = argbToRgba(scheme.onPrimary);
    expect(painted.get("title")?.textColor).toBe(on);
    expect(painted.get("act")?.icon?.color).toBe(on);
  });

  test("an IndexedStack paints only the child at its index", () => {
    expect(paints.get("a")?.role).toBe("hidden");
    expect(paints.get("b")?.role).toBe("text");
  });

  test("a later widget is painted over an earlier one", () => {
    const order = (id: string) => paints.get(id)?.order ?? -1;
    expect(order("scaffold")).toBeLessThan(order("card"));
    expect(order("card")).toBeLessThan(order("text"));
    expect(order("text")).toBeLessThan(order("box"));
  });
});

describe("[THM-005] icons as Flutter's Icon draws them", () => {
  const rects = (ids: string[]) => new Map(ids.map((id) => [id, { x: 0, y: 0, w: 48, h: 48 }]));
  const icon = (id: string, props: Record<string, unknown> = {}): PaintNode => ({
    id,
    type: "Icon",
    props: { icon: { name: "home" }, ...props },
  });

  test("an icon on its own: 24 pixels in Flutter's default icon colour, black at 87 % or white in dark", () => {
    const light = paintTree(icon("i"), rects(["i"]), theme).get("i");
    expect(light).toMatchObject({ role: "icon", icon: { name: "home", set: "material", size: 24 } });
    expect(light?.icon?.color).toBe(argbToRgba(0xdd000000));
    const dark = paintTree(icon("i"), rects(["i"]), { scheme: colorSchemeFromSeed(0xff6750a4, true) }).get("i");
    expect(dark?.icon?.color).toBe(0xffffffff);
  });

  test("its size and colour, else its component's icon theme; an icon without a name is a placeholder", () => {
    const root: PaintNode = {
      id: "col",
      type: "Column",
      children: [
        icon("own", { size: 32, color: { $token: "color.primary" }, icon: { name: "heart", set: "cupertino" } }),
        { id: "b", type: "FilledButton", events: { onPressed: { steps: [] } }, slots: { child: icon("inFilled") } },
        { id: "bar", type: "AppBar", slots: { leading: icon("lead"), actions: [icon("act")] } },
        icon("none", { icon: { $expr: "page.icon" } }),
      ],
    };
    const paints = paintTree(root, rects(["col", "own", "b", "inFilled", "bar", "lead", "act", "none"]), theme);
    expect(paints.get("own")?.icon).toEqual({
      name: "heart",
      set: "cupertino",
      size: 32,
      color: argbToRgba(scheme.primary),
    });
    expect(paints.get("inFilled")?.icon).toMatchObject({ size: 18, color: argbToRgba(scheme.onPrimary) });
    expect(paints.get("lead")?.icon?.color).toBe(argbToRgba(scheme.onSurface));
    expect(paints.get("act")?.icon?.color).toBe(argbToRgba(scheme.onSurfaceVariant));
    expect(paints.get("none")?.role).toBe("placeholder");
  });
});

describe("[AST-002] images as Flutter's paintImage draws them", () => {
  const rects = (ids: string[]) => new Map(ids.map((id) => [id, { x: 0, y: 0, w: 80, h: 40 }]));

  test("an Image of an asset or a web address, fitted and aligned; without a source, a placeholder", () => {
    const root: PaintNode = {
      id: "col",
      type: "Column",
      children: [
        {
          id: "a",
          type: "Image",
          props: { source: { asset: { $asset: "logo" } }, fit: "cover", alignment: "topLeft" },
        },
        { id: "w", type: "Image", props: { source: { url: "https://example.com/a.png" } } },
        { id: "x", type: "Image", props: { source: { asset: { $expr: "page.logo" } } } },
      ],
    };
    const paints = paintTree(root, rects(["col", "a", "w", "x"]), theme);
    expect(paints.get("a")?.boxes[0]?.image).toEqual({ asset: "logo", fit: "cover", alignX: -1, alignY: -1 });
    expect(paints.get("w")?.boxes[0]?.image).toEqual({
      url: "https://example.com/a.png",
      fit: "scaleDown",
      alignX: 0,
      alignY: 0,
    });
    expect(paints.get("x")?.role).toBe("placeholder");
  });

  test("an Image's colour tints it, a token resolved, blended as colorBlendMode says", () => {
    const root: PaintNode = {
      id: "col",
      type: "Column",
      children: [
        { id: "i", type: "Image", props: { source: { asset: { $asset: "star" } }, color: "#CC2200" } },
        {
          id: "j",
          type: "Image",
          props: {
            source: { asset: { $asset: "star" } },
            color: { $token: "color.primary" },
            colorBlendMode: "modulate",
          },
        },
      ],
    };
    const paints = paintTree(root, rects(["col", "i", "j"]), theme);
    expect(paints.get("i")?.boxes[0]?.image).toEqual({
      asset: "star",
      fit: "scaleDown",
      alignX: 0,
      alignY: 0,
      tint: 0xcc2200ff,
    });
    expect(paints.get("j")?.boxes[0]?.image?.tint).toBe(roleColor(theme, "primary"));
    expect(paints.get("j")?.boxes[0]?.image?.blend).toBe("modulate");
  });

  test("a CircleAvatar is a circle in primaryContainer, its images covering it, its texts in onPrimaryContainer", () => {
    const root: PaintNode = {
      id: "av",
      type: "CircleAvatar",
      props: { backgroundImage: { asset: { $asset: "face" } } },
      slots: { child: { id: "t", type: "Text", props: { data: "AB" } } },
    };
    const paints = paintTree(
      root,
      new Map([
        ["av", { x: 0, y: 0, w: 40, h: 40 }],
        ["t", { x: 10, y: 10, w: 20, h: 20 }],
      ]),
      theme,
    );
    expect(paints.get("av")?.boxes[0]).toMatchObject({
      oval: true,
      fill: argbToRgba(scheme.primaryContainer),
      image: { asset: "face", fit: "cover" },
    });
    expect(paints.get("t")?.textColor).toBe(argbToRgba(scheme.onPrimaryContainer));
  });
});

test("[STU-005] a ProductCard draws its picture over the 4:3 top of the card, as the device does", () => {
  const root: PaintNode = { id: "card", type: "ProductCard", props: { image: { asset: { $asset: "loaf" } } } };
  const boxes = paintTree(root, new Map([["card", { x: 0, y: 0, w: 200, h: 220 }]]), theme).get("card")?.boxes;
  expect(boxes?.[1]).toMatchObject({
    x: 4,
    y: 4,
    w: 192,
    h: 144,
    radii: [12, 12, 0, 0],
    image: { asset: "loaf", fit: "cover" },
  });
});
