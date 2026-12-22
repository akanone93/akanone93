// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { createRouterTransport } from "@connectrpc/connect";
import { AppSchema, AppService, AssetSchema, AssetService } from "@plux/api";
import { loadCanvasFonts } from "@plux/canvas";
import { createStudioI18n } from "@plux/i18n";
import { QueryClientProvider } from "@tanstack/react-query";
import { cleanup, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { createSession } from "../../lib/session.ts";
import { AppContextProvider } from "../../lib/use-app.tsx";
import { loadSourceCatalogue } from "../../test-harness.tsx";
import { useDeviceFonts } from "./device-fonts.ts";
import { useHostFonts } from "./host-fonts.ts";
import { useScreenImages } from "./screen-images.ts";
import type { CanvasSurface } from "./surface.ts";
import { readImage } from "./thumbnails.ts";

afterEach(cleanup);

/** A TrueType file with nothing but the `name` table that declares `family`. */
function ttf(family: string): Uint8Array<ArrayBuffer> {
  const text = [...family].flatMap((c) => [0, c.charCodeAt(0)]);
  const name = new Uint8Array(18 + text.length);
  const nv = new DataView(name.buffer);
  for (const [at, value] of [
    [2, 1],
    [4, 18],
    [6, 3],
    [8, 1],
    [10, 0x409],
    [12, 1],
    [14, text.length],
  ] as const) {
    nv.setUint16(at, value);
  }
  name.set(text, 18);
  const out = new Uint8Array(28 + name.length);
  const ov = new DataView(out.buffer);
  ov.setUint32(0, 0x00010000);
  ov.setUint16(4, 1);
  ov.setUint32(12, 0x6e616d65);
  ov.setUint32(20, 28);
  ov.setUint32(24, name.length);
  out.set(name, 28);
  return out;
}

const stored = (name: string) => `https://plux.example/v1/objects/assets/ab/${name}`;
const asset = (id: string, mediaType: string) =>
  create(AssetSchema, {
    id,
    name: id,
    mediaType,
    size: 60n,
    variants: [{ kind: "original", artifact: { urls: [stored(id)] } }],
  });

/** A canvas page's session: an app with a host font, a font asset and two images, and a store that checks who reads. */
function page(files: Readonly<Record<string, BlobPart>>) {
  const reads: string[] = [];
  const transport = createRouterTransport(({ service }) => {
    service(AppService, {
      getApp: () => ({
        app: create(AppSchema, {
          id: "app",
          hostFonts: [
            { family: "Host Sans", assetId: "host" },
            { family: "Host Mono", assetId: "gone" },
          ],
        }),
      }),
    });
    service(AssetService, {
      listAssets: () => ({
        assets: [
          asset("host", "font/ttf"),
          asset("gone", "font/ttf"),
          asset("brand", "font/ttf"),
          asset("photo", "image/png"),
          asset("lost", "image/png"),
        ],
      }),
    });
  });
  const session = createSession("/api", transport, async (url, init) => {
    const headers = new Headers(init.headers);
    const name = url.slice("/api/v1/objects/assets/ab/".length);
    reads.push(name);
    if (headers.get("X-CSRF-Token") !== "csrf-1" || headers.get("X-Plux-Organization") !== "org-1") {
      return new Response("", { status: 403 });
    }
    const body = files[name];
    return body === undefined ? new Response("404 page not found", { status: 404 }) : new Response(body);
  });
  session.setOrganization("org-1");
  session.setCsrfToken("csrf-1");
  const studio = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={session.queryClient}>
      <AppContextProvider value={{ session, studio }}>{children}</AppContextProvider>
    </QueryClientProvider>
  );
  return { reads, session, wrapper };
}

describe("what the canvas reads from the object store [DEP-041]", () => {
  test("its fonts reach it as bytes read with the session's headers, each file once; a missing one is noticed [STU-006]", async () => {
    const { reads, wrapper } = page({ host: ttf("Whatever"), brand: ttf("Brand Sans") });
    const { result } = renderHook(() => ({ host: useHostFonts("app"), device: useDeviceFonts("app") }), { wrapper });
    const [device, host] = await Promise.all([result.current.device(), result.current.host()]);
    const plain: string[] = [];
    const loaded = await loadCanvasFonts(
      { device, host, roboto: { family: "Roboto", url: "/assets/roboto.ttf" }, noto: [], sfPro: false },
      {
        fetchFont: async (url) => {
          plain.push(url);
          return new ArrayBuffer(1);
        },
      },
    );
    // Only Studio's own file is fetched by its address.
    expect(plain).toEqual(["/assets/roboto.ttf"]);
    expect(loaded.families).toEqual(["Whatever", "Brand Sans", "Host Sans", "Roboto"]);
    expect(loaded.buffers[2]?.byteLength).toBe(ttf("Whatever").byteLength);
    expect(loaded.notices.map((n) => [n.reason, n.subject])).toEqual([["font-unavailable", "Host Mono"]]);
    expect([...reads].sort()).toEqual(["brand", "gone", "host"]);
  });

  test("the images of its screens are read the same way, and one that cannot be read stays a placeholder [AST-002]", async () => {
    const { reads, wrapper } = page({ photo: new Uint8Array([1, 2, 3]) });
    const given: { key: string; bytes: Uint8Array }[] = [];
    const surface = { setImages: (images: typeof given) => given.push(...images) } as unknown as CanvasSurface;
    const roots = [{ type: "Image", props: { a: { $asset: "photo" }, b: { $asset: "lost" } } }];
    const target = () => surface;
    renderHook(() => useScreenImages("app", target, roots, 1), { wrapper });
    await waitFor(() => expect(given).toEqual([{ key: "asset:photo", bytes: new Uint8Array([1, 2, 3]) }]));
    expect([...reads].sort()).toEqual(["lost", "photo"]);
  });

  test("a screen's thumbnail is read the same way, and a missing one is none [STU-052]", async () => {
    const { session } = page({ shot: new Uint8Array([7]) });
    expect(await readImage(session, "/api/v1/objects/assets/ab/shot")).toEqual(new Uint8Array([7]));
    expect(await readImage(session, "/api/v1/objects/assets/ab/none")).toBeNull();
  });
});
