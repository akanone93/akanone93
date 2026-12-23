// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import type { App, Asset } from "@plux/api";
import { cx } from "@plux/ui";
import { useQuery } from "@tanstack/react-query";
import type { ReactElement } from "react";
import { useImageFailure } from "../../components/stored-image.tsx";
import { useApp } from "../../lib/use-app.tsx";
import { useOnScreen } from "../../lib/use-on-screen.ts";
import { useStoredObject } from "../../lib/use-stored-object.ts";
import { appsMessages } from "./apps.messages.ts";
import { monogramOf, toneOf } from "./apps-model.ts";
import "./apps.css";
import { appAssetsQuery } from "../../lib/app-queries.ts";
import { objectUrl } from "../../lib/object-url.ts";

/** The name prefix of the screen thumbnails the plugin canvas uploads as app assets (STU-052). */
const THUMBNAIL_PREFIX = "thumbnails/screen-";

/** The first URL of an asset's processed forms, or undefined while it has none. */
function urlOf(asset: Asset | undefined): string | undefined {
  const url = asset?.variants.map((v) => v.artifact?.urls[0]).find((u) => u !== undefined && u !== "");
  return url === undefined ? undefined : objectUrl(url);
}

/** The picture of a card in order of preference (STU-021): a screenshot of the plugin canvas, else the uploaded image. */
export function pickVisual(
  app: Pick<App, "iconAssetId">,
  assets: readonly Asset[],
): { readonly kind: "screenshot" | "image"; readonly url: string } | undefined {
  const shot = assets
    .filter((a) => a.name.startsWith(THUMBNAIL_PREFIX) && urlOf(a) !== undefined)
    .sort((a, b) => a.name.localeCompare(b.name))[0];
  const shotUrl = urlOf(shot);
  if (shotUrl !== undefined) {
    return { kind: "screenshot", url: shotUrl };
  }
  const imageUrl = app.iconAssetId === "" ? undefined : urlOf(assets.find((a) => a.id === app.iconAssetId));
  return imageUrl === undefined ? undefined : { kind: "image", url: imageUrl };
}

/**
 * The visual of an app's card (STU-021): a live screenshot of its plugin canvas in a phone frame, an uploaded image as
 * the app's icon, or a monogram of the name's first character on the app's own colour, also when the picture cannot be
 * read. The assets are read only once the card is on screen, so a long grid does not make one call per card up front.
 */
export function CardVisual({ app, compact = false }: { readonly app: App; readonly compact?: boolean }): ReactElement {
  const m = appsMessages(useLingui().i18n);
  const { session } = useApp();
  const [ref, seen] = useOnScreen();
  const assets = useQuery({
    ...appAssetsQuery(session, app.id),
    enabled: seen,
    staleTime: 5 * 60_000,
  });
  const picked = assets.data === undefined ? undefined : pickVisual(app, assets.data);
  const { src, failed } = useStoredObject(picked?.url);
  const reason = useImageFailure(failed);
  const visual = failed ? undefined : picked;
  const alt = visual?.kind === "screenshot" ? m.cardVisual(app.name) : m.cardIcon(app.name);
  const picture = (fit: string) =>
    src === undefined ? null : <img src={src} alt={alt} className={cx("size-full", fit)} />;
  const frame = { ref, "data-visual": visual?.kind ?? "monogram", "data-tone": toneOf(app), title: reason };
  if (compact) {
    return (
      <div {...frame} className="app-icon app-icon-sm">
        {visual === undefined ? <span aria-hidden="true">{monogramOf(app)}</span> : picture("object-cover")}
      </div>
    );
  }
  return (
    <div {...frame} className="app-visual">
      {visual?.kind === "screenshot" ? (
        <span className="app-phone">{picture("object-cover object-top")}</span>
      ) : (
        <span className={cx("app-icon", visual === undefined && "app-icon-lg")}>
          {visual === undefined ? <span aria-hidden="true">{monogramOf(app)}</span> : picture("object-cover")}
        </span>
      )}
    </div>
  );
}
