// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Client } from "@connectrpc/connect";
import type { AiConflict, AiProposal, AiService, Document, PluginService } from "@plux/api";
import { toServerDocument } from "../editor/document-transport.ts";
import type { EditSession } from "../editor/edit-session.ts";
import { flushed } from "../editor/editor-provider.tsx";
import type { LockController } from "../editor/lock-controller.ts";
import { uuidv7 } from "../plugin-canvas/screens.ts";
import { type Documents, type PluginFolders, pluginOf } from "./model.ts";

/** An open draft: its edits and its lock. */
export interface OpenDraft {
  readonly edit: EditSession;
  readonly lock: LockController;
}

/** What accepting needs of the open canvas. */
export interface Drafts {
  readonly appId: string;
  readonly pluginId: string;
  /** The tab's editor session, under which the server keeps the step for the undo stack. */
  readonly editorSessionId: string;
  readonly plugin: OpenDraft;
  /** The app's own draft; undefined while it is not open. */
  readonly app: OpenDraft | undefined;
  readonly folders: PluginFolders;
  readonly plugins: Client<typeof PluginService>;
}

export interface Accepted {
  /** How many changes were written. */
  readonly written: number;
  /** Changes that no longer fitted the draft and were left out. */
  readonly conflicts: readonly AiConflict[];
  /** Whether undo takes all of it back as one step; false when it also changed a plugin that is not open. */
  readonly undoable: boolean;
}

/**
 * Accepts changes of a proposal (AI-005): as the person, under the lock of every draft they touch, and as one step of
 * the open editor's undo stack. The step is undone as a whole or not at all, so a proposal that also changes a plugin
 * without an open editor makes no step here; the history takes it back.
 */
export async function acceptProposal(
  client: Client<typeof AiService>,
  drafts: Drafts,
  proposal: AiProposal,
  changes: readonly number[],
  before: Documents,
): Promise<Accepted> {
  const named = new Set(changes);
  const chosen = proposal.changes.filter((c) => named.has(c.id));
  const plugins = new Set(chosen.map((c) => pluginOf(c.file, drafts.folders)));
  const app = plugins.has("") ? drafts.app : undefined;
  const open = new Map<string, OpenDraft>([[drafts.pluginId, drafts.plugin]]);
  if (app !== undefined) {
    open.set("", app);
  }
  await Promise.all([...open.values()].map((d) => flushed(d.edit)));
  for (const d of open.values()) {
    await d.lock.ensure();
  }
  // What the documents say now: a change of them the server announces before its answer must not hide the step.
  const was: Documents = Object.assign({}, before, ...[...open.values()].map((d) => contentsOf(d.edit)));
  const others = [...plugins].filter((id) => !open.has(id));
  const step = others.length === 0 ? uuidv7() : undefined;
  const sessionId = drafts.plugin.lock.session;
  const res = await withLocks(drafts, others, sessionId, () =>
    client.applyProposal({
      id: proposal.id,
      changes: [...changes],
      sessionId,
      appSessionId: app?.lock.session ?? "",
      editorSessionId: drafts.editorSessionId,
      stepId: step ?? uuidv7(),
    }),
  );
  const created = new Set(chosen.filter((c) => c.op === "createDocument").map((c) => c.file));
  for (const draft of res.drafts) {
    const target = open.get(draft.pluginId);
    if (target !== undefined) {
      receive(target.edit, draft.documents, { created, was, step });
    }
  }
  return {
    written: res.proposal?.changes.filter((c) => c.accepted).length ?? 0,
    conflicts: res.conflicts,
    undoable: step !== undefined,
  };
}

/** Runs `write` with the locks of the plugins that have no open editor, and gives back those it took. */
async function withLocks<T>(
  { appId, plugins }: Drafts,
  pluginIds: readonly string[],
  session: string,
  write: () => Promise<T>,
): Promise<T> {
  const taken: string[] = [];
  try {
    for (const pluginId of pluginIds) {
      await plugins.acquireLock({ appId, pluginId, session });
      taken.push(pluginId);
    }
    return await write();
  } finally {
    await Promise.all(
      taken.map((pluginId) => plugins.releaseLock({ appId, pluginId, session }).catch(() => undefined)),
    );
  }
}

/** What an editor's documents say, by their path. */
function contentsOf(edit: EditSession): Documents {
  return Object.fromEntries(Object.entries(edit.store.getState().docs).map(([path, d]) => [path, d.content]));
}

/**
 * Opens the documents the server wrote, as part of undo `step` when there is one: undoing it deletes the ones the
 * proposal created and gives the others back what they said before. A new page also changes its plugin's list of pages,
 * which no change of the proposal names.
 */
function receive(
  edit: EditSession,
  documents: readonly Document[],
  p: { readonly created: ReadonlySet<string>; readonly was: Documents; readonly step: string | undefined },
): void {
  for (const d of documents) {
    const doc = toServerDocument(d);
    const before = p.was[d.path] ?? null;
    if (p.step !== undefined && p.created.has(d.path)) {
      edit.adopt(doc, p.step);
    } else if (p.step !== undefined && before !== null) {
      edit.receive(before, doc, p.step);
    } else {
      edit.open(doc);
    }
  }
}
