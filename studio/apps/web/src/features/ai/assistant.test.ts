// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { Code, ConnectError, createRouterTransport, type Interceptor } from "@connectrpc/connect";
import { AiProposalStatus, AiStage, AiTask } from "@plux/api";
import { waitFor } from "@testing-library/react";
import { type AiFixture, aiServices, bytes, change } from "../../test-ai.ts";
import { Assistant } from "./assistant.ts";

const page = (title: string) => ({ kind: "page", id: "p", title });
const path = "pages/p.page.json";

/** Two free changes and one that needs a decision of its own. */
const result = {
  summary: "A better title.",
  changes: [
    change(1, "setValue", { target: "p", path: "/title", file: path }),
    change(2, "setValue", { target: "p", path: "/route", file: path }),
    change(3, "setValue", { target: "p", path: "/secure", file: path, security: ["Screenshots become possible."] }),
  ],
};
const outcome: AiFixture["outcome"] = (ids) => ({ [path]: { before: page("Home"), after: page(ids.join("+")) } });

function assistant(fx: AiFixture, options: { interceptors?: Interceptor[]; saved?: () => Promise<void> } = {}) {
  const transport = createRouterTransport(({ service }) => aiServices(service, fx, () => undefined), {
    transport: { interceptors: options.interceptors ?? [] },
  });
  const a = new Assistant({
    transport,
    appId: "app1",
    pluginId: "pl",
    saved: options.saved ?? (() => Promise.resolve()),
    sleep: () => Promise.resolve(),
  });
  return { a, state: () => a.store.getState() };
}

/** Holds the end of the request until it is let go. */
function gate() {
  let open = () => undefined as undefined;
  const closed = new Promise<void>((resolve) => {
    open = () => resolve() as undefined;
  });
  return { closed, open: () => open() };
}

const target = { document: path, nodeIds: ["n1"] };

describe("[AI-010] asking", () => {
  test("a new screen names no document, a change names what it is about", async () => {
    const fx: AiFixture = { started: [], result, outcome };
    const { a } = assistant(fx);
    expect(await a.start("create", "A login page", target)).toBe(true);
    expect(await a.start("change", "Make it blue", target)).toBe(true);
    expect(fx.started?.map((r) => [r.task, r.prompt, r.document, r.nodeIds])).toEqual([
      [AiTask.PAGE, "A login page", "", []],
      [AiTask.EDIT, "Make it blue", path, ["n1"]],
    ]);
  });

  test("the open edits are saved first, since the model reads the draft", async () => {
    const order: string[] = [];
    const fx: AiFixture = { result, outcome };
    const { a } = assistant(fx, {
      saved: async () => {
        order.push(`saved, ${fx.started?.length ?? 0} asked`);
      },
    });
    fx.started = [];
    await a.start("create", "A login page", undefined);
    expect(order[0]).toBe("saved, 0 asked");
  });

  test("a refused request keeps the text and says why", async () => {
    const { a, state } = assistant({ refuse: { startProposal: "PLX-9007: the hour's requests are used" } });
    a.setPrompt("A login page");
    expect(await a.start("create", "A login page", undefined)).toBe(false);
    expect(state()).toMatchObject({
      phase: "idle",
      prompt: "A login page",
      failure: { doing: "start" },
      busy: undefined,
    });
  });
});

