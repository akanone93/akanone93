// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, waitFor } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import type { EditSession } from "./edit-session.ts";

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

// Build log row 339: `make studio-dev` and the e2e walks run a development build, where React's StrictMode mounts
// every effect, runs its cleanup and mounts it again on the same objects; every edit there was undone with "the
// editing lock is held elsewhere".
describe("the plugin editor in a development build (StrictMode)", () => {
  test("an edit takes the lock once, is saved and stays", async () => {
    let edit: EditSession | undefined;
    const sent: NonNullable<Parameters<typeof renderApp>[1]>["sent"] = [];
    const acquired: NonNullable<Parameters<typeof renderApp>[1]>["acquired"] = [];
    renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
      documents: [plugin, home],
      surface,
      sent,
      acquired,
      editor: (e) => (edit = e),
      strict: true,
    });
    await waitFor(() => expect(edit?.store.getState().docs[home.path]).toBeDefined(), { timeout: 10_000 });
    edit?.edit(home.path, (d) => {
      (d as { route: string }).route = "start";
    });
    await waitFor(() => expect(sent.map((s) => s.path)).toEqual([home.path]), { timeout: 10_000 });
    expect(acquired).toEqual([{ pluginId: "pl", scope: "" }]);
    // Confirmed by the server and not undone.
    await waitFor(() => expect(edit?.store.getState().docs[home.path]?.waiting).toBe(0));
    expect(edit?.store.getState().docs[home.path]?.content).toMatchObject({ route: "start" });
  }, 30_000);
});
