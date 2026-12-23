// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, mock, test } from "bun:test";
import { assetRefsOf, type ImageAsset, imageUrlOf, loadAssetImages, pickableImages } from "./screen-images.ts";

const asset = (id: string, mediaType: string, variants: ImageAsset["variants"]): ImageAsset => ({
  id,
  mediaType,
  variants,
});
const form = (kind: string, density: number, url: string) => ({ kind, density, artifact: { urls: [url] } });

describe("[AST-002] the images the canvas loads", () => {
  test("the assets a tree names, anywhere in it", () => {
    const tree = [
      { type: "Image", props: { source: { asset: { $asset: "a" } } } },
      {
        type: "CircleAvatar",
        props: { backgroundImage: { asset: { $asset: "b" } } },
        children: [{ x: { $asset: "a" } }],
      },
    ];
    expect([...assetRefsOf(tree)].sort()).toEqual(["a", "b"]);
  });

  test("a raster form CanvasKit decodes, PNG first at the highest density; an SVG's stored file", () => {
    const photo = asset("p", "image/jpeg", [
      form("avif", 2, "/avif"),
      form("webp", 2, "/webp2"),
      form("png", 1, "/png1"),
      form("png", 3, "/png3"),
    ]);
    expect(imageUrlOf(photo)).toBe("/png3");
    expect(imageUrlOf(asset("o", "image/jpeg", [form("original", 0, "/orig")]))).toBe("/orig");
    const svg = asset("v", "image/svg+xml", [form("vector", 0, "/vec"), form("original", 0, "/svg")]);
    expect(imageUrlOf(svg)).toBe("/svg");
    expect(imageUrlOf(asset("f", "font/ttf", [form("original", 0, "/font")]))).toBeUndefined();
  });

  test("only the named images the canvas lacks are fetched, under their asset keys; a failed fetch is left out", async () => {
    const assets = [
      asset("a", "image/png", [form("png", 1, "/a")]),
      asset("b", "image/png", [form("png", 1, "/b")]),
      asset("c", "image/png", [form("png", 1, "/c")]),
    ];
    const fetchBytes = mock(async (url: string) => (url === "/c" ? null : new Uint8Array([1])));
    const got = await loadAssetImages(assets, new Set(["a", "b", "c"]), fetchBytes, new Set(["asset:b"]));
    expect(got).toEqual([{ key: "asset:a", bytes: new Uint8Array([1]) }]);
    expect(fetchBytes.mock.calls.map((c) => c[0])).toEqual(["/a", "/c"]);
  });

  test("an SVG is drawn to a PNG before the canvas gets it; one the browser cannot draw is left out", async () => {
    const assets = [
      asset("s", "image/svg+xml", [form("vector", 0, "/s.vec"), form("original", 0, "/s.svg")]),
      asset("t", "image/svg+xml", [form("original", 0, "/t.svg")]),
    ];
    const fetchBytes = mock(async (url: string) => new TextEncoder().encode(url));
    const rasterise = mock(async (svg: Uint8Array) =>
      new TextDecoder().decode(svg) === "/s.svg" ? new Uint8Array([137, 80]) : null,
    );
    const got = await loadAssetImages(assets, new Set(["s", "t"]), fetchBytes, new Set(), rasterise);
    expect(got).toEqual([{ key: "asset:s", bytes: new Uint8Array([137, 80]) }]);
    expect(fetchBytes.mock.calls.map((c) => c[0])).toEqual(["/s.svg", "/t.svg"]);
  });
});

test("the image picker offers the app's images, not the ones Studio made itself (AST-002, STU-134)", () => {
  const asset = (id: string, name: string) => ({
    id,
    name,
    mediaType: "image/png",
    variants: [{ kind: "png", density: 1, artifact: { urls: [`/a/${id}`] } }],
  });
  const listed = [
    asset("1", "images/loaf.png"),
    asset("2", "thumbnails/page.png"),
    asset("3", "previews/slot.png"),
    asset("4", "l10n-context/key.png"),
  ];
  expect(pickableImages(listed as unknown as Parameters<typeof pickableImages>[0]).map((i) => i.name)).toEqual([
    "images/loaf.png",
  ]);
});
