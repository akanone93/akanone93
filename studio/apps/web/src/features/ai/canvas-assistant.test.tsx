// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, mock, test } from "bun:test";
import { AiProposalStatus, AiStage, AiTask } from "@plux/api";
import type { ScreenDocument } from "@plux/canvas";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { type AiFixture, type AiOutcome, bytes, change } from "../../test-ai.ts";
import { orgA, renderApp, type Upstream } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import type { MonacoViewProps } from "../json-editor/monaco-view.types.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";

// Monaco does not run in the test DOM: its two sides are shown as text.
mock.module("../json-editor/monaco-view.tsx", () => ({
  default: ({ label, baseline, value }: MonacoViewProps) => (
    <textarea readOnly aria-label={label} value={value} data-older={baseline} />
  ),
}));

afterEach(cleanup);

const text = (id: string, data: string) => ({ id, type: "Text", props: { data } });
const page = (id: string, title: string, children: unknown[], rest: object = {}) => ({
  id,
  key: id,
  title,
  route: id,
  kind: "page",
  pageKind: "screen",
  ...rest,
  root: {
    id: `${id}-root`,
    slots: { body: { id: `${id}-body`, type: "Column", children } },
  },
});
const plugin = (...pages: string[]) => ({ id: "pl", kind: "plugin", entryPage: "home", pages });
const home = page("home", "Home", [text("greeting", "Hello")]);
const documents = [
  { kind: "plugin", path: "plugin.json", json: plugin("home") },
  { kind: "page", path: "pages/home.page.json", json: home },
];

/** A canvas that keeps the screens it was last given. */
function canvas() {
  const drawn = new Map<string, ScreenDocument>();
  const surface: CanvasSurface = {
    layoutScreens: (docs) => {
      drawn.clear();
      for (const d of docs) {
        drawn.set(d.id, d);
      }
      return Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 })));
    },
    setViewport: () => undefined,
    pan: () => undefined,
    zoomAbout: () => undefined,
    viewport: { x: 0, y: 0, zoom: 1 },
    setSelection: () => undefined,
    dispose: () => undefined,
  };
  return { drawn: () => JSON.stringify([...drawn.values()]), factory: () => surface };
}

/** "Say it friendlier": one text changes, one is new, and screenshots are allowed, which needs a decision of its own. */
const friendlier: NonNullable<AiFixture["result"]> = {
  prompt: "Say it friendlier",
  summary: "The greeting is warmer.",
  changes: [
    change(1, "setValue", {
      target: "greeting",
      path: "/props/data",
      file: "pages/home.page.json",
      before: "Hello",
      after: "Welcome back",
    }),
    change(2, "insertNode", {
      target: "home-body",
      node: "wave",
      file: "pages/home.page.json",
      after: text("wave", "Nice to see you"),
    }),
    change(3, "unsetValue", {
      target: "home",
      path: "/screenshotProtection",
      file: "pages/home.page.json",
      before: true,
      security: ["The screen loses its protection against screenshots."],
    }),
  ],
};
const outcome = (ids: readonly number[]): AiOutcome => ({
  "pages/home.page.json": {
    before: home,
    after: page("home", "Home", [
      text("greeting", ids.includes(1) ? "Welcome back" : "Hello"),
      ...(ids.includes(2) ? [text("wave", "Nice to see you")] : []),
    ]),
  },
});

const path = `/o/${orgA}/apps/app1/plugins/pl`;

async function open(ai: AiFixture, rest: Partial<Upstream> = {}) {
  const c = canvas();
  let edit: EditSession | undefined;
  renderApp(path, {
    documents,
    surface: c.factory,
    ai,
    permissions: ["plugin.read", "plugin.edit"],
    editor: (e) => (edit = e),
    ...rest,
  });
  fireEvent.click(await screen.findByRole("tab", { name: "AI" }, { timeout: 5000 }));
  await waitFor(() => expect(edit?.store.getState().docs["pages/home.page.json"]).toBeDefined());
  const draft = (file = "pages/home.page.json") => JSON.stringify(edit?.store.getState().docs[file]?.content);
  return { ...c, draft, edit: () => edit as EditSession };
}

