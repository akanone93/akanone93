// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { colorSchemeFromSeed } from "../index.ts";
import { withImpliedButtons } from "../widgets/implied.ts";
import { appBarForeground, appBarPaint, fade } from "./app-bar.ts";
import { tinted } from "./chips.ts";
import { type PaintTheme, roleColor } from "./paint.ts";

const theme: PaintTheme = { scheme: colorSchemeFromSeed(0xff6750a4, false) };
const r = { x: 0, y: 0, w: 360, h: 56 };
const box = (type: string, props: Record<string, unknown>) => appBarPaint({ type, props }, r, theme).boxes[0];

describe("[STU-005] app bars paint as AppBar and SliverAppBar do", () => {
  test("an elevated bar is tinted, and casts a shadow only in a shadow colour", () => {
    const tint = tinted(roleColor(theme, "surface"), roleColor(theme, "surfaceTint"), 4);
    expect(box("AppBar", { elevation: 4 })).toMatchObject({ fill: tint });
    expect(box("AppBar", { elevation: 4 })?.shadows).toBeUndefined();
    expect(box("AppBar", { elevation: 4, shadowColor: "#000000FF" })?.shadows?.length).toBeGreaterThan(0);
  });

  test("forceElevated draws a SliverAppBar as scrolled under, at elevation 3", () => {
    const under = tinted(roleColor(theme, "surfaceContainer"), roleColor(theme, "surfaceTint"), 3);
    expect(box("SliverAppBar", { forceElevated: true })?.fill).toBe(under);
    expect(box("SliverAppBar", { elevation: 8 })?.fill).toBe(roleColor(theme, "surface"));
  });

  test("shape, transparency and clip", () => {
    expect(box("AppBar", { shape: { kind: "stadium" } })?.radii).toEqual([28, 28, 28, 28]);
    expect(box("AppBar", { forceMaterialTransparency: true })).toBeUndefined();
    const bar = { type: "AppBar", slots: { title: { id: "t" } } };
    const tall = () => ({ x: 0, y: -10, w: 100, h: 76 });
    expect(appBarPaint(bar, r, theme, tall).clip).toEqual(r);
    expect(appBarPaint({ ...bar, props: { clipBehavior: "none" } }, r, theme, tall).clip).toBeUndefined();
    expect(appBarPaint(bar, r, theme, () => ({ x: 0, y: 10, w: 100, h: 28 })).clip).toBeUndefined();
  });

  test("the title takes titleTextStyle's colour, white when it has none; icons their theme's", () => {
    const of = (slot: string, props: Record<string, unknown>) => appBarForeground({ props }, slot, theme);
    expect(of("title", { titleTextStyle: { color: "#FF0000" } })?.text).toBe(0xff0000ff);
    expect(of("title", { titleTextStyle: { fontSize: 30 } })?.text).toBe(0xffffffff);
    expect(of("title", { toolbarTextStyle: { color: "#FF0000" } })?.text).toBe(roleColor(theme, "onSurface"));
    expect(of("actions", {})?.color).toBe(roleColor(theme, "onSurfaceVariant"));
    expect(of("leading", {})?.color).toBe(roleColor(theme, "onSurface"));
    expect(of("bottom", { foregroundColor: "#FF0000" })).toBeUndefined();
  });

  test("toolbarOpacity and bottomOpacity fade over Interval(0.25, 1, fastOutSlowIn)", () => {
    expect([fade(0.25), fade(1)]).toEqual([0, 1]);
    // fastOutSlowIn is past 0.75 at the middle of its range.
    expect(fade(0.625)).toBeGreaterThan(0.75);
    const bar = { type: "AppBar", props: { bottomOpacity: 0.625 } };
    expect(appBarPaint(bar, r, theme).slotOpacity?.["bottom"]).toBe(fade(0.625));
    const faded = appBarForeground({ props: { toolbarOpacity: 0.2 } }, "title", theme);
    expect((faded?.text ?? 1) & 0xff).toBe(0);
  });

  test("a scaffold's drawers give its bar menu buttons", () => {
    const bar = (props: Record<string, unknown>) =>
      withImpliedButtons({
        id: "s",
        type: "Scaffold",
        slots: {
          appBar: { id: "a", type: "AppBar", props },
          drawer: { id: "d", type: "Drawer" },
          endDrawer: { id: "e", type: "Drawer" },
        },
      });
    const slotsOf = (props: Record<string, unknown>) => {
      const found = bar(props)?.slots?.["appBar"] as { slots?: object } | undefined;
      return Object.keys(found?.slots ?? {});
    };
    expect(slotsOf({})).toEqual(["leading", "actions"]);
    expect(slotsOf({ automaticallyImplyLeading: false, automaticallyImplyActions: false })).toEqual([]);
  });
});
