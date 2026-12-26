// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import {
  assetBudget,
  assetFileLimit,
  assetUses,
  documentsNaming,
  replaceAssetRecipe,
  withKeyMoved,
} from "./asset-uses.ts";

const image = (id: string, asset: string) => ({ id, type: "Image", props: { source: { $asset: asset } } });

describe("PC-36 where assets are used and what they weigh [AST-001] [AST-003]", () => {
  test("each asset's uses: the widget and page, once per widget, slots and children included", () => {
    const pages = [
      {
        id: "p1",
        root: {
          id: "s",
          type: "Scaffold",
          slots: { body: { id: "c", type: "Column", children: [image("i1", "a"), image("i2", "b")] } },
        },
      },
      {
        id: "p2",
        root: { id: "av", type: "CircleAvatar", props: { image: { $asset: "a" }, fallback: { $asset: "a" } } },
      },
    ];
    const uses = assetUses(pages);
    expect(uses.get("a")).toEqual([
      { node: "i1", page: "p1" },
      { node: "av", page: "p2" },
    ]);
    expect(uses.get("b")).toEqual([{ node: "i2", page: "p1" }]);
    expect(uses.has("z")).toBe(false);
  });

  test("an asset used only in a Variant's arm is in use (build log row 335)", () => {
    const root = {
      id: "v",
      type: "Variant",
      experiment: "hero",
      control: image("c", "a"),
      variants: { photo: image("p", "b") },
    };
    const uses = assetUses([{ id: "pg", root }]);
    expect(uses.get("a")).toEqual([{ node: "c", page: "pg" }]);
    expect(uses.get("b")).toEqual([{ node: "p", page: "pg" }]);
  });

  test("a replacement moves every reference to the old asset and leaves the others", () => {
    const root = {
      id: "c",
      type: "Column",
      children: [image("i1", "a"), image("i2", "b"), { id: "l", props: { list: [{ $asset: "a" }] } }],
    };
    replaceAssetRecipe("a", "a2")(root);
    expect(JSON.stringify(root)).not.toContain('"a"');
    expect(
      assetUses([{ id: "p", root }])
        .get("a2")
        ?.map((u) => u.node),
    ).toEqual(["i1", "l"]);
    expect(
      assetUses([{ id: "p", root }])
        .get("b")
        ?.map((u) => u.node),
    ).toEqual(["i2"]);
  });

  const byKey = new Map([
    ["tone", "a"],
    ["tone-2", "b"],
    ["chime", "c"],
  ]);
  const player = (id: string, url: unknown) => ({ id, type: "AudioPlayer", props: { url } });

  test("a widget whose url names an asset by its key uses it, in an expression too (E-A-f7-01) [AST-005]", () => {
    const root = {
      id: "c",
      type: "Column",
      children: [
        player("p1", "asset:tone"),
        player("p2", { $expr: "state.late ? 'asset:tone-2' : 'asset:tone'" }),
        player("p3", "https://a.example/tone.mp3"),
        player("p4", "asset:unknown"),
      ],
    };
    const uses = assetUses([{ id: "pg", root }], byKey);
    expect(uses.get("a")).toEqual([
      { node: "p1", page: "pg", byKey: true },
      { node: "p2", page: "pg", byKey: true },
    ]);
    expect(uses.get("b")).toEqual([{ node: "p2", page: "pg", byKey: true }]);
    expect([...uses.keys()]).toEqual(["a", "b"]);
  });

  test("a key the plugin lists for its expressions is a use, unless a widget already names it (E-A-f7-01) [AST-004]", () => {
    const plugin = { kind: "plugin", dynamicAssets: [{ key: "tone" }, { key: "chime" }, { key: "gone" }] };
    const uses = assetUses([{ id: "pg", root: player("p1", "asset:tone") }], byKey, plugin);
    expect(uses.get("a")).toEqual([{ node: "p1", page: "pg", byKey: true }]);
    expect(uses.get("c")).toEqual([{ byKey: true }]);
    expect(uses.size).toBe(2);
  });

  test("other documents name an asset by its ID, by an asset: url or in dynamicAssets (E-A-f7-01) [AST-004]", () => {
    const doc = (path: string, json: unknown) => ({
      kind: "page",
      path,
      content: new TextEncoder().encode(JSON.stringify(json)),
    });
    const places = documentsNaming(
      [
        doc("a/pages/x.page.json", { root: image("i", "id-a") }),
        doc("b/pages/y.page.json", { root: player("p", "asset:tone") }),
        doc("b/plugin.json", { key: "chime", dynamicAssets: [{ key: "tone" }] }),
        doc("c/pages/z.page.json", { root: player("p", "asset:tone-2") }),
      ],
      new Map([
        ["tone", "id-a"],
        ["tone-2", "id-b"],
        ["chime", "id-c"],
      ]),
    );
    expect(places("id-a")).toEqual(["a/pages/x.page.json", "b/pages/y.page.json", "b/plugin.json"]);
    expect(places("id-b")).toEqual(["c/pages/z.page.json"]);
    // A document's own key names no asset.
    expect(places("id-c")).toEqual([]);
  });

  test("a replacement takes the old file's key in the asset index, so every use by key shows it (E-A-f7-01) [AST-005]", () => {
    const index = {
      kind: "assetIndex",
      assets: [
        { id: "a", key: "tone", file: "media/tone.mp3" },
        { id: "b", key: "bell", file: "media/bell.mp3", delivery: "onDemand" },
        { id: "c", key: "chime", file: "media/chime.mp3" },
      ],
    };
    expect(withKeyMoved(index, "a", "b")).toEqual({
      kind: "assetIndex",
      assets: [
        { id: "a", key: "bell", file: "media/tone.mp3" },
        { id: "b", key: "tone", file: "media/bell.mp3", delivery: "onDemand" },
        { id: "c", key: "chime", file: "media/chime.mp3" },
      ],
    });
    // The same file uploaded again keeps its entry; an asset the index lacks moves nothing.
    expect(withKeyMoved(index, "a", "a")).toBeUndefined();
    expect(withKeyMoved(index, "a", "z")).toBeUndefined();
  });

  test("the plugin's used assets against plugin.assetBytes: a warning from 80 %, over it fails publish", () => {
    const mb = 1024 * 1024;
    const assets = [
      { id: "a", size: 15 * mb },
      { id: "b", size: 2 * mb },
      { id: "c", size: 9 * mb },
    ];
    expect(assetBudget(assets, new Set(["a"]))).toEqual({ total: 15 * mb, limit: 20 * mb, state: "within" });
    expect(assetBudget(assets, new Set(["a", "b"])).state).toBe("warning");
    expect(assetBudget(assets, new Set(["a", "c"])).state).toBe("over");
    expect(assetFileLimit()).toBe(10 * mb);
  });
});
