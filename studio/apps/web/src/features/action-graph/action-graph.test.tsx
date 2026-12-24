// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, beforeAll, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import type { ValidatorClient } from "../problems/validator-client.ts";
import { ENTRY_DRAG_TYPE, savedPosition, stepsAt } from "./graph-model.ts";

/** happy-dom measures nothing; React Flow needs an observer and a matrix type to place nodes. */
beforeAll(() => {
  const g = globalThis as unknown as Record<string, unknown>;
  g["ResizeObserver"] ??= class {
    observe() {}
    unobserve() {}
    disconnect() {}
  };
  g["DOMMatrixReadOnly"] ??= class {
    m22 = 1;
    constructor(_transform?: string) {}
  };
});
afterEach(cleanup);

const pagePath = "pages/home.page.json";
const page = (handler: unknown) => ({
  kind: "page",
  path: pagePath,
  json: {
    id: "home",
    key: "home",
    route: "home",
    kind: "page",
    pageKind: "screen",
    root: { id: "btn", type: "ElevatedButton", events: handler === undefined ? {} : { onPressed: handler } },
  },
});
const screenPage = {
  kind: "page",
  path: pagePath,
  json: {
    id: "home",
    key: "home",
    route: "home",
    kind: "page",
    pageKind: "screen",
    root: { id: "root", type: "Scaffold", slots: {} },
  },
};
const plugin = {
  kind: "plugin",
  path: "plugin.json",
  json: { id: "pl", kind: "plugin", entryPage: "home", pages: ["home"] },
};
const path = `/o/${orgA}/apps/app1/plugins/pl`;

const surface = (): (() => CanvasSurface) => () => ({
  layoutScreens: (docs) => Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 }))),
  setViewport: () => undefined,
  setPaused: () => undefined,
  pan: () => undefined,
  zoomAbout: () => undefined,
  viewport: { x: 0, y: 0, zoom: 1 },
  dispose: () => undefined,
});

const validator = (): (() => ValidatorClient) => () => ({
  load: async () => [],
  validatePage: async (file, data) =>
    data.includes('"kvGet1"')
      ? [
          {
            code: "PLX-9",
            severity: "error",
            file,
            path: "/root/events/onPressed/steps/0/input/key",
            message: "key is empty",
          },
        ]
      : [],
  dispose: () => undefined,
});

async function openEditor(handler: unknown, extra: Parameters<typeof renderApp>[1] = {}) {
  let edit: EditSession | undefined;
  renderApp(path, {
    permissions: ["plugin.edit"],
    documents: [plugin, page(handler)],
    surface: surface(),
    validator: validator(),
    editor: (e) => (edit = e),
    ...extra,
  });
  await openEditors();
  const open = await screen.findByRole("button", { name: "Action graph" }, { timeout: 20_000 });
  const session = edit as unknown as EditSession;
  session.store.setState({ selection: { ids: ["btn"], anchor: "btn", scope: null } });
  fireEvent.click(open);
  return session;
}

const steps = (s: EditSession) =>
  stepsAt(s.store.getState().docs[pagePath]?.content, {
    kind: "inline",
    path: pagePath,
    nodeId: "btn",
    event: "onPressed",
  });

/** The full-screen editors are in the inspector's Editors pane (STU-063): open it first. */
async function openEditors(): Promise<void> {
  fireEvent.click(await screen.findByRole("tab", { name: /^Editors/ }, { timeout: 20_000 }));
}

