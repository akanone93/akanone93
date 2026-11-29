// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Code, ConnectError, createClient } from "@connectrpc/connect";
import { DocumentService } from "@plux/api";
import { useQueryClient } from "@tanstack/react-query";
import { useParams } from "@tanstack/react-router";
import { useCallback, useEffect, useState } from "react";
import { useApp } from "../../lib/use-app.tsx";
import { createDocumentFollower } from "../plugin-canvas/document-follower.ts";
import { type StreamState, watchStudioEvents } from "./studio-events.ts";

/**
 * Runs the events stream of the organisation the page is in, or of the home one on a page outside any (ADR-0096); a
 * move to another organisation restarts it there. Inbox events refresh the inbox queries; document events keep the
 * cached document lists in step with other people's saves (AUD-API-09). Without any organisation to
 * name (a person in none) there is no stream to run, so none is started rather than one the server refuses forever.
 */
export function useStudioEvents(): { state: StreamState; restart: () => void } {
  const { session } = useApp();
  const queryClient = useQueryClient();
  const org = (useParams({ strict: false }) as { org?: string }).org;
  const scope = org ?? session.home();
  const [state, setState] = useState<StreamState>("connecting");
  const [generation, setGeneration] = useState(0);
  // biome-ignore lint/correctness/useExhaustiveDependencies: generation and the organisation restart the watch
  useEffect(() => {
    if (scope === undefined) {
      return;
    }
    const controller = new AbortController();
    const documents = createClient(DocumentService, session.transport);
    const follower = createDocumentFollower({
      queryClient,
      fetchDocument: async (appId, pluginId, path) => {
        try {
          return (await documents.getDocument({ appId, pluginId, path })).document;
        } catch (error) {
          if (error instanceof ConnectError && error.code === Code.NotFound) {
            return undefined;
          }
          throw error;
        }
      },
    });
    void watchStudioEvents({
      transport: session.transport,
      signal: controller.signal,
      onState: setState,
      onInbox: () => void queryClient.invalidateQueries({ queryKey: ["inbox"] }),
      // Events were trimmed: what they would have said is read again.
      onReset: () => {
        void queryClient.invalidateQueries({ queryKey: ["inbox"] });
        void queryClient.invalidateQueries({ queryKey: ["project-documents"] });
        void queryClient.invalidateQueries({ queryKey: ["plugin-documents"] });
      },
      onDocument: follower.onDocument,
    });
    return () => {
      controller.abort();
      follower.dispose();
    };
  }, [session, queryClient, generation, scope]);
  const restart = useCallback(() => setGeneration((g) => g + 1), []);
  return { state, restart };
}