describe("[AI-006] following a request", () => {
  test("its steps and the documents so far arrive before it ends", async () => {
    const { closed, open } = gate();
    const fx: AiFixture = {
      steps: [
        { status: AiProposalStatus.RUNNING, stage: AiStage.READING, items: ["Text", "Column"] },
        {
          status: AiProposalStatus.RUNNING,
          stage: AiStage.WRITING,
          applied: 1,
          documents: [{ path, content: bytes(page("half")) }],
        },
        // A sign of life says nothing new.
        { status: AiProposalStatus.RUNNING },
      ],
      gate: closed,
      result,
      outcome,
    };
    const { a, state } = assistant(fx);
    await a.start("create", "A login page", undefined);
    await waitFor(() => expect(state().documents).toEqual({ [path]: page("half") }));
    expect(state()).toMatchObject({
      phase: "running",
      progress: { queued: false, stage: AiStage.WRITING, applied: 1 },
    });
    open();
    await waitFor(() => expect(state().phase).toBe("ready"));
  });

  test("a lost connection is made again and the request goes on [AI-006]", async () => {
    let broken = 2;
    const { a, state } = assistant(
      { result, outcome },
      {
        interceptors: [
          (next) => (req) => {
            if (req.method.localName === "watchProposal" && broken > 0) {
              broken -= 1;
              throw new ConnectError("the proxy went away", Code.Unavailable);
            }
            return next(req);
          },
        ],
      },
    );
    await a.start("create", "A login page", undefined);
    await waitFor(() => expect(state().phase).toBe("ready"));
    expect(broken).toBe(0);
    expect(state().failure).toBeUndefined();
  });

  test("a request the person may no longer see is not asked for again", async () => {
    let asked = 0;
    const { a, state } = assistant(
      {},
      {
        interceptors: [
          (next) => (req) => {
            if (req.method.localName === "watchProposal") {
              asked += 1;
              throw new ConnectError("no access", Code.PermissionDenied);
            }
            return next(req);
          },
        ],
      },
    );
    await a.start("create", "A login page", undefined);
    await waitFor(() => expect(state().failure?.doing).toBe("watch"));
    expect(state().phase).toBe("idle");
    expect(asked).toBe(1);
  });

  test("stopping gives the text back", async () => {
    const { closed } = gate();
    const fx: AiFixture = { gate: closed, ended: [] };
    const { a, state } = assistant(fx);
    await a.start("create", "A login page", undefined);
    await a.stop();
    expect(fx.ended).toEqual(["proposal-1"]);
    expect(state()).toMatchObject({ phase: "idle", prompt: "A login page", proposal: undefined });
  });

  test("a failed request keeps its reason until it is put aside", async () => {
    const failed = { status: AiProposalStatus.FAILED, errorCode: "PLX-9010", errorMessage: "The answer did not fit." };
    const { a, state } = assistant({ result: failed });
    await a.start("create", "A login page", undefined);
    await waitFor(() => expect(state().phase).toBe("failed"));
    expect(state().proposal?.errorMessage).toBe("The answer did not fit.");
    a.close("A login page");
    expect(state()).toMatchObject({ phase: "idle", prompt: "A login page" });
  });
});

