// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";

afterEach(cleanup);

const plugin = {
  kind: "plugin",
  path: "plugin.json",
  json: { id: "pl", kind: "plugin", entryPage: "home", pages: ["home"] },
};
const home = {
  kind: "page",
  path: "pages/home.page.json",
  json: {
    id: "home",
    key: "home",
    route: "home",
    kind: "page",
    pageKind: "screen",
    root: { id: "home-root", children: [] },
  },
};
const surface = (): CanvasSurface => ({
  layoutScreens: (docs) => Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 }))),
  setViewport: () => undefined,
  setPaused: () => undefined,
  pan: () => undefined,
  zoomAbout: () => undefined,
  viewport: { x: 0, y: 0, zoom: 1 },
  dispose: () => undefined,
});

describe("a plugin's USSD settings", () => {
  // Verifies: STU-138.
  test("enables the channel, leaves a page out and marks a page for the channel only [STU-138]", async () => {
    let edit: EditSession | undefined;
    renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
      documents: [plugin, home],
      permissions: ["plugin.edit"],
      surface,
      editor: (e) => (edit = e),
    });
    const content = (path: string) => edit?.store.getState().docs[path]?.content;
    const on = await screen.findByRole("switch", { name: "Offer on USSD" }, { timeout: 10_000 });
    await waitFor(() => expect(on.matches("[aria-disabled=true], [data-disabled]")).toBe(false));
    fireEvent.click(on);
    await waitFor(() => expect(content(plugin.path)).toMatchObject({ channels: { ussd: { enabled: true } } }));
    fireEvent.click(await screen.findByRole("switch", { name: "Leave home out" }));
    await waitFor(() => expect(content(home.path)).toMatchObject({ channels: { ussd: { exclude: true } } }));
    fireEvent.click(screen.getByRole("switch", { name: "Show home on USSD only" }));
    await waitFor(() => expect(content(home.path)).toMatchObject({ channels: { ussd: { only: true } } }));
  }, 30_000);
});
