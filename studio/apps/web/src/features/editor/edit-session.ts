// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { enablePatches, type Patch, produceWithPatches } from "immer";
import { createStore, type StoreApi } from "zustand/vanilla";
import { mergeInto } from "../json-editor/merge.ts";
import { emptySelection, type Selection } from "../plugin-canvas/select/selection.ts";
import { applyPatch, changedPaths, diffPaths, type JsonPatchOp, type JsonValue, toJsonPatch } from "./json-patch.ts";

/** A document as the server confirmed it. */
export interface ServerDocument {
  readonly path: string;
  readonly revision: bigint;
  readonly content: JsonValue;
}

/** How a failed save is handled: a revision conflict (F2), a transient outage (F4) or a rejection of its content. */
export type SaveFailure = "conflict" | "transient" | "rejected";

/** The server calls the pipeline makes; the provider binds them to DocumentService, tests stub them. */
export interface DocumentTransport {
  patch(
    path: string,
    ops: readonly JsonPatchOp[],
    ifRevision: bigint,
    options: { readonly keepalive: boolean; readonly step?: string | undefined },
  ): Promise<ServerDocument>;
  get(path: string): Promise<ServerDocument>;
  /** Creates a whole document (PutDocument with revision zero), tagged with the undo step it belongs to. */
  put(path: string, content: JsonValue, options?: { readonly step?: string | undefined }): Promise<ServerDocument>;
  /** Deletes a whole document at the revision it was read at (DeleteDocument). */
  remove(path: string, ifRevision: bigint): Promise<void>;
  classify(error: unknown): SaveFailure;
}

/** Timers, injected so tests control time. */
export interface Scheduler {
  setTimeout(fn: () => void, ms: number): unknown;
  clearTimeout(handle: unknown): void;
}

export interface EditSessionOptions {
  readonly transport: DocumentTransport;
  /** Quiet time after the last edit before a save, from `studio.autosaveDebounceMs`. */
  readonly debounceMs: number;
  /** Automatic replays in a row after conflicts before asking, from `studio.autosaveReplays`. */
  readonly maxReplays: number;
  readonly scheduler?: Scheduler;
  readonly online?: () => boolean;
  /** A save was confirmed: update the server-confirmed data (the Query cache). */
  readonly onConfirmed?: (doc: ServerDocument) => void;
  /** The first edit of a document in this session; S2.3 acquires the lock here. */
  readonly onFirstEdit?: (path: string) => void;
  /** Pending edits now sit on a newer server revision; canvas and undo stack follow it. */
  readonly onRebased?: (doc: ServerDocument) => void;
  /**
   * The server rejected a save for its content; those edits, any built on them, and the rest of their undo steps in
   * this document were undone (F4). `steps` names those steps, so their parts in other documents are undone too: an
   * edit that spans documents applies as a whole or not at all.
   */
  readonly onRejected?: (path: string, error: unknown, undone: readonly string[], steps: readonly string[]) => void;
  /** Every edit with its forward and inverse Immer patches, for the S2.4 undo stack. */
  readonly onEdit?: (record: EditRecord) => void;
  /** The undo step an edit belongs to; a save never mixes steps, so the server can regroup them (STU-069). */
  readonly stepFor?: (path: string, group: string | undefined) => string | undefined;
  /** A document created as part of an undo step, so undoing the step deletes it again (STU-069). */
  readonly onCreated?: (record: CreateRecord) => void;
}

/** A document created within an undo step, with the content the server confirmed. */
export interface CreateRecord {
  readonly path: string;
  readonly content: JsonValue;
  readonly step: string;
}

/** How a whole-document write ended; nothing is dropped silently (F4). */
export type WholeWrite =
  | { readonly ok: true }
  | { readonly ok: false; readonly reason: "offline" | "pending" | "unknown" | "exists" | SaveFailure };

/** A document as an edit recipe sees it: the mutable Immer draft of its root JSON object. */
export type DocumentDraft = Record<string, unknown>;

