// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { CanvasSurface } from "./surface.ts";

afterEach(cleanup);

const path = `/o/${orgA}/apps/app1/plugins/pl`;
const TONE = "media/tone.mp3";
const INDEX = "assets/index.json";

const surface = (): CanvasSurface => ({
  layoutScreens: (docs) => Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 }))),
  setViewport: () => undefined,
  pan: () => undefined,
  zoomAbout: () => undefined,
  viewport: { x: 0, y: 0, zoom: 1 },
  dispose: () => undefined,
});

/** A plugin whose page plays `url` and that lists the key `tone`, in an app with one sound of that key. */
function open(url: unknown) {
  const uploaded: string[] = [];
  const puts: { path: string; content: string; ifRevision: bigint }[] = [];
  const player = { id: "player", type: "AudioPlayer", props: { url, semanticLabel: "Tone" } };
  const tone = { id: "a-tone", key: "tone", file: TONE, mediaType: "audio/mpeg" };
  const bell = { id: "svg-0", key: "bell", file: "media/bell.mp3", mediaType: "audio/mpeg" };
  const documents = [
    {
      kind: "plugin",
      path: "plugin.json",
      json: { id: "pl", kind: "plugin", entryPage: "home", pages: ["home"], dynamicAssets: [{ key: "tone" }] },
    },
    {
      kind: "page",
      path: "pages/home.page.json",
      json: {
        id: "home",
        key: "home",
        route: "home",
        kind: "page",
        pageKind: "screen",
        root: { id: "home-root", slots: { body: { id: "home-body", type: "Column", children: [player] } } },
      },
    },
  ];
  renderApp(path, {
    permissions: ["plugin.edit"],
    pluginDocuments: { pl: documents },
    // The server lists an uploaded file in the asset index under a key of its own, and keeps what is written to it.
    get appDocuments() {
      const written = puts.findLast((p) => p.path === INDEX);
      const index = { kind: "assetIndex", assets: uploaded.length === 0 ? [tone] : [tone, bell] };
      return [
        { kind: "app", path: "app.json", json: { id: "app", kind: "app", key: "a", defaultLocale: "en" } },
        { kind: "assetIndex", path: INDEX, json: written === undefined ? index : JSON.parse(written.content) },
      ];
    },
    appsGrid: {
      apps: [],
      calls: [],
      assets: { app1: [{ id: "a-tone", name: TONE, mediaType: "audio/mpeg", url: "https://plux.example/v1/tone" }] },
    },
    security: { putDocuments: puts },
    uploaded,
    surface,
  });
  return { puts };
}

const card = () => screen.findByRole("button", { name: `Show the details of ${TONE}` }, { timeout: 15_000 });
const openAssets = async () => fireEvent.click(await screen.findByRole("tab", { name: "Assets" }, { timeout: 20_000 }));

describe("an asset named by its key in the Assets tab (E-A-f7-01) [AST-004] [AST-005]", () => {
  test("a media widget's asset: url is a use, and deleting the file says so", async () => {
    open("asset:tone");
    await openAssets();
    await waitFor(async () => expect((await card()).textContent).toContain("1 use"));
    fireEvent.click(screen.getByRole("button", { name: `Delete ${TONE}` }));
    expect((await screen.findByRole("alertdialog")).textContent).toContain("is shown by 1 widget of this plugin");
  });

  test("a key only listed in dynamicAssets is a use, and deleting the file names the list", async () => {
    open("https://a.example/x.mp3");
    await openAssets();
    await waitFor(async () => expect((await card()).textContent).toContain("1 use"));
    fireEvent.click(await card());
    // No widget names it, so there is none to select.
    expect(screen.queryByRole("button", { name: "Select its uses" }) === null).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: `Delete ${TONE}` }));
    expect((await screen.findByRole("alertdialog")).textContent).toContain("dynamicAssets");
  });

  test("Replace gives the new file the key, so the url and the listing show it", async () => {
    const { puts } = open("asset:tone");
    await openAssets();
    await waitFor(async () => expect((await card()).textContent).toContain("1 use"));
    fireEvent.click(await card());
    const file = new File([new Uint8Array([1, 2, 3])], "Bell.mp3", { type: "audio/mpeg" });
    fireEvent.change(screen.getByLabelText("Replace…", { selector: "input" }), { target: { files: [file] } });
    await waitFor(() => expect(puts.map((p) => p.path)).toEqual([INDEX]), { timeout: 10_000 });
    expect(JSON.parse(puts[0]?.content ?? "").assets).toMatchObject([
      { id: "a-tone", key: "bell" },
      { id: "svg-0", key: "tone" },
    ]);
    // The old file is free to delete now.
    await waitFor(async () => expect((await card()).textContent).toContain("Unused"), { timeout: 10_000 });
  });
});
