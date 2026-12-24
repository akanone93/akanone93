// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { type Client, Code, ConnectError, createClient, type Transport } from "@connectrpc/connect";
import {
  type AiConflict,
  type AiProposal,
  AiProposalStatus,
  AiService,
  AiStage,
  type AiTask,
  type WatchProposalResponse,
} from "@plux/api";
import { createStore, type StoreApi } from "zustand/vanilla";
import type { JsonValue } from "../editor/json-patch.ts";
import { backoffMs } from "../shell/studio-events.ts";
import { type Accepted, acceptProposal, type Drafts } from "./accept.ts";
import { changeIds, chosenAtFirst, type Documents, documentsOf, groupsOf, jsonOf } from "./model.ts";

/**
 * What a person asks for (AI-010): a new screen, several screens with the way between them, a flow, a change of what is
 * selected, or mock data.
 */
export type AskMode = "create" | "screens" | "flow" | "change" | "data";

/** What a request is about: a document and the nodes selected in it; no nodes means all of it. */
export interface AskTarget {
  readonly document: string;
  readonly nodeIds: readonly string[];
}

/** A document a request is about that is not selected on the canvas: a flow, or one with data sources. */
export interface Subject {
  readonly document: string;
  readonly name: string;
}

/** How far the running request is (AI-006). */
export interface Progress {
  /** Waiting for its turn. */
  readonly queued: boolean;
  readonly stage: AiStage;
  /** What the model asked about, while it reads. */
  readonly items: readonly string[];
  readonly attempt: number;
  readonly findings: number;
  /** How many changes arrived so far. */
  readonly applied: number;
  /** The connection was lost and is being made again; the request goes on. */
  readonly lost: boolean;
}

const START: Progress = {
  queued: true,
  stage: AiStage.UNSPECIFIED,
  items: [],
  attempt: 0,
  findings: 0,
  applied: 0,
  lost: false,
};

/** What the assistant was doing when it failed. */
export type Doing = "start" | "watch" | "stop" | "preview" | "accept" | "reject";

export interface Failure {
  readonly doing: Doing;
  readonly error: unknown;
}

/** `idle`: nothing asked; `running`; `ready`: changes wait for a decision; `failed`: the request ended without any. */
export type Phase = "idle" | "running" | "ready" | "failed";

/** Which version the canvas shows: the draft, or the draft with the proposed changes. */
export type Shown = "before" | "after";

export interface AssistantState {
  readonly phase: Phase;
  readonly mode: AskMode;
  /** What the flow or data mode is about, when another pane said so. */
  readonly subject: Subject | undefined;
  /** What is written in the prompt field, kept while the panel is closed. */
  readonly prompt: string;
  /** The request being worked on; its changes are there once it is ready. */
  readonly proposal: AiProposal | undefined;
  readonly progress: Progress;
  /** The documents with the changes, as they arrive and then with the chosen ones; null for a removed one. */
  readonly documents: Documents;
  /** The same documents in the draft, once the proposal is ready; null for a new one. */
  readonly before: Documents;
  readonly conflicts: readonly AiConflict[];
  /** The chosen groups of changes. */
  readonly chosen: ReadonlySet<number>;
  readonly shown: Shown;
  /** What is being asked of the server now; the panel's buttons wait for it. */
  readonly busy: Doing | undefined;
  readonly failure: Failure | undefined;
}

const NOTHING: Documents = {};

const NO_REQUEST = {
  phase: "idle",
  proposal: undefined,
  progress: START,
  documents: NOTHING,
  before: NOTHING,
  conflicts: [],
  chosen: new Set<number>(),
  shown: "after",
  busy: undefined,
  failure: undefined,
} as const satisfies Partial<AssistantState>;

export interface AssistantOptions {
  readonly transport: Transport;
  readonly appId: string;
  readonly pluginId: string;
  /** Resolves once the open edits are saved: the model reads the draft, and changes are compared with it. */
  readonly saved: () => Promise<void>;
  /** Waits before the connection is made again; tests pass a shorter one. */
  readonly sleep?: (ms: number) => Promise<void>;
}

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** A refusal that another try would only repeat: the request is not there, or the person may not see it. */
function isFinal(error: unknown): boolean {
  return (
    error instanceof ConnectError &&
    [Code.Unauthenticated, Code.PermissionDenied, Code.NotFound, Code.InvalidArgument].includes(error.code)
  );
}

const active = (s: AiProposalStatus) => s === AiProposalStatus.QUEUED || s === AiProposalStatus.RUNNING;

/**
 * One plugin's conversation with the assistant (AI-005, AI-006): it starts a request, follows it while the changes
 * arrive, keeps which of them are chosen with the documents they would make, and accepts or rejects them. Nothing it
 * holds is in the draft before `accept`. One per open canvas, made by `AssistantProvider`; closing the canvas leaves
 * a running request running, and `open` picks it up again.
 */
