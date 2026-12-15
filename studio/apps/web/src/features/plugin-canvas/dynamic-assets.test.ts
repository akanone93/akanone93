// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { dynamicAssetsOf, withDynamicAssets } from "./dynamic-assets.ts";
import type { Node } from "./plugin-model.ts";

const doc = (json: unknown) => ({ kind: "", content: new TextEncoder().encode(JSON.stringify(json)) });

const index = doc({
  kind: "assetIndex",
  assets: [
    { id: "a-listing", key: "listing-1", file: "images/listing-1.webp", mediaType: "image/webp" },
    { id: "a-logo", key: "logo", file: "images/logo.png", mediaType: "image/png" },
    { id: "a-mark", key: "mark", file: "icons/mark.svg", mediaType: "image/svg+xml" },
  ],
});

describe("[AST-004] images named by data on the canvas", () => {
  test("the keys the plugin lists, each to its raster image; a key the index lacks or an SVG is left out", () => {
    const plugin = doc({
      kind: "plugin",
      dynamicAssets: [{ key: "listing-1" }, { key: "missing" }, { key: "mark" }],
    });
    // Another plugin's list is not this plugin's.
    const other = doc({ kind: "plugin", dynamicAssets: [{ key: "logo" }] });
    expect([...dynamicAssetsOf([plugin], [index, other])]).toEqual([["listing-1", "a-listing"]]);
    expect(dynamicAssetsOf([doc({ kind: "plugin" })], [index]).size).toBe(0);
  });

  test("an image source asset:<key> of a listed key draws its asset; any other key draws no picture", () => {
    const image = (id: string, source: unknown) => ({ id, type: "Image", props: { source } });
    const tree = (sources: readonly unknown[], images: readonly unknown[]) => ({
      id: "col",
      type: "Column",
      children: [
        ...sources.map((source, i) => image(`i${i}`, source)),
        { id: "g", type: "ImageGallery", props: { images } },
      ],
    });
    const root = tree(
      [{ url: "asset:listing-1", thumbHash: "x" }, { url: "asset:logo" }, { url: "https://example.com/a.png" }],
      [{ url: "asset:listing-1" }, { url: "asset:nothing" }],
    ) as unknown as Node;
    expect(withDynamicAssets(root, new Map([["listing-1", "a-listing"]]))).toEqual(
      tree(
        [{ asset: { $asset: "a-listing" }, thumbHash: "x" }, {}, { url: "https://example.com/a.png" }],
        [{ asset: { $asset: "a-listing" } }, {}],
      ) as unknown as Node,
    );
  });

  test("a tree without an asset: source is kept as it is", () => {
    const root: Node = { id: "t", type: "Text", props: { data: "hi" } };
    expect(withDynamicAssets(root, new Map([["listing-1", "a-listing"]]))).toBe(root);
    expect(withDynamicAssets(undefined, new Map())).toBeUndefined();
  });
});
