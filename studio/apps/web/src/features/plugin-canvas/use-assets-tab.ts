// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { type Client, createClient } from "@connectrpc/connect";
import { AssetService, DocumentService } from "@plux/api";
import type { AssetDelivery } from "@plux/schema";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useParams } from "@tanstack/react-router";
import { useMemo, useRef } from "react";
import { useApp } from "../../lib/use-app.tsx";
import { type LockController, LockUnavailable } from "../editor/lock-controller.ts";
import { useAppSession } from "../localisation/index.ts";
import { type DeliveryControl, deliveryOf, withDelivery } from "../panels/asset-delivery.ts";

type AssetClient = Client<typeof AssetService>;

/**
 * The asset client with its writes sent under the app's editing lock. Assets are the app's documents
 * (`assets/index.json`), so the server takes an upload or a delete only from the session that holds the app's lock
 * (SRV-040, SRV-060), not from the tab's editor session that tags edits for undo. The lock is taken when it is free,
 * as by the first edit; a write is refused when another tab or person holds it, or before the app session is ready.
 */
export function underAppLock(client: AssetClient, lock: () => LockController | undefined): AssetClient {
  const session = async (): Promise<string> => {
    const l = lock();
    if (l === undefined) {
      throw new LockUnavailable();
    }
    return l.whenHeld();
  };
  return {
    ...client,
    beginAssetUpload: async (req, options) => client.beginAssetUpload({ ...req, session: await session() }, options),
    deleteAsset: async (req, options) => client.deleteAsset({ ...req, session: await session() }, options),
  };
}

/** The asset index document of the app's draft. */
const INDEX = "assets/index.json";

/**
 * How the app's assets are delivered (AST-005, ADR-0122), read from the draft's asset index, and the choice written
 * back to it under the app's editing lock (`lock`), as an upload is: the server takes a write to an app document only
 * from the session that holds that lock (SRV-040).
 */
export function useAssetDelivery(appId: string, lock: () => LockController | undefined): DeliveryControl {
  const { session } = useApp();
  const queries = useQueryClient();
  const key = useMemo(() => ["asset-index", appId] as const, [appId]);
  const index = useQuery({
    queryKey: key,
    enabled: appId !== "",
    queryFn: async () => {
      const { document } = await createClient(DocumentService, session.transport).getDocument({
        appId,
        pluginId: "",
        path: INDEX,
      });
      const json = JSON.parse(new TextDecoder().decode(document?.content)) as Record<string, unknown>;
      return { json, revision: document?.revision ?? 0n };
    },
  });
  const current = index.data;
  return useMemo(
    () => ({
      of: (id: string, mediaType: string): AssetDelivery => deliveryOf(current?.json, id, mediaType),
      set: async (id: string, delivery: AssetDelivery) => {
        const l = lock();
        if (l === undefined || current === undefined) {
          throw new LockUnavailable();
        }
        const next = withDelivery(current.json, id, delivery);
        if (next === undefined) {
          return;
        }
        await createClient(DocumentService, session.transport).putDocument({
          appId,
          pluginId: "",
          session: await l.whenHeld(),
          path: INDEX,
          content: new TextEncoder().encode(JSON.stringify(next)),
          ifRevision: current.revision,
        });
        await queries.invalidateQueries({ queryKey: key });
      },
    }),
    [current, lock, session.transport, appId, queries, key],
  );
}

/** What the left dock's Assets tab needs: the asset client of the signed-in session, the app and the editor session. */
export function useAssetsTab(editorSessionId: string) {
  const { session } = useApp();
  const { app } = useParams({ strict: false }) as { app?: string };
  // The app session arrives after the canvas; the client reads the latest one at each write.
  const appLock = useRef<LockController | undefined>(undefined);
  appLock.current = useAppSession()?.lock;
  const readLock = useMemo(() => () => appLock.current, []);
  const delivery = useAssetDelivery(app ?? "", readLock);
  return useMemo(
    () => ({
      client: underAppLock(createClient(AssetService, session.transport), () => appLock.current),
      appId: app ?? "",
      session: editorSessionId,
      delivery,
    }),
    [session, app, editorSessionId, delivery],
  );
}
