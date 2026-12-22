// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { colorSchemeFromSeed } from "../material-color/scheme.ts";
import { type PaintTheme, roleColor } from "./paint.ts";
import { type PaintNode, paintTree } from "./painters.ts";

const theme: PaintTheme = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
const dark: PaintTheme = { scheme: colorSchemeFromSeed(0xff6750a4, true) };
const RED = "#FF0000FF";

const text = (id: string): PaintNode => ({ id, type: "Text", props: { data: "a" } });
const icon = (id: string): PaintNode => ({
  id,
  type: "Icon",
  props: { icon: { set: "material", name: "star" } },
});
const acts = { onChanged: [{ action: "x" }] };

/** A tile with every slot, painted. */
function tile(type: string, props: Record<string, unknown>, events: unknown = acts, on: PaintTheme = theme) {
  const node: PaintNode = {
    id: "t",
    type,
    props,
    events,
    slots: { leading: icon("l"), title: text("a"), subtitle: text("b"), trailing: text("e") },
  };
  const rects = new Map(["t", "l", "a", "b", "e"].map((id) => [id, { x: 0, y: 0, w: 360, h: 72 }]));
  rects.set("t#control", { x: 300, y: 16, w: 60, h: 40 });
  const out = paintTree(node, rects, on);
  return {
    title: out.get("a")?.textColor,
    subtitle: out.get("b")?.textColor,
    trailing: out.get("e")?.textColor,
    icon: out.get("l")?.icon?.color,
    boxes: out.get("t")?.boxes ?? [],
  };
}

describe("[STU-005] a list tile's colours by state (ListTile.build, _LisTileDefaultsM3)", () => {
  test("enabled: the title in onSurface, the rest in onSurfaceVariant, no surface", () => {
    const t = tile("ListTile", {});
    expect(t.title).toBe(roleColor(theme, "onSurface"));
    expect(t.subtitle).toBe(roleColor(theme, "onSurfaceVariant"));
    expect(t.trailing).toBe(roleColor(theme, "onSurfaceVariant"));
    expect(t.icon).toBe(roleColor(theme, "onSurfaceVariant"));
    expect(t.boxes).toEqual([]);
  });

  test("textColor and iconColor colour the texts and the icons", () => {
    const t = tile("ListTile", { textColor: RED, iconColor: "#00FF00FF" });
    expect([t.title, t.subtitle, t.trailing, t.icon]).toEqual([0xff0000ff, 0xff0000ff, 0xff0000ff, 0x00ff00ff]);
  });

  test("selected: the scheme's primary, or selectedColor", () => {
    const t = tile("ListTile", { selected: true, textColor: RED });
    expect([t.title, t.subtitle, t.icon]).toEqual(Array(3).fill(roleColor(theme, "primary")));
    expect(tile("ListTile", { selected: true, selectedColor: RED }).title).toBe(0xff0000ff);
  });

  test("disabled: ThemeData.disabledColor, whatever colour is given", () => {
    const t = tile("ListTile", { enabled: false, textColor: RED, iconColor: RED, selected: true });
    expect([t.title, t.subtitle, t.trailing, t.icon]).toEqual(Array(4).fill(0x00000061));
    expect(tile("ListTile", { enabled: false }, {}, dark).title).toBe(0xffffff62);
  });

  test("a switch tile without onChanged is grey; a checkbox tile follows enabled, then onChanged", () => {
    expect(tile("SwitchListTile", { value: true }, {}).title).toBe(0x00000061);
    expect(tile("CheckboxListTile", {}, {}).title).toBe(0x00000061);
    expect(tile("CheckboxListTile", { enabled: true }, {}).title).toBe(roleColor(theme, "onSurface"));
    expect(tile("RadioListTile", { enabled: false }).title).toBe(0x00000061);
  });

  test("a selected control tile takes its control's active colour, else secondary", () => {
    expect(tile("SwitchListTile", { selected: true }).title).toBe(roleColor(theme, "secondary"));
    expect(tile("SwitchListTile", { selected: true, activeThumbColor: RED }).title).toBe(0xff0000ff);
    expect(tile("CheckboxListTile", { selected: true, activeColor: RED }).title).toBe(0xff0000ff);
  });

  test("tileColor and selectedTileColor fill the tile in its shape", () => {
    const shape = { kind: "roundedRectangle", borderRadius: { all: 12 }, side: { color: RED, width: 2 } };
    const [box] = tile("ListTile", { tileColor: RED, shape }).boxes;
    expect(box).toMatchObject({ x: 0, y: 0, w: 360, h: 72, fill: 0xff0000ff, radii: [12, 12, 12, 12] });
    expect(box?.border).toEqual({ kind: "all", side: { color: 0xff0000ff, width: 2 } });
    expect(tile("ListTile", { tileColor: RED, selected: true }).boxes).toEqual([]);
    expect(tile("ListTile", { selectedTileColor: RED, selected: true }).boxes[0]?.fill).toBe(0xff0000ff);
  });

  test("a text style given whole without a colour draws in white, one from a token does not", () => {
    expect(tile("ListTile", { titleTextStyle: { fontSize: 20 } }).title).toBe(0xffffffff);
    expect(tile("ListTile", { titleTextStyle: { $token: "typography.titleLarge" } }).title).toBe(
      roleColor(theme, "onSurface"),
    );
    expect(tile("ListTile", { subtitleTextStyle: { color: RED } }).subtitle).toBe(0xff0000ff);
    expect(tile("ListTile", { leadingAndTrailingTextStyle: { color: RED } }).trailing).toBe(0xff0000ff);
  });

  test("checkboxScaleFactor scales the box about its middle", () => {
    const plain = tile("CheckboxListTile", {}).boxes.at(-1);
    const big = tile("CheckboxListTile", { checkboxScaleFactor: 2 }).boxes.at(-1);
    expect(big?.w).toBe((plain?.w ?? 0) * 2);
    expect((big?.x ?? 0) + (big?.w ?? 0) / 2).toBe((plain?.x ?? 0) + (plain?.w ?? 0) / 2);
  });
});

describe("[STU-005] an expansion tile as it starts (ExpansionTile, _ExpansionTileDefaultsM3)", () => {
  test("collapsed: onSurface texts, onSurfaceVariant icons, no surface", () => {
    const t = tile("ExpansionTile", { textColor: RED, iconColor: RED }, {});
    expect([t.title, t.subtitle]).toEqual(Array(2).fill(roleColor(theme, "onSurface")));
    expect(t.icon).toBe(roleColor(theme, "onSurfaceVariant"));
    expect(t.boxes).toEqual([]);
  });

  test("open: textColor, primary icons, lines of the divider colour above and below", () => {
    const t = tile("ExpansionTile", { initiallyExpanded: true, textColor: RED });
    expect(t.title).toBe(0xff0000ff);
    expect(t.icon).toBe(roleColor(theme, "primary"));
    const side = { color: roleColor(theme, "outline"), width: 1 };
    expect(t.boxes[0]?.border).toEqual({ kind: "sides", top: side, bottom: side });
  });

  test("its colours and shape follow collapsed and open", () => {
    const props = { collapsedTextColor: RED, collapsedIconColor: RED, collapsedBackgroundColor: RED };
    const t = tile("ExpansionTile", { ...props, collapsedShape: { kind: "stadium" } });
    expect([t.title, t.icon, t.boxes[0]?.fill]).toEqual(Array(3).fill(0xff0000ff));
    expect(t.boxes[0]?.radii).toEqual([36, 36, 36, 36]);
    expect(tile("ExpansionTile", { enabled: false, textColor: RED }).title).toBe(0x00000061);
  });
});
