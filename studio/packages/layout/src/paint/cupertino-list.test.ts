// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import { listSection, listTile } from "./cupertino-list.ts";
import type { PaintTheme } from "./paint.ts";

const light: PaintTheme = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
const dark: PaintTheme = { scheme: colorSchemeFromSeed(0xff6750a4, true) };
const r = { x: 0, y: 0, w: 360, h: 100 };
const rects = new Map([
  ["s#group", { x: 0, y: 22, w: 360, h: 45 }],
  ["s#divider0", { x: 0, y: 22, w: 360, h: 1 }],
  ["s#divider1", { x: 64, y: 44, w: 296, h: 1 }],
]);
const section = (props: Record<string, unknown>, theme: PaintTheme = light) =>
  listSection({ id: "s", props }, r, theme, (id) => rects.get(id)).boxes;

describe("[STU-005] what a Cupertino list section and tile paint", () => {
  test("the grouped background, the rows' surface and the separators of CupertinoColors", () => {
    expect(section({}).map((b) => b.fill)).toEqual([0xf2f2f7ff, 0xffffffff, 0x3c3c4349, 0x3c3c4349]);
    expect(section({}, dark).map((b) => b.fill)).toEqual([0x000000ff, 0x1c1c1eff, 0x54545899, 0x54545899]);
  });

  test("backgroundColor, decoration and separatorColor replace them", () => {
    const props = {
      backgroundColor: "#FF0000FF",
      separatorColor: "#00FF00FF",
      decoration: { color: "#0000FFFF", borderRadius: { all: 8 } },
    };
    const [back, group, line] = section(props);
    expect([back?.fill, group?.fill, line?.fill]).toEqual([0xff0000ff, 0x0000ffff, 0x00ff00ff]);
    expect(group?.radii).toEqual([8, 8, 8, 8]);
    expect(section({ decoration: {} }).map((b) => b.fill)).toEqual([0xf2f2f7ff, 0x3c3c4349, 0x3c3c4349]);
  });

  test("a tile is transparent until it has a backgroundColor", () => {
    expect(listTile({ id: "t" }, r, light).boxes).toEqual([]);
    expect(listTile({ id: "t", props: { backgroundColor: "#FF0000FF" } }, r, light).boxes).toEqual([
      { ...r, fill: 0xff0000ff },
    ]);
  });
});
