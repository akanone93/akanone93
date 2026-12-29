// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { createClient } from "@connectrpc/connect";
import { AssetService } from "@plux/api";
import { frameId, type ScreenStyle } from "@plux/canvas";
import { useQuery } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { useApp } from "../../lib/use-app.tsx";
import { type PlacedScreen, screenDocuments } from "../plugin-canvas/scene.ts";
import { assetRefsOf, type ImageAsset, loadAssetImages } from "../plugin-canvas/screen-images.ts";
import type { Box } from "../plugin-canvas/select/geometry.ts";
import { indexNodes, itemIdOf } from "../plugin-canvas/select/tree.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import { readImage } from "../plugin-canvas/thumbnails.ts";
import { nodeBox } from "../plugin-canvas/use-canvas-interaction.tsx";
import type { Shown } from "./assistant.ts";

/** One version of a screen to draw. */
export interface ScreenVersion {
  readonly side: Shown;
  readonly screen: PlacedScreen;
  readonly style: ScreenStyle;
}

/** A drawn screen. */
export interface Picture {
  /** An object URL of its PNG. */
  readonly url: string;
  /** Its size in the screen's own pixels. */
  readonly width: number;
  readonly height: number;
  /** Where each of the asked nodes stands on it, as parts of its width and height. */
  readonly marks: ReadonlyMap<string, Box>;
}

const ORIGIN = { x: 0, y: 0 };

/** Lays the screen out, gives it its images and draws it `pixels` wide; undefined when it cannot be drawn. */
async function draw(
  surface: CanvasSurface,
  { screen, style }: ScreenVersion,
  images: (root: unknown) => Promise<{ key: string; bytes: Uint8Array }[]>,
  marked: readonly string[],
  pixels: number,
): Promise<(Omit<Picture, "url"> & { readonly png: Uint8Array }) | undefined> {
  await surface.layoutScreens(screenDocuments([{ ...screen, at: ORIGIN }]), style);
  const loaded = await images(screen.root);
  if (loaded.length > 0) {
    surface.setImages?.(loaded);
  }
  const png = await surface.thumbnail?.(frameId(screen.id), pixels, true);
  const frame = surface.boundsOf?.(frameId(screen.id));
  if (png === undefined || png === null || frame === undefined) {
    return undefined;
  }
  const [width, height] = [frame.r - frame.l, frame.b - frame.t];
  const index = indexNodes([screen.root]);
  const marks = new Map<string, Box>();
  for (const id of marked) {
    const b = nodeBox(id, index, (n) => surface.boundsOf?.(itemIdOf(screen.id, n)));
    if (b !== undefined) {
      const [l, r] = [(b.l - frame.l) / width, (b.r - frame.l) / width];
      marks.set(id, { l, r, t: (b.t - frame.t) / height, b: (b.b - frame.t) / height });
    }
  }
  return { png, width, height, marks };
}

/**
 * The versions of a screen drawn by the canvas's own layout and renderer (STU-005), each to a picture `pixels` wide,
 * with where the `marked` nodes stand on it. One surface draws them one after the other; it and the pictures are
 * released when the versions change or the comparison closes.
 */
export function useScreenPictures(
  appId: string,
  versions: readonly ScreenVersion[],
  marked: readonly string[],
  pixels: number,
  createSurface: () => CanvasSurface,
): ReadonlyMap<Shown, Picture> {
  const { session } = useApp();
  const [pictures, setPictures] = useState<ReadonlyMap<Shown, Picture>>(new Map());
  const assets = useQuery({
    queryKey: ["assets", appId],
    queryFn: async () => (await createClient(AssetService, session.transport).listAssets({ appId })).assets,
  });
  // The pictures wait for the list of images; without one the screens are drawn with placeholders.
  const listed: readonly ImageAsset[] | undefined = assets.isError ? [] : assets.data;
  useEffect(() => {
    setPictures(new Map());
    if (listed === undefined || versions.length === 0) {
      return undefined;
    }
    const surface = createSurface();
    const urls: string[] = [];
    const held = new Set<string>();
    let live = true;
    const images = async (root: unknown) => {
      const got = await loadAssetImages(listed, assetRefsOf(root), (url) => readImage(session, url), held);
      for (const i of got) {
        held.add(i.key);
      }
      return got;
    };
    void (async () => {
      for (const v of versions) {
        const drawn = await draw(surface, v, images, marked, pixels);
        if (!live) {
          return;
        }
        if (drawn !== undefined) {
          const { png, ...rest } = drawn;
          const url = URL.createObjectURL(new Blob([png as Uint8Array<ArrayBuffer>], { type: "image/png" }));
          urls.push(url);
          setPictures((was) => new Map(was).set(v.side, { ...rest, url }));
        }
      }
    })();
    return () => {
      live = false;
      surface.dispose();
      for (const url of urls) {
        URL.revokeObjectURL(url);
      }
    };
  }, [listed, versions, marked, pixels, createSurface, session]);
  return pictures;
}
