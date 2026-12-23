// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { createClient } from "@connectrpc/connect";
import { AppService, AssetService, NativeCatalogueService } from "@plux/api";
import type { NativeCatalogueDocument } from "@plux/schema";
import type { Session } from "./session.ts";

/*
 * The app-wide reads several features share (systematic audit AUD-API-03/08). Each has one cache entry, so a canvas
 * reads each once however many of its parts need it, where every part used to call the server itself (a full load of
 * a plugin canvas read the assets four times and the host builds three). A feature that needs one of these reads it
 * through here — `useQuery({ ...appAssetsQuery(session, app) })`, or `session.queryClient.fetchQuery(…)` outside
 * React — instead of calling the RPC. The entries follow the query client's freshness (30 s); Studio's own writes
 * invalidate them by their keys.
 */

/** The cache key of the app's stored assets. */
export const appAssetsKey = (appId: string) => ["assets", appId] as const;

/** The app's stored assets (ListAssets). */
export function appAssetsQuery(session: Session, appId: string) {
  return {
    queryKey: appAssetsKey(appId),
    queryFn: async () => (await createClient(AssetService, session.transport).listAssets({ appId })).assets,
  };
}

/** The cache key of the app's environments. */
export const environmentsKey = (appId: string) => ["environments", appId] as const;

/** The app's environments: the whole ListEnvironments answer, as every reader of this key has cached it. */
export function environmentsQuery(session: Session, appId: string) {
  return {
    queryKey: environmentsKey(appId),
    queryFn: () => createClient(AppService, session.transport).listEnvironments({ appId }),
  };
}

/** The cache key of one app. */
export const appKey = (appId: string) => ["app", appId] as const;

/** One app (GetApp); undefined when the answer has none. */
export function appQuery(session: Session, appId: string) {
  return {
    queryKey: appKey(appId),
    queryFn: async () => (await createClient(AppService, session.transport).getApp({ id: appId })).app,
  };
}

/** The cache key of the native catalogue of the app's newest host build. */
export const nativeCatalogueKey = (appId: string) => ["native-catalogue", appId] as const;

/**
 * The native catalogue of the app's newest host build (ListHostBuilds, then GetNativeCatalogue), parsed; null when the
 * app has no host build. Its actions, routes and widgets are read from this one entry.
 */
export function nativeCatalogueQuery(session: Session, appId: string) {
  return {
    queryKey: nativeCatalogueKey(appId),
    queryFn: async (): Promise<NativeCatalogueDocument | null> => {
      const client = createClient(NativeCatalogueService, session.transport);
      const newest = (await client.listHostBuilds({ appId })).hostBuilds[0];
      if (newest === undefined) {
        return null;
      }
      const res = await client.getNativeCatalogue({ appId, hostBuild: newest.hostBuild });
      return JSON.parse(new TextDecoder().decode(res.catalogue)) as NativeCatalogueDocument;
    },
  };
}
