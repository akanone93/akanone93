// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, within } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";

afterEach(() => {
  cleanup();
  globalThis.localStorage?.clear();
});

test("[STU-014] the App pages menu of a canvas opens and links to the app's areas", async () => {
  const base = `/o/${orgA}/apps/app1`;
  renderApp(base, { permissions: ["app.read"] });
  fireEvent.click(await screen.findByRole("button", { name: "App pages" }, { timeout: 20_000 }));
  const menu = await screen.findByRole("menu", {}, { timeout: 10_000 });
  expect(within(menu).getByRole("group", { name: "App pages" })).toBeTruthy();
  expect(within(menu).getByRole("menuitem", { name: "Releases" }).getAttribute("href")).toBe(`${base}/releases`);
}, 40_000);
