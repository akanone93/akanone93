// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import type { PlacedScreen } from "../plugin-canvas/scene.ts";
import { targetOf } from "./use-canvas-assistant.tsx";

const placed = (id: string, title: string) => ({ id, title, root: { id: `${id}-root` } }) as unknown as PlacedScreen;
const home = placed("home", "Home");
const cart = placed("cart", "Cart");
const screenOf = new Map([
  ["home-root", "home"],
  ["title", "home"],
  ["cart-root", "cart"],
  ["total", "cart"],
]);
const pathOf = new Map([
  ["home", "pages/home.page.json"],
  ["cart", "pages/cart.page.json"],
]);
const target = (selected: string[], screens = [home, cart]) => targetOf(selected, screens, screenOf, pathOf);

describe("[AI-010] what a change is about", () => {
  test("the selected widgets of a screen", () => {
    expect(target(["title"])).toEqual({
      document: "pages/home.page.json",
      nodeIds: ["title"],
      screen: "Home",
      spread: false,
    });
  });

  test("the whole screen when the screen itself is selected", () => {
    expect(target(["cart-root"])).toMatchObject({ document: "pages/cart.page.json", nodeIds: [], screen: "Cart" });
  });

  test("the only screen without a selection, and nothing when there are several", () => {
    expect(target([], [home])).toMatchObject({ document: "pages/home.page.json", nodeIds: [] });
    expect(target([])).toBeUndefined();
  });

  test("a selection over several screens is reported as one", () => {
    expect(target(["title", "total"])?.spread).toBe(true);
  });

  test("a screen without a document, such as one being made, is no target", () => {
    expect(targetOf(["title"], [home], screenOf, new Map())).toBeUndefined();
  });
});