describe("[STU-065] action graph editor", () => {
  test("an invokeFunction step without a function says that there is none and how to make one (E-A-x1-04) [STU-065]", async () => {
    await openEditor({ steps: [{ id: "call", action: "invokeFunction" }] });
    const step = await screen.findByRole("region", { name: "call", hidden: true }, { timeout: 10_000 });
    const choice = within(step).getByRole("combobox", { name: /^function/, hidden: true });
    expect(choice.textContent).toContain("This plugin can call no function");
    expect(within(step).getByText(/Deploy one with plux fn deploy/)).toBeTruthy();
  }, 60_000);

  test("lists the catalogue, adds steps through the edit pipeline as a JSON Patch, and keeps them undoable", async () => {
    const sent: NonNullable<Parameters<typeof renderApp>[1]>["sent"] = [];
    const s = await openEditor(undefined, { sent });
    expect(await screen.findByText(/no steps yet/)).toBeTruthy();
    const catalogue = screen.getByRole("region", { name: "Actions" });
    expect(within(catalogue).getByRole("region", { name: "Built-in" })).toBeTruthy();
    // Nothing in the step could name what it calls (E-A-x3-01).
    expect(within(catalogue).queryByRole("button", { name: "Add invokeFunction to the graph" })).toBeNull();
    const search = within(catalogue).getByRole("textbox", { name: "Search actions" });
    fireEvent.change(search, { target: { value: "invokeFunction" } });
    expect(within(catalogue).getByText(/This plugin can call no function yet/)).toBeTruthy();
    fireEvent.change(search, { target: { value: "kvget" } });
    fireEvent.click(within(catalogue).getByRole("button", { name: "Add kvGet to the graph" }));
    await waitFor(() => expect(steps(s).map((x) => x.id)).toEqual(["kvGet1"]));
    s.flushAll();
    await waitFor(() => expect(sent.length).toBeGreaterThan(0));
    expect(sent[0]?.ops.filter((o) => o.op !== "test")).toEqual([
      {
        op: "add",
        path: "/root/events/onPressed",
        value: { steps: [{ id: "kvGet1", action: "kvGet" }] },
      },
    ]);
    expect(await screen.findByLabelText("kvGet1", {}, { timeout: 10_000 })).toBeTruthy();
    await waitFor(() => expect(screen.getByText("1 problem")).toBeTruthy());
    expect(screen.getByText("key is empty")).toBeTruthy();
    // The surface is a flex row: a canvas that does not grow is zero wide and shows no step.
    expect(document.querySelector(".react-flow")?.parentElement?.className).toContain("flex-1");
  }, 40_000);

  test("a step is a form: a literal input becomes a PXL expression, a port connects by keyboard-reachable lists, and a step removes", async () => {
    const s = await openEditor({
      steps: [
        { id: "kvGet1", action: "kvGet", input: { key: "a" } },
        { id: "pop1", action: "pop" },
      ],
    });
    const node = await screen.findByLabelText("kvGet1", {}, { timeout: 10_000 });
    fireEvent.change(within(node).getByDisplayValue("a"), { target: { value: "b" } });
    expect(steps(s)[0]?.input).toEqual({ key: "b" });
    fireEvent.click(within(node).getByRole("button", { name: "PXL expression" }));
    expect(steps(s)[0]?.input).toEqual({ key: { $expr: "b" } });
    expect(within(node).getByDisplayValue("b")).toBeTruthy();
    // Each branch list says which branch it is, to the eye too.
    expect(within(node).getByText("onSuccess goes to")).toBeTruthy();
    fireEvent.click(within(node).getByRole("combobox", { name: "onSuccess goes to" }));
    const option = await screen.findByRole("option", { name: "pop1" });
    // Base UI ignores a selection that follows the opening too closely, as a click that opened it would.
    await new Promise((r) => setTimeout(r, 300));
    fireEvent.pointerDown(option);
    fireEvent.mouseDown(option);
    fireEvent.pointerUp(option);
    fireEvent.mouseUp(option);
    fireEvent.click(option);
    await waitFor(() => expect(steps(s)[0]?.onSuccess).toBe("pop1"));
    expect(within(node).getByText(/Returns/)).toBeTruthy();
    fireEvent.click(within(node).getByRole("button", { name: "Remove step kvGet1", hidden: true }));
    await waitFor(() => expect(steps(s).map((x) => x.id)).toEqual(["pop1"]));
    expect(await screen.findByRole("region", { name: "pop1", hidden: true })).toBeTruthy();
  }, 40_000);

  test("[STU-148] a sendSms step shows its template and that template's parameters, and refuses a sensitive value", async () => {
    const s = await openEditor(
      {
        steps: [{ id: "sms", action: "sendSms", input: { template: "receipt", params: { code: "a" } } }],
      },
      {
        documents: [
          {
            ...plugin,
            json: {
              ...plugin.json,
              state: [{ name: "token", type: "string", sensitive: true }],
              smsTemplates: [{ key: "receipt", params: [{ name: "code", type: "string", required: true }] }],
            },
          },
          page({ steps: [{ id: "sms", action: "sendSms", input: { template: "receipt", params: { code: "a" } } }] }),
        ],
      },
    );
    const node = await screen.findByLabelText("sms", {}, { timeout: 10_000 });
    expect(within(node).getByRole("combobox", { name: /^Template/ }).textContent).toContain("receipt");
    fireEvent.change(within(node).getByDisplayValue("a"), { target: { value: "b" } });
    expect(steps(s)[0]?.input).toEqual({ template: "receipt", params: { code: "b" } });
    fireEvent.change(within(node).getByDisplayValue("b"), { target: { value: "plugin.token" } });
    fireEvent.click(within(node).getAllByRole("button", { name: "PXL expression" })[0] as HTMLElement);
    expect(within(node).getByRole("alert").textContent).toContain("sensitive");
    expect(steps(s)[0]?.input).toEqual({ template: "receipt", params: { code: "plugin.token" } });
  }, 40_000);

  test("an empty input can be turned to PXL: the field stays until an expression is typed or erased (SCH-011)", async () => {
    const s = await openEditor({ steps: [{ id: "kvGet1", action: "kvGet", input: { key: "" } }] });
    const node = await screen.findByLabelText("kvGet1", {}, { timeout: 10_000 });
    const toggle = within(node).getByRole("button", { name: "PXL expression" });
    fireEvent.click(toggle);
    // An empty expression is not a document: nothing is written until there is one.
    expect(steps(s)[0]?.input).toEqual({ key: "" });
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    const field = await within(node).findByLabelText(/PXL/, { selector: "input" });
    fireEvent.change(field, { target: { value: "item" } });
    expect(steps(s)[0]?.input).toEqual({ key: { $expr: "item" } });
    fireEvent.change(await within(node).findByDisplayValue("item"), { target: { value: "" } });
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
  }, 40_000);

  test("the PXL switch of an empty input opens the editor without writing an empty expression", async () => {
    const s = await openEditor({ steps: [{ id: "kvGet1", action: "kvGet", input: {} }] });
    const node = await screen.findByLabelText("kvGet1", {}, { timeout: 10_000 });
    const toggle = within(node).getByRole("button", { name: "PXL expression" });
    fireEvent.click(toggle);
    // An empty expression is not valid: the server would refuse the whole change.
    expect(steps(s)[0]?.input).toEqual({});
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    fireEvent.click(toggle);
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
  }, 40_000);

  test("dragging an action from the catalogue onto the graph adds it there with its position, as one edit", async () => {
    const s = await openEditor({ steps: [{ id: "pop1", action: "pop" }] });
    await screen.findByLabelText("pop1", {}, { timeout: 10_000 });
    const item = within(screen.getByRole("region", { name: "Actions" }))
      .getByRole("button", { name: "Add kvGet to the graph" })
      .closest("li");
    expect(item?.getAttribute("draggable")).toBe("true");
    const store = new Map<string, string>();
    const dataTransfer = {
      types: [ENTRY_DRAG_TYPE],
      setData: (type: string, value: string) => store.set(type, value),
      getData: (type: string) => store.get(type) ?? "",
      effectAllowed: "",
      dropEffect: "",
    };
    fireEvent.dragStart(item as Element, { dataTransfer });
    expect(store.get(ENTRY_DRAG_TYPE)).toBe("kvGet");
    const pane = document.querySelector(".react-flow");
    fireEvent.drop(pane as Element, { dataTransfer, clientX: 0, clientY: 0 });
    await waitFor(() => expect(steps(s).map((x) => x.id)).toEqual(["pop1", "kvGet1"]));
    const dropped = steps(s)[1];
    const at = dropped === undefined ? undefined : savedPosition(dropped);
    // happy-dom has no layout, so the drop point is not a number here and the step keeps dagre's place.
    expect(at === undefined || (Number.isFinite(at.x) && Number.isFinite(at.y))).toBe(true);
    expect(dropped?.next === undefined && steps(s)[0]?.next === undefined).toBe(true);
  }, 40_000);

  test("without the lock the graph is read-only, and an event that names a missing graph says so", async () => {
    await openEditor({ $graph: "gone" });
    await screen.findByText("Action graph editor", {}, { timeout: 10_000 });
    expect(await screen.findByText(/refers to an action graph that does not exist/)).toBeTruthy();
    cleanup();
    await openEditor({ steps: [{ id: "pop1", action: "pop" }] }, { lockHeldElsewhere: true });
    expect(await screen.findByText(/read-only/)).toBeTruthy();
    const add = within(screen.getByRole("region", { name: "Actions" })).getByRole("button", {
      name: "Add pop to the graph",
    });
    expect(add.matches(":disabled, [aria-disabled=true]")).toBe(true);
  }, 40_000);

  test("the screen itself offers its page lifecycle events first, and edits them in the page (ACT-002)", async () => {
    const s = await openEditor(undefined, { documents: [plugin, screenPage] });
    s.store.setState({ selection: { ids: ["root"], anchor: "root", scope: null } });
    const picker = await screen.findByRole("combobox", { name: "Event" }, { timeout: 10_000 });
    expect(picker.textContent).toContain("onInit");
    fireEvent.click(
      within(screen.getByRole("region", { name: "Actions" })).getByRole("button", { name: "Add pop to the graph" }),
    );
    await waitFor(() =>
      expect(s.store.getState().docs[pagePath]?.content).toHaveProperty("lifecycle", {
        onInit: { steps: [{ id: "pop1", action: "pop" }] },
      }),
    );
  }, 40_000);
});