/** Asks for a change of the only screen and waits for the proposal. */
async function proposed(ai: AiFixture = {}, rest: Partial<Upstream> = {}) {
  const fx: AiFixture = { result: friendlier, outcome, started: [], previewed: [], applied: [], ended: [], ...ai };
  const opened = await open(fx, rest);
  await write("Change", "Describe the change", "Say it friendlier");
  fireEvent.click(await enabled("Propose change"));
  await screen.findByText("The greeting is warmer.", {}, { timeout: 5000 });
  return { ...opened, fx };
}

const enabled = async (name: string) => {
  const button = await screen.findByRole("button", { name });
  await waitFor(() => expect(button.matches(":disabled, [aria-disabled=true]")).toBe(false));
  return button;
};

async function write(mode: string, field: string, prompt: string) {
  fireEvent.click(within(await screen.findByRole("group", { name: "What to do" })).getByRole("button", { name: mode }));
  fireEvent.change(await screen.findByRole("textbox", { name: field }), { target: { value: prompt } });
}

/** The action bar's button, beside the choice of the same name in the pane. */
const newScreen = () =>
  fireEvent.click(
    within(screen.getByRole("toolbar", { name: "Canvas actions" })).getByRole("button", { name: "New screen" }),
  );

describe("[AI-005] a proposal on the plugin canvas", () => {
  test("shows on the canvas with nothing of it in the draft, until it is accepted", async () => {
    const { drawn, draft, fx } = await proposed();
    expect(fx.started?.[0]).toMatchObject({
      document: "pages/home.page.json",
      nodeIds: [],
      prompt: "Say it friendlier",
    });
    await waitFor(() => expect(drawn()).toContain("Welcome back"));
    expect(drawn()).toContain("Nice to see you");
    expect(draft()).toContain("Hello");
    expect(screen.getByText("AI preview. Nothing is in the draft yet.")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Before" }));
    await waitFor(() => expect(drawn()).not.toContain("Welcome back"));
    fireEvent.click(screen.getByRole("button", { name: "After" }));
    await waitFor(() => expect(drawn()).toContain("Welcome back"));

    fireEvent.click(await enabled("Accept 2 of 3 changes"));
    await waitFor(() => expect(draft()).toContain("Welcome back"));
    expect(fx.applied?.[0]).toMatchObject({ id: "proposal-1", changes: [1, 2] });
    expect(fx.applied?.[0]?.sessionId).not.toBe("");
    expect(await screen.findByText("2 changes are in the draft. Undo takes them back as one step.")).toBeTruthy();
    // The pane is free for the next request.
    expect(await screen.findByRole("textbox", { name: "Describe the change" })).toBeTruthy();
  });

  test("undo takes all of an accepted proposal back in one step [STU-069]", async () => {
    const { drawn, draft, edit } = await proposed({}, { sent: [] });
    fireEvent.click(await enabled("Accept 2 of 3 changes"));
    await waitFor(() => expect(draft()).toContain("Welcome back"));
    await enabled("Undo");
    fireEvent.keyDown(screen.getByRole("application"), { key: "z", code: "KeyZ", ctrlKey: true });
    await waitFor(() => expect(draft()).toBe(JSON.stringify(home)));
    edit().flushAll();
    await waitFor(() => expect(drawn()).toContain("Hello"));
    expect(drawn()).not.toContain("Nice to see you");
  });

  test("a new screen joins the plugin, and undo removes it", async () => {
    const login = page("login", "Sign in", [text("hint", "Your e-mail")]);
    const deletedDocuments: string[] = [];
    const { drawn, edit } = await open(
      {
        result: {
          summary: "A sign-in screen.",
          changes: [change(1, "createDocument", { node: "login", file: "pages/login.page.json", after: login })],
        },
        outcome: () => ({
          "pages/login.page.json": { before: null, after: login },
          "plugin.json": { before: plugin("home"), after: plugin("home", "login") },
        }),
      },
      { deletedDocuments },
    );
    await write("New screen", "Describe the screen", "A sign-in screen");
    fireEvent.click(await enabled("Create screen"));
    expect(await screen.findByRole("button", { name: "Show on the canvas: New screen Sign in" })).toBeTruthy();
    await waitFor(() => expect(drawn()).toContain("Your e-mail"));
    expect(edit().store.getState().docs["pages/login.page.json"]).toBeUndefined();

    fireEvent.click(await enabled("Accept the change"));
    await waitFor(() => expect(edit().store.getState().docs["pages/login.page.json"]).toBeDefined());
    await enabled("Undo");
    fireEvent.keyDown(screen.getByRole("application"), { key: "z", code: "KeyZ", ctrlKey: true });
    await waitFor(() => expect(deletedDocuments).toEqual(["pages/login.page.json"]));
    expect(JSON.stringify(edit().store.getState().docs["plugin.json"]?.content)).not.toContain("login");
  });

  test("a change relevant for security is not chosen and says why [AI-042]", async () => {
    const { fx } = await proposed();
    const box = screen.getByRole("checkbox", { name: /Clear screenshotProtection/ });
    expect(box.getAttribute("aria-checked")).toBe("false");
    expect(screen.getByText("The screen loses its protection against screenshots.")).toBeTruthy();
    expect(screen.getByText("Needs your decision")).toBeTruthy();
    fireEvent.click(box);
    fireEvent.click(await enabled("Accept all 3 changes"));
    await waitFor(() => expect(fx.applied?.[0]?.changes).toEqual([1, 2, 3]));
  });

  test("a change that is left out is not on the canvas", async () => {
    const { drawn } = await proposed();
    await waitFor(() => expect(drawn()).toContain("Nice to see you"));
    fireEvent.click(screen.getByRole("checkbox", { name: /Add Text/ }));
    await waitFor(() => expect(drawn()).not.toContain("Nice to see you"));
    expect(drawn()).toContain("Welcome back");
    expect(await enabled("Accept 1 of 3 changes")).toBeTruthy();
  });

  test("nothing can be edited or copied while the canvas shows the proposal", async () => {
    const { draft } = await proposed();
    const before = draft();
    fireEvent.keyDown(screen.getByRole("application"), { key: "d", code: "KeyD", ctrlKey: true });
    newScreen();
    expect(await screen.findByText(/Accept or reject them first/)).toBeTruthy();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(draft()).toBe(before);
    // The draft itself can be edited again.
    fireEvent.click(screen.getByRole("button", { name: "Before" }));
    await waitFor(() => expect(screen.queryByText(/Accept or reject them first/) === null).toBe(true));
    newScreen();
    expect(await screen.findByRole("dialog", { name: "New screen" })).toBeTruthy();
  });

  test("a conflict is announced, and what was left out is said after accepting", async () => {
    await proposed({ conflicts: [{ change: 2, reason: "The column is gone." }] });
    expect(await screen.findByText(/The column is gone/)).toBeTruthy();
    expect(screen.getByText(/One chosen change no longer fits/)).toBeTruthy();
  });

  test("rejecting leaves the draft and the canvas as they were", async () => {
    const { drawn, draft, fx } = await proposed();
    await waitFor(() => expect(drawn()).toContain("Welcome back"));
    fireEvent.click(await enabled("Reject"));
    await waitFor(() => expect(drawn()).not.toContain("Welcome back"));
    expect(fx.ended).toEqual(["proposal-1"]);
    expect(draft()).toBe(JSON.stringify(home));
  });

  test("a refused acceptance keeps the proposal and gives the reason", async () => {
    const { draft } = await proposed({ refuse: { applyProposal: "PLX-9011: the proposal has expired" } });
    fireEvent.click(await enabled("Accept 2 of 3 changes"));
    expect(await screen.findByText(/the proposal has expired/)).toBeTruthy();
    expect(draft()).toBe(JSON.stringify(home));
    expect(await enabled("Accept 2 of 3 changes")).toBeTruthy();
  });

  test("the changes can be compared as JSON", async () => {
    await proposed();
    fireEvent.click(await enabled("Side by side"));
    const dialog = await screen.findByRole("dialog", { name: "Compare the proposal with the draft" });
    fireEvent.click(await within(dialog).findByRole("button", { name: "JSON" }));
    const diff = await within(dialog).findByRole("textbox", { name: "The document before and after the proposal" });
    expect((diff as HTMLTextAreaElement).value).toContain('"data": "Welcome back"');
    expect(diff.dataset["older"]).toContain('"data": "Hello"');
  });
});

describe("[AI-006] a request on its way", () => {
  test("says what the model does, shows what has arrived, and can be stopped", async () => {
    const never = new Promise<void>(() => undefined);
    const fx: AiFixture = {
      steps: [
        {
          status: AiProposalStatus.RUNNING,
          stage: AiStage.WRITING,
          applied: 1,
          documents: [{ path: "pages/home.page.json", content: bytes(outcome([1])["pages/home.page.json"]?.after) }],
        },
      ],
      gate: never,
      ended: [],
    };
    const { drawn, draft } = await open(fx);
    await write("Change", "Describe the change", "Say it friendlier");
    fireEvent.click(await enabled("Propose change"));
    expect(await screen.findByText("Writing, one change so far")).toBeTruthy();
    await waitFor(() => expect(drawn()).toContain("Welcome back"));
    expect(draft()).toBe(JSON.stringify(home));
    fireEvent.click(await enabled("Stop"));
    const field = (await screen.findByRole("textbox", { name: "Describe the change" })) as HTMLTextAreaElement;
    expect(field.value).toBe("Say it friendlier");
    expect(fx.ended).toEqual(["proposal-1"]);
    await waitFor(() => expect(drawn()).not.toContain("Welcome back"));
  });

  test("a request that fails says why and what was still wrong", async () => {
    await open({
      result: {
        status: AiProposalStatus.FAILED,
        errorCode: "PLX-9010",
        errorMessage: "The model did not give a valid answer.",
        errors: [{ code: "PLX-2001", message: "The widget Foo is not known." }],
      },
    });
    await write("New screen", "Describe the screen", "A sign-in screen");
    fireEvent.click(await enabled("Create screen"));
    expect(await screen.findByText(/The model did not give a valid answer/)).toBeTruthy();
    expect(screen.getByText(/The widget Foo is not known/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Edit the request" }));
    const field = (await screen.findByRole("textbox", { name: "Describe the screen" })) as HTMLTextAreaElement;
    expect(field.value).toBe("A sign-in screen");
  });

  test("an earlier request that waits for a decision opens again", async () => {
    await open({
      proposals: [
        { id: "old", pluginId: "pl", status: AiProposalStatus.READY, ...friendlier },
        { id: "older", pluginId: "pl", status: AiProposalStatus.REJECTED, prompt: "A blue button" },
        { id: "other", pluginId: "elsewhere", status: AiProposalStatus.READY, prompt: "Not of this plugin" },
      ],
      outcome,
    });
    const list = await screen.findByRole("region", { name: "Earlier requests" });
    expect(within(list).queryByText("Not of this plugin")).toBeNull();
    fireEvent.click(within(list).getByRole("button", { name: "Write this request again: A blue button" }));
    const field = (await screen.findByRole("textbox", { name: "Describe the screen" })) as HTMLTextAreaElement;
    expect(field.value).toBe("A blue button");
    fireEvent.click(within(list).getByRole("button", { name: "Open the request: Say it friendlier" }));
    expect(await screen.findByText("The greeting is warmer.")).toBeTruthy();
  });
});

describe("[AI-010] asking on the canvas", () => {
  test("the dialog for a new screen leads to the assistant", async () => {
    await open({});
    newScreen();
    const dialog = await screen.findByRole("dialog", { name: "New screen" });
    fireEvent.click(within(dialog).getByRole("button", { name: "From an AI prompt" }));
    expect(await screen.findByRole("textbox", { name: "Describe the screen" })).toBeTruthy();
  });

  test("a plugin made to be described opens with the assistant asking for its screens, once", async () => {
    const fx: AiFixture = { started: [], result: friendlier, outcome };
    const { router } = renderApp(`${path}?ask=screens`, {
      documents,
      surface: canvas().factory,
      ai: fx,
      permissions: ["plugin.read", "plugin.edit"],
    });
    const field = await screen.findByRole("textbox", { name: "Describe the screens" }, { timeout: 5000 });
    await waitFor(() => expect(router.state.location.search).not.toHaveProperty("ask"));
    fireEvent.change(field, { target: { value: "A shop" } });
    fireEvent.click(await enabled("Create screens"));
    await waitFor(() => expect(fx.started?.map((r) => [r.task, r.document])).toEqual([[AiTask.PLUGIN, ""]]));
  });

  /** The canvas with the flow pay and, on demand, with data sources in the plugin; the requests are recorded. */
  async function withFlow(dataSources: object[] = []) {
    const fx: AiFixture = { started: [], result: friendlier, outcome };
    const manifest = { ...plugin("home"), name: "Shop", dataSources };
    const pay = { kind: "actionGraph", id: "f1", key: "pay", steps: [{ id: "end", action: "stop" }] };
    await open(fx, {
      documents: [
        { kind: "plugin", path: "plugin.json", json: manifest },
        { kind: "page", path: "pages/home.page.json", json: home },
        { kind: "actionGraph", path: "actions/pay.graph.json", json: pay },
      ],
    });
    return { asked: () => fx.started?.map((r) => [r.task, r.document]) };
  }
  const prompt = (field: string, value: string) =>
    fireEvent.change(screen.getByRole("textbox", { name: field }), { target: { value } });

  /** Clicks a button of the list of flows; the assistant then takes the list's place in the inspector. */
  async function inFlows(button: string) {
    fireEvent.click(screen.getByRole("tab", { name: /^Editors/ }));
    const logic = await screen.findByRole("region", { name: "Logic" });
    fireEvent.click(within(logic).getByRole("button", { name: button }));
  }

  test("the list of flows leads to the assistant, to change one", async () => {
    const { asked } = await withFlow();
    await inFlows("Change flow pay with AI");
    expect(await screen.findByText("Changes the flow pay.")).toBeTruthy();
    prompt("Describe the change", "Ask first");
    fireEvent.click(await enabled("Propose change"));
    await waitFor(() => expect(asked()).toEqual([[AiTask.GRAPH, "actions/pay.graph.json"]]));
  });

  test("a new flow is asked for from the list, and in place of a change", async () => {
    const { asked } = await withFlow();
    const newFlow = () => screen.findByRole("textbox", { name: "Describe what the flow does" });
    await inFlows("New flow with AI");
    await newFlow();
    await inFlows("Change flow pay with AI");
    fireEvent.click(await screen.findByRole("button", { name: "Ask for a new flow instead" }));
    await newFlow();
    prompt("Describe what the flow does", "Pay, then say so");
    fireEvent.click(await enabled("Create flow"));
    await waitFor(() => expect(asked()).toEqual([[AiTask.GRAPH, ""]]));
  });

  test("the Data pane leads to the assistant, for mock data of the plugin's data sources", async () => {
    const { asked } = await withFlow([{ id: "d1", name: "offers" }]);
    fireEvent.click(screen.getByRole("tab", { name: "Data" }));
    fireEvent.click(await screen.findByRole("button", { name: /^Data sources/ }));
    fireEvent.click(await screen.findByRole("button", { name: "Mock data with AI" }));
    expect(await screen.findByText(/data sources of Shop/)).toBeTruthy();
    prompt("Describe the data", "Eight teas");
    fireEvent.click(await enabled("Create mock data"));
    await waitFor(() => expect(asked()).toEqual([[AiTask.MOCK, "plugin.json"]]));
  });

  test("mock data cannot be asked for where there is no data source, and the form says so", async () => {
    await open({});
    await write("Mock data", "Describe the data", "Eight teas");
    expect(screen.getByText(/There is no data source to fill/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Create mock data" }).matches(":disabled, [aria-disabled=true]")).toBe(
      true,
    );
  });

  test("says which model answers, where the request goes and how much of the quota is used [AI-040] [AI-041]", async () => {
    await open({ hour: [27, 30], tasks: { edit: { local: true, model: "house-model" } } });
    expect(await screen.findByText(/example-large at Example AI answers/)).toBeTruthy();
    expect(screen.getByText("Requests used this hour: 27 of 30.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Change" }));
    expect(await screen.findByText("house-model answers, inside this installation.")).toBeTruthy();
  });

  test("an organisation without AI is told how to allow it, and nothing can be sent [AI-040]", async () => {
    await open({ tasks: { page: { available: false, code: "PLX-9006", reason: "not allowed" } } });
    await write("New screen", "Describe the screen", "A sign-in screen");
    expect(await screen.findByText(/does not use AI/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Create screen" }).matches(":disabled, [aria-disabled=true]")).toBe(true);
  });

  test("a prompt with a credential is refused with the reason and stays written [AI-040]", async () => {
    await open({ refuse: { startProposal: "PLX-9008: the prompt holds what looks like a key" } });
    await write("New screen", "Describe the screen", "Use the key abc");
    fireEvent.keyDown(screen.getByRole("textbox", { name: "Describe the screen" }), { key: "Enter", ctrlKey: true });
    expect(await screen.findByText(/looks like a key/)).toBeTruthy();
    expect((screen.getByRole("textbox", { name: "Describe the screen" }) as HTMLTextAreaElement).value).toBe(
      "Use the key abc",
    );
  });
});