export class Assistant {
  readonly store: StoreApi<AssistantState>;
  private readonly client: Client<typeof AiService>;
  private readonly sleep: (ms: number) => Promise<void>;
  /** Ends following the request of before; each request has its own. */
  private following: AbortController | undefined;
  /** Counts the previews asked for: an answer that a newer question overtook is dropped. */
  private previews = 0;

  constructor(private readonly options: AssistantOptions) {
    this.client = createClient(AiService, options.transport);
    this.sleep = options.sleep ?? wait;
    this.store = createStore<AssistantState>(() => ({ ...NO_REQUEST, mode: "create", subject: undefined, prompt: "" }));
  }

  private get state(): AssistantState {
    return this.store.getState();
  }

  /** Chooses what to ask for, with the document it is about when that is not the canvas's selection. */
  setMode(mode: AskMode, subject?: Subject): void {
    this.store.setState({ mode, subject });
  }

  setPrompt(prompt: string): void {
    this.store.setState({ prompt });
  }

  /** Asks for something new in the plugin, or for a change of `target`. Resolves whether the request was taken. */
  start(task: AiTask, prompt: string, target?: AskTarget): Promise<boolean> {
    return this.begin("start", async () => {
      const res = await this.client.startProposal({
        appId: this.options.appId,
        pluginId: this.options.pluginId,
        task,
        prompt,
        document: target?.document ?? "",
        nodeIds: [...(target?.nodeIds ?? [])],
      });
      return res.proposal;
    });
  }

  /** Asks for a change of the proposal; the new one replaces it. */
  refine(prompt: string): Promise<boolean> {
    const id = this.state.proposal?.id ?? "";
    return this.begin("start", async () => (await this.client.refineProposal({ id, prompt })).proposal);
  }

  /** Picks up a request made before: follows a running one, shows the changes of a finished one. */
  async open(proposal: AiProposal): Promise<void> {
    if (active(proposal.status)) {
      this.show(proposal);
      return;
    }
    // A list says nothing of the changes.
    const got = await this.ask("watch", () => this.client.getProposal({ id: proposal.id }));
    if (got?.proposal !== undefined) {
      this.stopFollowing();
      await this.finished(got.proposal);
    }
  }

  /** Stops a running request. */
  async stop(): Promise<void> {
    const id = this.state.proposal?.id ?? "";
    if ((await this.ask("stop", () => this.client.cancelProposal({ id }))) !== undefined) {
      this.stopFollowing();
      this.clear(this.state.proposal?.prompt);
    }
  }

  /** Chooses a group of changes or leaves it out, and shows the documents that gives. */
  toggle(group: number): Promise<void> {
    const chosen = new Set(this.state.chosen);
    if (!chosen.delete(group)) {
      chosen.add(group);
    }
    this.store.setState({ chosen });
    return this.preview();
  }

  /** Shows the draft, or the draft with the chosen changes; the draft may have changed in the meantime. */
  look(shown: Shown): Promise<void> {
    this.store.setState({ shown });
    return shown === "after" && this.state.phase === "ready" ? this.preview() : Promise.resolve();
  }

  /** Writes the chosen changes to the drafts as one step that can be undone; undefined when it was refused. */
  async accept(drafts: Drafts): Promise<Accepted | undefined> {
    const { proposal, chosen, before } = this.state;
    if (proposal === undefined) {
      return undefined;
    }
    const ids = changeIds(proposal.changes, chosen);
    const accepted = await this.ask("accept", () => acceptProposal(this.client, drafts, proposal, ids, before));
    if (accepted !== undefined) {
      this.clear();
    }
    return accepted;
  }

  /** Closes the proposal without writing anything. */
  async reject(): Promise<boolean> {
    const id = this.state.proposal?.id ?? "";
    const done = (await this.ask("reject", () => this.client.rejectProposal({ id }))) !== undefined;
    if (done) {
      this.clear();
    }
    return done;
  }

  /** Puts the request aside: a finished one stays in the list of requests, and a failed one is forgotten. */
  close(prompt?: string): void {
    this.stopFollowing();
    this.clear(prompt);
  }

  /** The canvas is closed. */
  dispose(): void {
    this.stopFollowing();
  }

  private clear(prompt = ""): void {
    this.previews += 1;
    this.store.setState({ ...NO_REQUEST, prompt });
  }

  private stopFollowing(): void {
    this.following?.abort();
    this.following = undefined;
  }

