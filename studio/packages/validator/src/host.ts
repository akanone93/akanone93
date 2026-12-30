// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import {
  type Problem,
  type ProjectFile,
  type PxlOp,
  type ToolName,
  toProblems,
  type ValidatorRequest,
  type ValidatorResponse,
} from "./protocol.ts";

/** The part of a Worker the host uses; a stub implements it in tests. */
export interface ValidatorWorkerLike {
  onmessage: ((e: { data: ValidatorResponse }) => void) | null;
  onerror: ((e: { message?: string }) => void) | null;
  postMessage(message: ValidatorRequest): void;
  terminate(): void;
}

/** A request was replaced by a newer one for the same target, or the host was disposed. */
export class ValidatorCancelled extends Error {
  constructor() {
    super("validation superseded");
    this.name = "ValidatorCancelled";
  }
}

interface Pending {
  /** Requests with the same key supersede each other; `null` never does. */
  readonly key: string | null;
  readonly resolve: (value: unknown) => void;
  readonly reject: (e: Error) => void;
}

/**
 * Talks to the validator worker; the main thread never validates. Every request has an id;
 * a newer `load`, or a newer `validatePage` for other content of the same file, cancels the older one.
 */
export class ValidatorHost {
  readonly #worker: ValidatorWorkerLike;
  readonly #pending = new Map<number, Pending>();
  /** The page checks under way, by file, for whoever asks about the same content. */
  readonly #checks = new Map<string, { readonly data: string; readonly answer: Promise<readonly Problem[]> }>();
  /** Requests wait here until the worker has instantiated the module and said `ready`. */
  #outbox: ValidatorRequest[] | null = [];
  #next = 1;

  constructor(worker: ValidatorWorkerLike) {
    this.#worker = worker;
    worker.onmessage = (e) => this.#receive(e.data);
    worker.onerror = (e) => this.#failAll(new Error(e.message ?? "the validator worker failed"));
  }

  /** Loads the project once; resolves with the project's own problems. */
  load(files: readonly ProjectFile[]): Promise<readonly Problem[]> {
    // A check asked for from here on is of these files, so it shares no answer about the ones before.
    this.#checks.clear();
    return this.#send<readonly Problem[]>("load", (id) => ({ type: "load", id, files }));
  }

  /**
   * Validates one page of the loaded project. The canvas and an editor over it ask about the same edit at the same
   * time: a check of the same content still under way answers both.
   */
  validatePage(file: string, data: string): Promise<readonly Problem[]> {
    const now = this.#checks.get(file);
    if (now?.data === data) {
      return now.answer;
    }
    const answer = this.#send<readonly Problem[]>(`validate:${file}`, (id) => ({ type: "validate", id, file, data }));
    this.#checks.set(file, { data, answer });
    const over = () => {
      if (this.#checks.get(file)?.answer === answer) {
        this.#checks.delete(file);
      }
    };
    answer.then(over, over);
    return answer;
  }

  /**
   * Checks the text channels' flows over the whole loaded project (CHN-005) with `pages`, texts by file, in place of the
   * loaded ones. A newer check supersedes this one.
   */
  validateChannels(pages: Readonly<Record<string, string>>): Promise<readonly Problem[]> {
    return this.#send("channels", (id) => ({ type: "channels", id, pages: JSON.stringify(pages) }));
  }

  /** One PXL language-service request; `offset` counts code points. Answers pile up, none supersedes another. */
  pxl(op: PxlOp, scope: string, src: string, offset: number): Promise<unknown> {
    return this.#send<unknown>(null, (id) => ({ type: "pxl", id, op, scope, src, offset }));
  }

  /** The expression sites of a page of the loaded project and the scopes they read. */
  pxlSites(file: string, data: string): Promise<unknown> {
    return this.#send<unknown>(`sites:${file}`, (id) => ({ type: "sites", id, file, data }));
  }

  /**
   * A batch of design-time evaluations for the canvas preview (ADR-0112), as JSON. Batches pile up, none supersedes
   * another: each asks for different expressions, and the canvas sends each expression once.
   */
  pxlEval(request: string): Promise<unknown> {
    return this.#send<unknown>(null, (id) => ({ type: "eval", id, request }));
  }

  /** A pure tool of the Go module (L-12); answers pile up, none supersedes another. */
  tool(name: ToolName, args: readonly string[]): Promise<unknown> {
    return this.#send<unknown>(null, (id) => ({ type: "tool", id, name, args }));
  }

  /**
   * Checks an edited plugin manifest against the loaded project as a release build does (DAT-001): `app` is the app
   * document the draft goes with, or empty for the loaded one. A newer check of the same manifest supersedes this one.
   */
  async checkPlugin(file: string, data: string, app: string): Promise<readonly Problem[]> {
    const found = await this.#send<unknown>(`plugin:${file}`, (id) => ({
      type: "tool",
      id,
      name: "plugin",
      args: [file, data, app],
    }));
    return Array.isArray(found) ? toProblems(found) : [];
  }

  dispose(): void {
    this.#failAll(new ValidatorCancelled());
    this.#worker.terminate();
  }

  #send<T>(key: string | null, make: (id: number) => ValidatorRequest): Promise<T> {
    for (const [id, p] of this.#pending) {
      if (key !== null && p.key === key) {
        this.#pending.delete(id);
        this.#post({ type: "cancel", id });
        p.reject(new ValidatorCancelled());
      }
    }
    const id = this.#next++;
    return new Promise((resolve, reject) => {
      this.#pending.set(id, { key, resolve: (v) => resolve(v as T), reject });
      this.#post(make(id));
    });
  }

  #post(req: ValidatorRequest): void {
    if (this.#outbox === null) {
      this.#worker.postMessage(req);
    } else if (req.type === "cancel") {
      // Not sent yet: drop the request instead of sending it and its cancellation.
      this.#outbox = this.#outbox.filter((q) => q.id !== req.id);
    } else {
      this.#outbox.push(req);
    }
  }

  #receive(msg: ValidatorResponse): void {
    if (msg.type === "ready") {
      const waiting = this.#outbox ?? [];
      this.#outbox = null;
      for (const req of waiting) {
        this.#worker.postMessage(req);
      }
      return;
    }
    const p = this.#pending.get(msg.id);
    if (p === undefined) {
      return; // superseded: its answer is dropped
    }
    this.#pending.delete(msg.id);
    if (msg.type === "result") {
      p.resolve(msg.problems);
    } else if (msg.type === "value") {
      p.resolve(msg.value);
    } else {
      p.reject(new Error(msg.message));
    }
  }

  #failAll(e: Error): void {
    const all = [...this.#pending.values()];
    this.#pending.clear();
    for (const p of all) {
      p.reject(e);
    }
  }
}
