// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { type Client, createClient } from "@connectrpc/connect";
import { AssetService, DocumentService } from "@plux/api";
import type { AssetDelivery } from "@plux/schema";
import { queryOptions, useQuery, useQueryClient } from "@tanstack/react-query";
import { useParams } from "@tanstack/react-router";
import { useMemo, useRef } from "react";
import { useApp } from "../../lib/use-app.tsx";
import { type LockController, LockUnavailable } from "../editor/lock-controller.ts";
import { useAppSession } from "../localisation/index.ts";
import { type DeliveryControl, deliveryOf, withDelivery } from "../panels/asset-delivery.ts";
import { withKeyMoved } from "./asset-uses.ts";
import { projectDocumentsKey } from "./use-plugin-documents.ts";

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

/** What the draft's asset index says of each asset and is changed in: its delivery, and the key it is named by. */
export interface AssetIndexControl extends DeliveryControl {
  /** Gives the key of the asset `from` to `to`, so what names the key shows `to`; rejects when the write is refused. */
  readonly moveKey: (from: string, to: string) => Promise<void>;
}

/**
 * How the app's assets are delivered (AST-005, ADR-0122), read from the draft's asset index, and a choice or a moved key
 * written back to it under the app's editing lock (`lock`), as an upload is: the server takes a write to an app document
 * only from the session that holds that lock (SRV-040). Each write changes the index as it is then: an upload has
 * changed it since it was shown.
 */
export function useAssetIndex(appId: string, lock: () => LockController | undefined): AssetIndexControl {
  const { session } = useApp();
  const queries = useQueryClient();
  const stored = useMemo(
    () =>
      queryOptions({
        queryKey: ["asset-index", appId] as const,
        queryFn: async () => {
          const { document } = await createClient(DocumentService, session.transport).getDocument({
            appId,
            pluginId: "",
            path: INDEX,
          });
          const json = JSON.parse(new TextDecoder().decode(document?.content)) as Record<string, unknown>;
          return { json, revision: document?.revision ?? 0n };
        },
      }),
    [appId, session.transport],
  );
  const current = useQuery({ ...stored, enabled: appId !== "" }).data;
  return useMemo(() => {
    const write = async (change: (index: Record<string, unknown>) => Record<string, unknown> | undefined) => {
      const l = lock();
      if (l === undefined) {
        throw new LockUnavailable();
      }
      const held = await l.whenHeld();
      const now = await queries.fetchQuery({ ...stored, staleTime: 0 });
      const next = change(now.json);
      if (next === undefined) {
        return;
      }
      await createClient(DocumentService, session.transport).putDocument({
        appId,
        pluginId: "",
        session: held,
        path: INDEX,
        content: new TextEncoder().encode(JSON.stringify(next)),
        ifRevision: now.revision,
      });
      // The canvas and the pickers read the index among the app's documents.
      await Promise.all([
        queries.invalidateQueries({ queryKey: stored.queryKey }),
        queries.invalidateQueries({ queryKey: projectDocumentsKey(appId) }),
      ]);
    };
    return {
      of: (id: string, mediaType: string): AssetDelivery => deliveryOf(current?.json, id, mediaType),
      set: (id: string, delivery: AssetDelivery) => write((index) => withDelivery(index, id, delivery)),
      moveKey: (from: string, to: string) => write((index) => withKeyMoved(index, from, to)),
    };
  }, [current, lock, session.transport, appId, queries, stored]);
}

/** What the left dock's Assets tab needs: the asset client of the signed-in session, the app and the editor session. */
export function useAssetsTab(editorSessionId: string) {
  const { session } = useApp();
  const { app } = useParams({ strict: false }) as { app?: string };
  // The app session arrives after the canvas; the client reads the latest one at each write.
  const appLock = useRef<LockController | undefined>(undefined);
  appLock.current = useAppSession()?.lock;
  const readLock = useMemo(() => () => appLock.current, []);
  const delivery = useAssetIndex(app ?? "", readLock);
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
