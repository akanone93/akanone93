// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { FontSource } from "@plux/canvas";
import { limitDefault } from "@plux/schema";
import { useCallback, useRef } from "react";
import { appAssetsQuery } from "../../lib/app-queries.ts";
import { objectUrl } from "../../lib/object-url.ts";
import type { Session } from "../../lib/session.ts";
import { useApp } from "../../lib/use-app.tsx";
import { fontFamilyName } from "./font-family.ts";

const FONT_TYPES: ReadonlySet<string> = new Set(["font/ttf", "font/otf"]);

/** The slice of an asset the device fonts are read from. */
export interface DeviceFontAsset {
  readonly mediaType: string;
  readonly size: bigint | number;
  readonly variants: readonly { readonly artifact?: { readonly urls: readonly string[] } | undefined }[];
}

/**
 * The font assets of an app (ADR-0032) as canvas font sources: each TrueType or OpenType asset named by the
 * family its own `name` table declares, which is how plugin documents reference it. A font that is too large
 * (`asset.fileSize`), cannot be read or has no readable family name is skipped; the others still load.
 */
export async function deviceFontSources(
  assets: readonly DeviceFontAsset[],
  readBytes: (url: string) => Promise<Uint8Array>,
  maxBytes: number = limitDefault("asset.fileSize"),
): Promise<FontSource[]> {
  const fonts = assets.flatMap((a) => {
    const url = a.variants[0]?.artifact?.urls[0];
    return FONT_TYPES.has(a.mediaType) && url !== undefined && Number(a.size) <= maxBytes ? [objectUrl(url)] : [];
  });
  const read = await Promise.all(
    fonts.map(async (url): Promise<FontSource | null> => {
      try {
        const bytes = await readBytes(url);
        const family = bytes.byteLength <= maxBytes ? fontFamilyName(bytes) : null;
        return family === null ? null : { family, url };
      } catch {
        return null;
      }
    }),
  );
  return read.flatMap((f) => (f === null ? [] : [f]));
}

/**
 * A stored font as the canvas loads it: its bytes are read with the session's headers and handed over as bytes, since
 * Studio's CSP lets neither a `@font-face` nor a `fetch` read a `blob:` URL (`font-src 'self'`, `connect-src 'self'`).
 */
export const storedFont = (session: Pick<Session, "objects">, font: FontSource): FontSource => ({
  ...font,
  read: () => session.objects.bytes(font.url),
});

/**
 * A loader of the device fonts of `appId` for the canvas surface: it lists the app's assets when the surface
 * starts and answers with no fonts when the read fails, so the canvas still opens with Roboto and Noto.
 */
export function useDeviceFonts(appId: string | undefined): () => Promise<readonly FontSource[]> {
  const { session } = useApp();
  const ref = useRef({ id: appId ?? "", session });
  ref.current = { id: appId ?? "", session };
  // Stable for the same reason as useHostFonts: a new identity would remake the canvas surface.
  return useCallback(async () => {
    const { id, session } = ref.current;
    if (id === "") {
      return [];
    }
    try {
      // The app's one asset list, which the rest of the canvas reads too (AUD-API-08).
      const listed = await session.queryClient.fetchQuery(appAssetsQuery(session, id));
      const fonts = await deviceFontSources(listed, async (url) => new Uint8Array(await session.objects.bytes(url)));
      return fonts.map((font) => storedFont(session, font));
      // refusal-ok: without the app's fonts the canvas draws in the default ones; nothing is lost or refused.
    } catch {
      return [];
    }
  }, []);
}