describe("[AI-005] choosing and deciding", () => {
  const ready = async (fx: AiFixture = {}) => {
    const all: AiFixture = { result, outcome, previewed: [], ended: [], ...fx };
    const made = assistant(all);
    await made.a.start("change", "Make it blue", target);
    await waitFor(() => expect(made.state().phase).toBe("ready"));
    await waitFor(() => expect(Object.keys(made.state().documents)).toHaveLength(1));
    return { ...made, fx: all };
  };

  test("what needs a decision of its own is not chosen, and the preview has only the chosen ones [AI-042]", async () => {
    const { a, state, fx } = await ready();
    expect(fx.previewed).toEqual([[1, 2]]);
    expect(state().documents).toEqual({ [path]: page("1+2") });
    expect(state().before).toEqual({ [path]: page("Home") });
    await a.toggle(3);
    expect(state().documents).toEqual({ [path]: page("1+2+3") });
    await a.toggle(1);
    expect(fx.previewed?.at(-1)).toEqual([2, 3]);
  });

  test("choosing nothing shows the draft and asks nothing: an empty list would mean all of them", async () => {
    const { a, state, fx } = await ready();
    await a.toggle(1);
    await a.toggle(2);
    expect(state().documents).toEqual({});
    expect(fx.previewed).toEqual([[1, 2], [2]]);
  });

  test("the answer to an older choice does not replace the newer one", async () => {
    const waits: (() => void)[] = [];
    let hold = false;
    const slow: Interceptor = (next) => async (req) => {
      const answer = await next(req);
      if (req.method.localName === "previewProposal" && hold) {
        await new Promise<void>((resolve) => waits.push(resolve));
      }
      return answer;
    };
    const { a, state } = assistant({ result, outcome }, { interceptors: [slow] });
    await a.start("change", "Make it blue", target);
    await waitFor(() => expect(Object.keys(state().documents)).toHaveLength(1));
    hold = true;
    const first = a.toggle(1);
    const second = a.toggle(2);
    await waitFor(() => expect(waits).toHaveLength(1));
    waits[0]?.();
    await Promise.all([first, second]);
    expect(state().documents).toEqual({});
  });

  test("looking at the draft and back asks again: the draft may have changed", async () => {
    const { a, state, fx } = await ready();
    await a.look("before");
    expect(state().shown).toBe("before");
    expect(fx.previewed).toHaveLength(1);
    await a.look("after");
    expect(fx.previewed).toHaveLength(2);
  });

  test("a preview that fails says so and leaves the choice", async () => {
    const { a, state, fx } = await ready();
    fx.refuse = { previewProposal: "PLX-9011: the proposal has expired" };
    await a.toggle(3);
    expect(state()).toMatchObject({ phase: "ready", failure: { doing: "preview" } });
    expect(state().chosen.has(3)).toBe(true);
    await a.look("after");
    expect(state().failure).toBeUndefined();
  });

  test("another wish replaces the proposal", async () => {
    const { a, state, fx } = await ready({ refined: [] });
    expect(await a.refine("Smaller")).toBe(true);
    expect(fx.refined).toEqual([{ id: "proposal-1", prompt: "Smaller" }]);
    expect(state().proposal?.id).toBe("proposal-2");
  });

  test("rejecting closes it, and a refused rejection keeps it", async () => {
    const kept = await ready({ refuse: { rejectProposal: "PLX-9011: decided already" } });
    expect(await kept.a.reject()).toBe(false);
    expect(kept.state()).toMatchObject({ phase: "ready", failure: { doing: "reject" } });
    expect(await kept.a.reject()).toBe(true);
    expect(kept.state()).toMatchObject({ phase: "idle", documents: {}, failure: undefined });
    expect(kept.fx.ended).toEqual(["proposal-1"]);
  });
});

describe("[AI-006] requests of before", () => {
  const before = (status: AiProposalStatus) => ({
    id: "old",
    prompt: "A login page",
    pluginId: "pl",
    status,
    ...result,
  });

  test("a finished one opens with its changes, which a list does not have", async () => {
    const { a, state } = assistant({ proposals: [before(AiProposalStatus.READY)], outcome });
    const listed = { id: "old", status: AiProposalStatus.READY } as Parameters<Assistant["open"]>[0];
    await a.open(listed);
    expect(state()).toMatchObject({ phase: "ready", documents: { [path]: page("1+2") } });
    expect(state().proposal?.changes).toHaveLength(3);
  });

  test("a running one is followed again", async () => {
    const { a, state } = assistant({ proposals: [before(AiProposalStatus.RUNNING)], result, outcome });
    await a.open({ id: "old", status: AiProposalStatus.RUNNING } as Parameters<Assistant["open"]>[0]);
    await waitFor(() => expect(state().phase).toBe("ready"));
  });

  test("one that was decided elsewhere meanwhile shows nothing to decide", async () => {
    const { a, state } = assistant({ proposals: [before(AiProposalStatus.APPLIED)] });
    await a.open({ id: "old", status: AiProposalStatus.READY } as Parameters<Assistant["open"]>[0]);
    expect(state()).toMatchObject({ phase: "idle", proposal: undefined, failure: undefined });
  });
});