  /** Runs one call: `busy` while it runs, its error kept for the panel. Undefined when it failed. */
  private async ask<T>(doing: Doing, call: () => Promise<T>): Promise<T | undefined> {
    this.store.setState({ busy: doing, failure: undefined });
    try {
      return await call();
    } catch (error) {
      this.store.setState({ failure: { doing, error } });
      return undefined;
    } finally {
      this.store.setState({ busy: undefined });
    }
  }

  private async begin(doing: Doing, call: () => Promise<AiProposal | undefined>): Promise<boolean> {
    const proposal = await this.ask(doing, async () => {
      await this.options.saved();
      return await call();
    });
    if (proposal === undefined) {
      return false;
    }
    this.show(proposal);
    return true;
  }

  /** Shows a running request and follows it. */
  private show(proposal: AiProposal): void {
    this.stopFollowing();
    this.previews += 1;
    this.store.setState({ ...NO_REQUEST, phase: "running", prompt: "", proposal });
    const following = new AbortController();
    this.following = following;
    void this.follow(proposal.id, following.signal);
  }

  /** Follows a request to its end. Losing the connection loses nothing: the request goes on, and so does this. */
  private async follow(id: string, signal: AbortSignal): Promise<void> {
    for (let attempt = 0; ; attempt += 1) {
      const heard = await this.watch(id, signal);
      if (heard === "end") {
        return;
      }
      if (heard === "something") {
        attempt = 0;
      }
      this.store.setState((s) => ({ progress: { ...s.progress, lost: true } }));
      await this.sleep(backoffMs(attempt));
    }
  }

  /** Listens once: to the end of the request, or until the connection is lost, with or without having heard anything. */
  private async watch(id: string, signal: AbortSignal): Promise<"end" | "something" | "nothing"> {
    let heard: "something" | "nothing" = "nothing";
    try {
      for await (const message of this.client.watchProposal({ id }, { signal })) {
        if (signal.aborted) {
          return "end";
        }
        heard = "something";
        if (message.proposal !== undefined) {
          await this.finished(message.proposal);
          return "end";
        }
        this.progress(message);
      }
    } catch (error) {
      if (!signal.aborted && isFinal(error)) {
        this.store.setState({ ...NO_REQUEST, failure: { doing: "watch", error } });
        return "end";
      }
    }
    return signal.aborted ? "end" : heard;
  }

  /** A step of the running request: its words, and the documents that changed since the last one. */
  private progress(message: WatchProposalResponse): void {
    const queued = message.status === AiProposalStatus.QUEUED;
    this.store.setState((s) => {
      if (message.stage === AiStage.UNSPECIFIED) {
        // Only the status is news, or nothing is: the connection is kept open.
        return { progress: { ...s.progress, queued, lost: false } };
      }
      const { stage, items, attempt, findings, applied } = message;
      const changed: Record<string, JsonValue> = {};
      for (const d of message.documents) {
        const content = jsonOf(d.content);
        if (content !== undefined) {
          changed[d.path] = content;
        }
      }
      return {
        progress: { queued, stage, items, attempt, findings, applied, lost: false },
        ...(message.documents.length === 0 ? {} : { documents: { ...s.documents, ...changed } }),
      };
    });
  }

  /** The request has ended: its changes wait for a decision, or there is a reason why there are none. */
  private async finished(proposal: AiProposal): Promise<void> {
    if (proposal.status === AiProposalStatus.READY) {
      const chosen = chosenAtFirst(groupsOf(proposal.changes));
      this.store.setState((s) => ({ ...NO_REQUEST, phase: "ready", documents: s.documents, proposal, chosen }));
      await this.preview();
    } else if (proposal.status === AiProposalStatus.FAILED) {
      this.store.setState({ ...NO_REQUEST, phase: "failed", proposal });
    } else {
      // Cancelled, or decided in another tab.
      this.clear(proposal.status === AiProposalStatus.CANCELLED ? proposal.prompt : "");
    }
  }

  /** Asks for the documents with the chosen changes, and which of those no longer fit the draft. */
  private async preview(): Promise<void> {
    const { proposal, chosen } = this.state;
    this.previews += 1;
    const asked = this.previews;
    if (proposal === undefined) {
      return;
    }
    const changes = changeIds(proposal.changes, chosen);
    if (changes.length === 0) {
      // An empty list would ask for all of them.
      this.store.setState({ documents: NOTHING, conflicts: [], failure: undefined });
      return;
    }
    try {
      await this.options.saved();
      const res = await this.client.previewProposal({ id: proposal.id, changes });
      if (asked === this.previews) {
        this.store.setState({
          documents: documentsOf(res.after),
          before: documentsOf(res.before),
          conflicts: res.conflicts,
          failure: undefined,
        });
      }
    } catch (error) {
      if (asked === this.previews) {
        this.store.setState({ failure: { doing: "preview", error } });
      }
    }
  }
}
