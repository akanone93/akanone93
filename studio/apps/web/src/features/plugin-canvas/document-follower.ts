// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Document, DocumentChanged } from "@plux/api";
import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { pluginDocumentsKey, projectDocumentsKey, withParsedDocument } from "./use-plugin-documents.ts";

/** A document as the document lists cache it. */
type Cached = Document & { readonly parsed: unknown };

/** How long a document's changes are gathered before it is read again: a person typing saves every second or so. */
export const FOLLOW_DELAY_MS = 3000;

export interface DocumentFollowerOptions {
  readonly queryClient: QueryClient;
  /** Reads one document; undefined when it no longer exists. */
  readonly fetchDocument: (appId: string, pluginId: string, path: string) => Promise<Document | undefined>;
  readonly delayMs?: number;
  /** Runs `fn` after `ms`; tests pass their own clock. */
  readonly schedule?: (fn: () => void, ms: number) => () => void;
}

export interface DocumentFollower {
  readonly onDocument: (event: DocumentChanged) => void;
  readonly dispose: () => void;
}

/**
 * Keeps the cached document lists in step with the saves the Studio events stream reports (systematic audit
 * AUD-API-09): a teammate's change to another plugin reaches this tab's validation and references between plugins
 * without a refocus or a reload. It costs little by design: nothing happens unless a list holding the document is
 * cached; a save the lists already hold (this tab's own, confirmed into its plugin's list) is copied across, not read;
 * and the saves of one document within `delayMs` are read once, one read in flight per document.
 */
export function createDocumentFollower(options: DocumentFollowerOptions): DocumentFollower {
  const { queryClient, fetchDocument } = options;
  const delayMs = options.delayMs ?? FOLLOW_DELAY_MS;
  const schedule =
    options.schedule ??
    ((fn: () => void, ms: number) => {
      const handle = setTimeout(fn, ms);
      return () => clearTimeout(handle);
    });
  // Per document: the newest revision announced, and the pending read.
  const pending = new Map<string, { revision: bigint; cancel: () => void }>();
  const inFlight = new Set<string>();
  let disposed = false;

  const keysOf = (e: { appId: string; pluginId: string }): QueryKey[] =>
    e.pluginId === ""
      ? [projectDocumentsKey(e.appId)]
      : [projectDocumentsKey(e.appId), pluginDocumentsKey(e.appId, e.pluginId)];
  const lists = (e: { appId: string; pluginId: string }) =>
    keysOf(e).flatMap((key) => {
      const docs = queryClient.getQueryData<Cached[]>(key);
      return docs === undefined ? [] : [{ key, docs }];
    });
  const newestKnown = (e: { appId: string; pluginId: string; path: string }): Cached | undefined => {
    let best: Cached | undefined;
    for (const { docs } of lists(e)) {
      const d = docs.find((x) => x.path === e.path);
      if (d !== undefined && (best === undefined || d.revision > best.revision)) {
        best = d;
      }
    }
    return best;
  };
  // Writes `doc` (or its removal, when undefined) into every cached list that holds the document's plugin or app,
  // never replacing a newer copy.
  const apply = (e: { appId: string; pluginId: string; path: string }, doc: Cached | undefined) => {
    for (const { key } of lists(e)) {
      queryClient.setQueryData<Cached[]>(key, (old) => (old === undefined ? old : withDocument(old, e.path, doc)));
    }
  };

  const read = async (e: { appId: string; pluginId: string; path: string }, id: string) => {
    inFlight.add(id);
    try {
      const fetched = await fetchDocument(e.appId, e.pluginId, e.path);
      if (!disposed) {
        apply(e, fetched === undefined ? undefined : withParsedDocument(fetched));
      }
      // refusal-ok: a read that fails leaves the lists as they were; the next save, refocus or reload brings it.
    } catch {
      // Nothing to undo.
    } finally {
      inFlight.delete(id);
    }
  };

  const onDocument = (event: DocumentChanged) => {
    if (disposed || lists(event).length === 0) {
      return;
    }
    const known = newestKnown(event);
    if (known !== undefined && known.revision >= event.revision) {
      // Already held by one list (this tab's own save): copy it to the others, without a read.
      apply(event, known);
      return;
    }
    const id = `${event.appId}\n${event.pluginId}\n${event.path}`;
    const waiting = pending.get(id);
    if (waiting !== undefined) {
      waiting.revision = event.revision > waiting.revision ? event.revision : waiting.revision;
      return;
    }
    const fire = () => {
      const due = pending.get(id);
      pending.delete(id);
      if (disposed || due === undefined) {
        return;
      }
      const held = newestKnown(event);
      if (held !== undefined && held.revision >= due.revision) {
        apply(event, held);
        return;
      }
      if (inFlight.has(id)) {
        // A read is already on its way; look again once the window has passed.
        pending.set(id, { revision: due.revision, cancel: schedule(fire, delayMs) });
        return;
      }
      void read(event, id);
    };
    pending.set(id, { revision: event.revision, cancel: schedule(fire, delayMs) });
  };

  return {
    onDocument,
    dispose: () => {
      disposed = true;
      for (const p of pending.values()) {
        p.cancel();
      }
      pending.clear();
    },
  };
}

/** `docs` with the document at `path` replaced by `doc`, added, or removed when `doc` is undefined; a newer copy stays. */
function withDocument(docs: Cached[], path: string, doc: Cached | undefined): Cached[] {
  const at = docs.findIndex((x) => x.path === path);
  if (doc === undefined) {
    return at === -1 ? docs : docs.filter((_, i) => i !== at);
  }
  if (at === -1) {
    return [...docs, doc];
  }
  const current = docs[at];
  return current !== undefined && current.revision >= doc.revision ? docs : docs.map((x, i) => (i === at ? doc : x));
}
