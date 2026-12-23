// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import {
  dynamicAssetsOf,
  dynamicMediaOf,
  listAssetRecipe,
  playableAssets,
  playedKinds,
  withDynamicAssets,
} from "./dynamic-assets.ts";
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

  test("[AST-005] the media the plugin lists, each to its media type; images and unknown keys are left out", () => {
    const media = doc({
      kind: "assetIndex",
      assets: [
        { id: "a-clip", key: "clip", file: "media/clip.mp4", mediaType: "video/mp4" },
        { id: "a-steps", key: "steps", file: "media/steps.mp3", mediaType: "audio/mpeg" },
        { id: "a-meter", key: "meter", file: "motion/meter.riv", mediaType: "application/riv" },
        { id: "a-logo", key: "logo", file: "images/logo.png", mediaType: "image/png" },
      ],
    });
    const plugin = doc({
      kind: "plugin",
      dynamicAssets: [{ key: "clip" }, { key: "steps" }, { key: "meter" }, { key: "logo" }, { key: "gone" }],
    });
    expect([...dynamicMediaOf([plugin], [media])]).toEqual([
      ["clip", "video/mp4"],
      ["steps", "audio/mpeg"],
      ["meter", "application/riv"],
    ]);
  });

  test("[AST-005] a media widget's asset:<key> of a listed asset it plays is kept; any other key draws its error state", () => {
    const node = (id: string, type: string, url: unknown) => ({ id, type, props: { url, autoplay: true } });
    const media = new Map([
      ["clip", "video/mp4"],
      ["steps", "audio/mpeg"],
    ]);
    const root = {
      id: "col",
      type: "Column",
      children: [
        node("v1", "VideoPlayer", "asset:clip"),
        node("v2", "VideoPlayer", "asset:steps"),
        node("a1", "AudioPlayer", "asset:steps"),
        node("a2", "AudioPlayer", "asset:gone"),
        node("v3", "VideoPlayer", "https://example.com/a.mp4"),
      ],
    } as unknown as Node;
    const drawn = withDynamicAssets(root, new Map(), media) as unknown as { children: { props: { url: string } }[] };
    expect(drawn.children.map((c) => c.props.url)).toEqual([
      "asset:clip",
      "",
      "asset:steps",
      "",
      "https://example.com/a.mp4",
    ]);
    // Nothing but the url changes, and a tree whose media all play is kept as it is.
    expect(drawn.children[1]).toEqual({ id: "v2", type: "VideoPlayer", props: { url: "", autoplay: true } } as never);
    const fine = { id: "v", type: "VideoPlayer", props: { url: "asset:clip" } } as unknown as Node;
    expect(withDynamicAssets(fine, new Map(), media)).toBe(fine);
  });

  test("a tree without an asset: source is kept as it is", () => {
    const root: Node = { id: "t", type: "Text", props: { data: "hi" } };
    expect(withDynamicAssets(root, new Map([["listing-1", "a-listing"]]))).toBe(root);
    expect(withDynamicAssets(undefined, new Map())).toBeUndefined();
  });

  test("[AST-005] a picker offers the files every chosen widget plays, and lists a chosen one once (E-A-x2-02)", () => {
    expect(playedKinds(["AudioPlayer"], "url")).toEqual(["audio/mpeg", "audio/mp4"]);
    expect(playedKinds(["RiveView", "RiveView"], "url")).toEqual(["application/riv"]);
    expect(playedKinds(["VideoPlayer", "AudioPlayer"], "url")).toEqual([]);
    expect(playedKinds(["VideoPlayer", "Image"], "url")).toEqual([]);
    expect(playedKinds(["VideoPlayer"], "semanticLabel")).toEqual([]);
    expect(playedKinds([], "url")).toEqual([]);

    const app = doc({
      kind: "assetIndex",
      assets: [
        { id: "a-steps", key: "steps", file: "media/steps.mp3", mediaType: "audio/mpeg" },
        { id: "a-clip", key: "clip", file: "media/clip.mp4", mediaType: "video/mp4" },
      ],
    });
    expect(playableAssets([app], ["video/mp4"])).toEqual([
      { id: "a-clip", key: "clip", file: "media/clip.mp4", mediaType: "video/mp4" },
    ]);

    const plugin: Record<string, unknown> = { kind: "plugin" };
    listAssetRecipe("clip")(plugin);
    listAssetRecipe("steps")(plugin);
    listAssetRecipe("clip")(plugin);
    expect(plugin["dynamicAssets"]).toEqual([{ key: "clip" }, { key: "steps" }]);
  });
});