function isObject(value: JsonValue): value is { readonly [key: string]: JsonValue } {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

export interface EditRecord {
  readonly path: string;
  readonly patches: readonly Patch[];
  readonly inversePatches: readonly Patch[];
  readonly group: string | undefined;
  readonly step: string | undefined;
}

export type DocStatus = "saved" | "pending" | "saving" | "waiting" | "conflict";

export interface DocState {
  readonly content: JsonValue;
  readonly revision: bigint;
  /** Edits not yet confirmed by the server, including those in flight. */
  readonly waiting: number;
  readonly status: DocStatus;
}

/** An unresolved conflict (D35): the user's version, the server's, and what keeping mine would drop. */
export interface Conflict {
  readonly path: string;
  readonly mine: JsonValue;
  readonly server: ServerDocument;
  readonly differences: readonly string[];
  readonly wouldDrop: readonly string[];
}

export interface EditState {
  readonly docs: Readonly<Record<string, DocState>>;
  readonly conflict: Conflict | null;
  /** The canvas selection (F5): UI state in the area store, never saved and not an undo step. */
  readonly selection: Selection;
}

interface Unit {
  ops: JsonPatchOp[];
  readonly group: string | undefined;
  readonly step: string | undefined;
}

interface Track {
  base: ServerDocument;
  local: JsonValue;
  queue: Unit[];
  inFlight: Unit[] | null;
  timer: unknown;
  replays: number;
  retries: number;
  paused: boolean;
  edited: boolean;
}

const diffLimit = 50;
// Backoff for an unreachable server (decisions F4): doubling from 1 s, at most every 30 s, with jitter.
const backoffStartMs = 1000;
const backoffMaxMs = 30_000;

/** How long to wait before retry number `retries` (from zero): the ceiling doubles, and the wait is its upper half. */
function backoffMs(retries: number): number {
  const ceiling = Math.min(backoffMaxMs, backoffStartMs * 2 ** retries);
  return ceiling / 2 + Math.random() * (ceiling / 2);
}

const realScheduler: Scheduler = {
  setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
  clearTimeout: (h) => globalThis.clearTimeout(h as ReturnType<typeof setTimeout>),
};

function fits(base: JsonValue, units: readonly Unit[]): { content: JsonValue; kept: Unit[]; dropped: Unit[] } {
  let content = base;
  const kept: Unit[] = [];
  const dropped: Unit[] = [];
  for (const u of units) {
    try {
      content = applyPatch(content, u.ops, { strict: true });
      kept.push(u);
    } catch {
      dropped.push(u);
    }
  }
  return { content, kept, dropped };
}

/** The undo steps of some units. */
function stepsOf(units: readonly Unit[]): Set<string> {
  const steps = new Set<string>();
  for (const u of units) {
    if (u.step !== undefined) {
      steps.add(u.step);
    }
  }
  return steps;
}

/**
 * The edit pipeline of one open plugin document set (SRV-030, decisions F2 and F4). Every edit is an
 * Immer recipe; its patches become JSON Patch guarded by `test` operations and are saved with the
 * revision they apply to. One save is in flight per document; edits made meanwhile queue and go
 * together with the confirmed revision. A conflict replays the pending edits on the server's version
 * while their tests hold, otherwise it pauses autosave and asks (D35). No edit is dropped silently.
 */
export class EditSession {
  readonly store: StoreApi<EditState>;
  private readonly tracks = new Map<string, Track>();
  private readonly scheduler: Scheduler;
  private readonly online: () => boolean;
  /** Creations waiting to be tried again, each with its backoff timer (none while offline); `flushAll` wakes them. */
  private readonly creations = new Map<() => void, unknown>();

  constructor(private readonly options: EditSessionOptions) {
    enablePatches();
    this.scheduler = options.scheduler ?? realScheduler;
    this.online = options.online ?? (() => globalThis.navigator?.onLine ?? true);
    this.store = createStore<EditState>(() => ({ docs: {}, conflict: null, selection: emptySelection }));
  }

  /**
   * Opens a document, or refreshes it from the server when nothing of it is pending and the server's copy is not older
   * than the one held: a document list fetched before a save landed but answered after it would otherwise put the
   * saved change back (on the app canvas, a dropped box jumped back to where it was).
   */
  open(doc: ServerDocument): void {
    const t = this.tracks.get(doc.path);
    if (t !== undefined && (t.queue.length > 0 || t.inFlight !== null || t.paused || doc.revision < t.base.revision)) {
      return;
    }
    // The saved edit read back says what the document says already: its content keeps its identity, so nothing is
    // drawn or worked out again for it (STU-121).
    const held = t !== undefined && JSON.stringify(t.local) === JSON.stringify(doc.content) ? t.local : doc.content;
    this.tracks.set(doc.path, {
      base: { ...doc, content: held },
      local: held,
      queue: [],
      inFlight: null,
      timer: t?.timer,
      replays: 0,
      retries: 0,
      paused: false,
      edited: t?.edited ?? false,
    });
    this.publish(doc.path);
  }

  /**
   * Edits a document with an Immer recipe and schedules its save. Returns the forward and inverse
   * patches (for undo), or undefined when the document is not open or the recipe changed nothing.
   * Edits sharing a `group` with the previous edit coalesce into one unit.
   */
  edit(
    path: string,
    recipe: (draft: DocumentDraft) => void,
    options: { readonly group?: string; readonly step?: string } = {},
  ): EditRecord | undefined {
    const t = this.tracks.get(path);
    if (t === undefined || !isObject(t.local)) {
      return undefined;
    }
    const [next, patches, inversePatches] = produceWithPatches<DocumentDraft>(t.local, recipe);
    if (patches.length === 0) {
      return undefined;
    }
    const ops = toJsonPatch(t.local, patches);
    const step = options.step ?? this.options.stepFor?.(path, options.group);
    t.local = next as JsonValue;
    const last = t.queue[t.queue.length - 1];
    if (options.group !== undefined && last !== undefined && last.group === options.group && last.step === step) {
      last.ops = [...last.ops, ...ops];
    } else {
      t.queue.push({ ops, group: options.group, step });
    }
    if (!t.edited) {
      t.edited = true;
      this.options.onFirstEdit?.(path);
    }
    const record = { path, patches, inversePatches, group: options.group, step };
    this.options.onEdit?.(record);
    this.schedule(path, t, this.options.debounceMs);
    this.publish(path);
    return record;
  }

  /**
   * Creates a document. Whole-document writes use the same offline rule as saves: offline, nothing is
   * sent and the caller keeps its intent. On success the document is opened for editing; a creation
   * made as part of an undo `step` joins that step, whose undo deletes the document again.
   */
  async create(path: string, content: JsonValue, options: { readonly step?: string } = {}): Promise<WholeWrite> {
    if (!this.online()) {
      return { ok: false, reason: "offline" };
    }
    if (this.tracks.has(path)) {
      return { ok: false, reason: "rejected" };
    }
    try {
      const doc = await this.options.transport.put(path, content, { step: options.step });
      this.open(doc);
      this.options.onConfirmed?.(doc);
      if (options.step !== undefined) {
        this.options.onCreated?.({ path, content: doc.content, step: options.step });
      }
      return { ok: true };
    } catch (error) {
      const reason = this.options.transport.classify(error);
      // A creation refused as a conflict means the document exists already (made by another tab, or by this one before
      // a reload whose document list predates it). The server's copy is opened so the caller can edit it; creating it
      // again would be refused forever, and every change would snap back (a dropped box returned to the centre).
      if (reason === "conflict" && !this.tracks.has(path)) {
        try {
          this.open(await this.options.transport.get(path));
          return { ok: false, reason: "exists" };
        } catch {
          return { ok: false, reason };
        }
      }
      return { ok: false, reason };
    }
  }

  /**
   * Edits a document with `recipe`, creating it from `whole` first when this session does not hold it. When the
   * document turns out to exist on the server, its copy is opened and the recipe applies to it, so the change is never
   * lost. A creation that fails as saves do when the server cannot take them now (an outage, the BFF's rate limit) is
   * tried again with the saves' backoff, and one made offline waits for the connection, as saves do (F4); the caller
   * keeps its change meanwhile. Resolves whether the change is held by the session (its save then follows the usual
   * pipeline): false only when the server refuses the creation.
   */
  async upsert(
    path: string,
    whole: () => JsonValue,
    recipe: (draft: DocumentDraft) => void,
    options: { readonly group?: string; readonly step?: string } = {},
  ): Promise<boolean> {
    const editOptions = {
      ...(options.group === undefined ? {} : { group: options.group }),
      ...(options.step === undefined ? {} : { step: options.step }),
    };
    const createOptions = options.step === undefined ? {} : { step: options.step };
    for (let retries = 0; ; retries++) {
      const tried = await this.upsertOnce(path, whole, recipe, editOptions, createOptions);
      if (tried !== "offline" && tried !== "transient") {
        return tried;
      }
      await this.creationRetry(tried === "offline" ? undefined : backoffMs(retries));
    }
  }

  /** One try of `upsert`: whether the change is held, or why the creation should be tried again. */
  private async upsertOnce(
    path: string,
    whole: () => JsonValue,
    recipe: (draft: DocumentDraft) => void,
    editOptions: { readonly group?: string; readonly step?: string },
    createOptions: { readonly step?: string },
  ): Promise<boolean | "offline" | "transient"> {
    // Checked on every try: another change may have created the document while this one waited.
    if (this.tracks.has(path)) {
      this.edit(path, recipe, editOptions);
      return true;
    }
    const created = await this.create(path, whole(), createOptions);
    if (created.ok) {
      return true;
    }
    if (created.reason === "exists") {
      this.edit(path, recipe, editOptions);
      return true;
    }
    return created.reason === "offline" || created.reason === "transient" ? created.reason : false;
  }

  /**
   * Opens a document the server created on the user's behalf (a snapshot restore bringing back a
   * deleted document) as part of undo `step`, so undoing the step deletes it again (STU-069).
   */
  adopt(doc: ServerDocument, step: string): void {
    this.open(doc);
    this.options.onCreated?.({ path: doc.path, content: doc.content, step });
  }

  /**
   * Takes the version of a document the server wrote on the person's behalf (an accepted proposal of the assistant) as
   * part of undo `step`. `before` is what the document said when the write was asked for: the change from it to `doc`
   * is recorded as an edit is, so undoing the step reverts it, and nothing is saved again.
   */
  receive(before: JsonValue, doc: ServerDocument, step: string): void {
    this.open(doc);
    const after = doc.content;
    if (!(isObject(before) && isObject(after))) {
      return;
    }
    const [, patches, inversePatches] = produceWithPatches<DocumentDraft>(before, (draft) =>
      mergeInto(draft, after as Record<string, unknown>),
    );
    if (patches.length > 0) {
      this.options.onEdit?.({ path: doc.path, patches, inversePatches, group: undefined, step });
    }
  }

  /**
   * Deletes a document at the revision this session holds. Refused while edits of it are unsaved or in
   * flight, so a delete never races the one save in flight.
   */
  async remove(path: string): Promise<WholeWrite> {
    const t = this.tracks.get(path);
    if (t === undefined) {
      return { ok: false, reason: "unknown" };
    }
    if (t.queue.length > 0 || t.inFlight !== null || t.paused) {
      return { ok: false, reason: "pending" };
    }
    if (!this.online()) {
      return { ok: false, reason: "offline" };
    }
    t.inFlight = [];
    try {
      await this.options.transport.remove(path, t.base.revision);
    } catch (error) {
      t.inFlight = null;
      return { ok: false, reason: this.options.transport.classify(error) };
    }
    this.drop(path, t);
    return { ok: true };
  }

  /**
   * Forgets a document a change set deleted on the user's behalf (a renamed flow's old file), as `adopt` opens one the
   * server created: its path is free again for a document of that name. One with edits of its own stays.
   */
  forget(path: string): void {
    const t = this.tracks.get(path);
    if (t !== undefined && t.queue.length === 0 && t.inFlight === null && !t.paused) {
      this.drop(path, t);
    }
  }

  private drop(path: string, t: Track): void {
    this.clearTimer(t);
    this.tracks.delete(path);
    this.store.setState((s) => {
      const { [path]: _gone, ...docs } = s.docs;
      return { docs };
    });
  }

  /**
   * Sends every pending document now and tries every waiting creation again; `keepalive` lets the request outlive a
   * hidden tab.
   */
  flushAll(keepalive = false): void {
    for (const path of this.tracks.keys()) {
      void this.flush(path, keepalive);
    }
    for (const wake of [...this.creations.keys()]) {
      wake();
    }
  }

  /**
   * Settles once the document has no unconfirmed edits: with its content as the server confirmed it, or undefined
   * when it is not open, its autosave is paused by a conflict, or it was closed meanwhile. A refused save undoes its
   * edits before this settles, so a caller that needs an edit stored checks the content for it (an edit that spans
   * documents writes its last part only once the others are stored).
   */
  whenSaved(path: string): Promise<JsonValue | undefined> {
    const settled = (): { done: boolean; content?: JsonValue } => {
      const t = this.tracks.get(path);
      if (t === undefined || t.paused) {
        return { done: true };
      }
      if (t.queue.length === 0 && t.inFlight === null) {
        return { done: true, content: t.base.content };
      }
      if (t.inFlight === null && this.online()) {
        // Sent now rather than after the autosave pause: the caller is waiting for it. Offline, the edits wait for
        // the connection as any others do.
        void this.flush(path, false);
      }
      return { done: false };
    };
    const now = settled();
    if (now.done) {
      return Promise.resolve(now.content);
    }
    return new Promise((resolve) => {
      const unsubscribe = this.store.subscribe(() => {
        const next = settled();
        if (next.done) {
          unsubscribe();
          resolve(next.content);
        }
      });
    });
  }

  /** Total edits not yet confirmed, for the "N changes waiting" chip (F4). */
  waiting(): number {
    let n = 0;
    for (const t of this.tracks.values()) {
      n += t.queue.length + (t.inFlight?.length ?? 0);
    }
    return n;
  }

  /** Flushes on tab hide (with keepalive) and on reconnect; returns the detach function. */
  attach(env: {
    readonly window: EventTarget;
    readonly document: EventTarget & { readonly visibilityState: string };
  }): () => void {
    const onVisibility = () => {
      if (env.document.visibilityState === "hidden") {
        this.flushAll(true);
      }
    };
    const onOnline = () => this.flushAll();
    env.document.addEventListener("visibilitychange", onVisibility);
    env.window.addEventListener("online", onOnline);
    return () => {
      env.document.removeEventListener("visibilitychange", onVisibility);
      env.window.removeEventListener("online", onOnline);
    };
  }

  /** D35 "keep mine": applies the edits that still fit on the server's version and resumes; returns what was dropped. */
  keepMine(): readonly string[] {
    const c = this.store.getState().conflict;
    const t = c === null ? undefined : this.tracks.get(c.path);
    if (c === null || t === undefined) {
      return [];
    }
    const { content, kept, dropped } = fits(c.server.content, t.queue);
    this.rebase(t, c.server, content, kept);
    this.store.setState({ conflict: null });
    void this.flush(c.path, false);
    return changedPaths(dropped.flatMap((u) => u.ops));
  }

  /** D35 "take the server's": discards the pending edits for the server's version. */
  takeServer(): void {
    const c = this.store.getState().conflict;
    const t = c === null ? undefined : this.tracks.get(c.path);
    if (c === null || t === undefined) {
      return;
    }
    this.rebase(t, c.server, c.server.content, []);
    this.store.setState({ conflict: null });
    this.publish(c.path);
  }

  /** Stops the timers; pending edits and creations stay in memory (never on disk, F4) until `flushAll`. */
  dispose(): void {
    for (const t of this.tracks.values()) {
      this.clearTimer(t);
    }
    for (const [wake, timer] of this.creations) {
      if (timer !== undefined) {
        this.scheduler.clearTimeout(timer);
        this.creations.set(wake, undefined);
      }
    }
  }

  /** Settles when a waiting creation should be tried again: after `ms`, or on `flushAll` (reconnect, tab hidden). */
  private creationRetry(ms: number | undefined): Promise<void> {
    return new Promise((resolve) => {
      const wake = () => {
        const timer = this.creations.get(wake);
        if (timer !== undefined) {
          this.scheduler.clearTimeout(timer);
        }
        this.creations.delete(wake);
        resolve();
      };
      this.creations.set(wake, ms === undefined ? undefined : this.scheduler.setTimeout(wake, ms));
    });
  }

  private rebase(t: Track, server: ServerDocument, content: JsonValue, queue: Unit[]): void {
    t.base = server;
    t.local = content;
    t.queue = queue;
    t.inFlight = null;
    t.paused = false;
    t.replays = 0;
    this.options.onRebased?.(server);
    this.publish(server.path);
  }

  private schedule(path: string, t: Track, ms: number): void {
    this.clearTimer(t);
    t.timer = this.scheduler.setTimeout(() => {
      t.timer = undefined;
      void this.flush(path, false);
    }, ms);
  }

  private clearTimer(t: Track): void {
    if (t.timer !== undefined) {
      this.scheduler.clearTimeout(t.timer);
      t.timer = undefined;
    }
  }

  private async flush(path: string, keepalive: boolean): Promise<void> {
    const t = this.tracks.get(path);
    if (t === undefined || t.inFlight !== null || t.paused || t.queue.length === 0) {
      return;
    }
    if (!this.online()) {
      this.publish(path);
      return;
    }
    this.clearTimer(t);
    // One save carries one undo step: the leading units that share it.
    const first = t.queue[0]?.step;
    const run = t.queue.findIndex((u) => u.step !== first);
    const units = run === -1 ? t.queue : t.queue.slice(0, run);
    t.queue = run === -1 ? [] : t.queue.slice(run);
    t.inFlight = units;
    this.publish(path);
    try {
      const doc = await this.options.transport.patch(
        path,
        units.flatMap((u) => u.ops),
        t.base.revision,
        { keepalive, step: first },
      );
      t.base = doc;
      t.inFlight = null;
      t.replays = 0;
      t.retries = 0;
      this.options.onConfirmed?.(doc);
      this.publish(path);
      if (t.queue.length > 0 && t.timer === undefined) {
        await this.flush(path, keepalive);
      }
    } catch (error) {
      await this.failed(path, t, units, error);
    }
  }

  private async failed(path: string, t: Track, units: Unit[], error: unknown): Promise<void> {
    const kind = this.options.transport.classify(error);
    if (kind === "transient") {
      this.retryLater(path, t, units);
      return;
    }
    if (kind === "rejected") {
      t.inFlight = null;
      // The rest of a refused step goes with it: its later edits of this document are not sent on their own.
      const refused = stepsOf(units);
      const same = t.queue.filter((u) => u.step !== undefined && refused.has(u.step));
      const { content, kept, dropped } = fits(
        t.base.content,
        t.queue.filter((u) => !same.includes(u)),
      );
      t.local = content;
      t.queue = kept;
      const undone = [...units, ...same, ...dropped];
      this.options.onRejected?.(path, error, changedPaths(undone.flatMap((u) => u.ops)), [...stepsOf(undone)]);
      this.publish(path);
      return;
    }
    let server: ServerDocument;
    try {
      server = await this.options.transport.get(path);
    } catch {
      this.retryLater(path, t, units);
      return;
    }
    const all = [...units, ...t.queue];
    t.replays += 1;
    const { content, dropped } = fits(server.content, all);
    if (dropped.length === 0 && t.replays <= this.options.maxReplays) {
      const replays = t.replays;
      this.rebase(t, server, content, all);
      t.replays = replays;
      await this.flush(path, false);
      return;
    }
    t.queue = all;
    t.inFlight = null;
    t.paused = true;
    const wouldDrop = changedPaths(dropped.flatMap((u) => u.ops));
    this.store.setState({
      conflict: { path, mine: t.local, server, differences: diffPaths(t.local, server.content, diffLimit), wouldDrop },
    });
    this.publish(path);
  }

  /** Puts the unsent edits back in front and retries with backoff while online; `online` resends otherwise. */
  private retryLater(path: string, t: Track, units: Unit[]): void {
    t.queue = [...units, ...t.queue];
    t.inFlight = null;
    if (this.online()) {
      this.schedule(path, t, backoffMs(t.retries));
      t.retries += 1;
    }
    this.publish(path);
  }

  private publish(path: string): void {
    const t = this.tracks.get(path);
    if (t === undefined) {
      return;
    }
    const waiting = t.queue.length + (t.inFlight?.length ?? 0);
    let status: DocStatus = "saved";
    if (t.paused) {
      status = "conflict";
    } else if (t.inFlight !== null) {
      status = "saving";
    } else if (waiting > 0) {
      status = this.online() ? "pending" : "waiting";
    }
    const doc: DocState = { content: t.local, revision: t.base.revision, waiting, status };
    this.store.setState((s) => ({ docs: { ...s.docs, [path]: doc } }));
  }
}
