// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { createClient } from "@connectrpc/connect";
import { type Asset, AssetService } from "@plux/api";
import { assetImageKey } from "@plux/canvas";
import { useQuery } from "@tanstack/react-query";
import { useParams } from "@tanstack/react-router";
import { useEffect, useMemo, useRef } from "react";
import { type AssetForms, formUrl, isSvg, previewUrlOf } from "../../lib/asset-forms.ts";
import { rasteriseSvg } from "../../lib/svg-raster.ts";
import { useApp } from "../../lib/use-app.tsx";
import { isGenerated } from "../panels/assets-tab.tsx";
import type { CanvasSurface } from "./surface.ts";

/** The slice of an asset the canvas reads to load its image. */
export type ImageAsset = Pick<Asset, "id"> & AssetForms;

/** Every app asset a tree names: the `{"$asset": id}` values anywhere in it (an `Image`'s or an avatar's source). */
export function assetRefsOf(value: unknown, out: Set<string> = new Set()): Set<string> {
  if (Array.isArray(value)) {
    for (const v of value) {
      assetRefsOf(v, out);
    }
  } else if (typeof value === "object" && value !== null) {
    const record = value as Record<string, unknown>;
    if (typeof record["$asset"] === "string") {
      out.add(record["$asset"]);
    }
    for (const v of Object.values(record)) {
      assetRefsOf(v, out);
    }
  }
  return out;
}

/**
 * The URL the canvas loads an image asset from: a raster form CanvasKit decodes — PNG, then WebP, then the original
 * file when it is a raster image — at the highest density; an SVG's original file, which the browser draws for it
 * (`rasteriseSvg`); none for a file that is not an image.
 */
export function imageUrlOf(asset: AssetForms): string | undefined {
  if (isSvg(asset)) {
    return formUrl(asset, ["original"]);
  }
  return asset.mediaType.startsWith("image/") ? formUrl(asset, ["png", "webp", "original"]) : undefined;
}

/**
 * Fetches the images of `ids` the canvas does not hold yet (`have`), an SVG drawn to a PNG by `rasterise`; an asset
 * that cannot be loaded is left out.
 */
export async function loadAssetImages(
  assets: readonly ImageAsset[],
  ids: ReadonlySet<string>,
  fetchBytes: (url: string) => Promise<Uint8Array | null>,
  have: ReadonlySet<string>,
  rasterise: (svg: Uint8Array) => Promise<Uint8Array | null> = rasteriseSvg,
): Promise<{ key: string; bytes: Uint8Array }[]> {
  const out: { key: string; bytes: Uint8Array }[] = [];
  for (const asset of assets) {
    const key = assetImageKey(asset.id);
    const url = ids.has(asset.id) && !have.has(key) ? imageUrlOf(asset) : undefined;
    const fetched = url === undefined ? null : await fetchBytes(url).catch(() => null);
    const bytes = fetched !== null && isSvg(asset) ? await rasterise(fetched).catch(() => null) : fetched;
    if (bytes !== null) {
      out.push({ key, bytes });
    }
  }
  return out;
}

async function fetchBytes(url: string): Promise<Uint8Array | null> {
  const res = await fetch(url);
  return res.ok ? new Uint8Array(await res.arrayBuffer()) : null;
}

/**
 * Gives the canvas the images the screens show (AST-002): the app's image assets their `Image`s and avatars name, and
 * the `listed` ones the plugin's expressions may choose (AST-004), fetched from the asset's processed forms (an SVG's
 * stored file, drawn by the browser) once per canvas, after it has laid out `laidOut` screens. An image that cannot be
 * fetched stays a placeholder.
 */
export function useScreenImages(
  app: string | undefined,
  surface: () => CanvasSurface | null,
  roots: readonly unknown[],
  laidOut: number,
  listed: readonly string[] = [],
): void {
  const appId = app ?? "";
  const { session } = useApp();
  const client = useMemo(() => createClient(AssetService, session.transport), [session.transport]);
  const stored = useQuery({
    queryKey: ["assets", appId],
    enabled: appId !== "",
    queryFn: async () => (await client.listAssets({ appId })).assets,
  });
  const ids = useMemo(() => assetRefsOf(roots, new Set(listed)), [roots, listed]);
  const loaded = useRef(new WeakMap<CanvasSurface, Set<string>>());
  useEffect(() => {
    const target = surface();
    // The canvas holds the images once it has laid the screens out (`laidOut` of them).
    if (target?.setImages === undefined || stored.data === undefined || ids.size === 0 || laidOut === 0) {
      return;
    }
    const have = loaded.current.get(target) ?? new Set<string>();
    loaded.current.set(target, have);
    let current = true;
    void loadAssetImages(stored.data, ids, fetchBytes, have).then((images) => {
      if (current && images.length > 0) {
        target.setImages?.(images);
        for (const i of images) {
          have.add(i.key);
        }
      }
    });
    return () => {
      current = false;
    };
  }, [surface, stored.data, ids, laidOut]);
}

type PickableImage = { readonly id: string; readonly name: string; readonly url: string };

/**
 * The images of an app's assets a person may choose: those with a preview, without the screen thumbnails, slot
 * previews and translation shots Studio stores as assets itself.
 */
export function pickableImages(assets: readonly (ImageAsset & Pick<Asset, "name">)[]): readonly PickableImage[] {
  return assets.flatMap((a) => {
    const url = isGenerated(a.name) ? undefined : previewUrlOf(a);
    return url === undefined ? [] : [{ id: a.id, name: a.name, url }];
  });
}

/** The app's image assets, SVGs among them, with the URL of each one's preview, for the image picker. */
export function useAppImages(): readonly PickableImage[] | null {
  const { session } = useApp();
  const { app } = useParams({ strict: false }) as { app?: string };
  const client = useMemo(() => createClient(AssetService, session.transport), [session.transport]);
  const listed = useQuery({
    queryKey: ["assets", app ?? ""],
    enabled: app !== undefined,
    queryFn: async () => (await client.listAssets({ appId: app ?? "" })).assets,
  });
  return useMemo(() => (listed.data === undefined ? null : pickableImages(listed.data)), [listed.data]);
}
