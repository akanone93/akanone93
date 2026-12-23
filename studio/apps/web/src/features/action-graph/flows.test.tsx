// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, beforeAll, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import type { ValidatorClient } from "../problems/validator-client.ts";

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

type State = NonNullable<Parameters<typeof renderApp>[1]>;

const pagePath = "pages/home.page.json";
const page = (steps: readonly object[], guards: readonly string[] = []) => ({
  kind: "page",
  path: pagePath,
  json: {
    id: "home",
    key: "home",
    title: "Home",
    route: "home",
    kind: "page",
    pageKind: "screen",
    ...(guards.length === 0 ? {} : { routeOptions: { guards: guards.map((g) => ({ $graph: g })) } }),
    root: { id: "btn", type: "ElevatedButton", events: { onPressed: { steps } } },
  },
});
const plugin = {
  kind: "plugin",
  path: "plugin.json",
  json: { id: "pl", key: "shop", kind: "plugin", entryPage: "home", pages: ["home"] },
};
const flow = (id: string, key: string) => ({
  kind: "actionGraph",
  path: `actions/${key}.graph.json`,
  json: { schemaVersion: "1.0.0", kind: "actionGraph", id, key, steps: [{ id: "end", action: "stop" }] },
});

const surface: CanvasSurface = {
  layoutScreens: (docs) => Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 }))),
  setViewport: () => undefined,
  setPaused: () => undefined,
  pan: () => undefined,
  zoomAbout: () => undefined,
  viewport: { x: 0, y: 0, zoom: 1 },
  dispose: () => undefined,
};
const validator: ValidatorClient = {
  load: async () => [],
  validatePage: async () => [],
  dispose: () => undefined,
};

async function open(documents: NonNullable<State["documents"]>, extra: State = {}): Promise<EditSession> {
  let edit: EditSession | undefined;
  renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
    permissions: ["plugin.edit"],
    documents,
    surface: () => surface,
    validator: () => validator,
    editor: (e) => (edit = e),
    ...extra,
  });
  // The first render loads the whole plugin canvas, which takes a while on a cold start.
  await screen.findByRole("tab", { name: /^Editors/ }, { timeout: 20_000 });
  return edit as unknown as EditSession;
}

async function logic(): Promise<HTMLElement> {
  fireEvent.click(screen.getByRole("tab", { name: /^Editors/ }));
  return screen.findByRole("region", { name: "Logic" });
}

/** Picks an option of a select; Base UI ignores a pick made at once after the popup opens. */
async function pick(select: HTMLElement, name: RegExp | string): Promise<void> {
  fireEvent.click(select);
  const option = await screen.findByRole("option", { name });
  await new Promise((r) => setTimeout(r, 400));
  fireEvent.pointerDown(option);
  fireEvent.mouseDown(option);
  fireEvent.pointerUp(option);
  fireEvent.mouseUp(option);
  fireEvent.click(option);
}

const contentOf = (s: EditSession, path: string) => s.store.getState().docs[path]?.content as Record<string, unknown>;

describe("[STU-065] [ACT-061] a plugin's named flows in the Editors pane", () => {
  test("a new flow gets a checked name, is saved as an action graph and opens in the graph editor", async () => {
    const createdDocuments: string[] = [];
    const s = await open([plugin, page([]), flow("f1", "pay")], { createdDocuments });
    const group = await logic();
    expect(within(group).getByRole("button", { name: "Open flow pay" })).toBeTruthy();
    fireEvent.click(within(group).getByRole("button", { name: "New flow" }));
    const dialog = await screen.findByRole("dialog", { name: "New flow" });
    const name = within(dialog).getByRole("textbox", { name: "Name" });
    const create = within(dialog).getByRole("button", { name: "Create" });
    const refused = async (typed: string, message: RegExp) => {
      fireEvent.change(name, { target: { value: typed } });
      expect(await within(dialog).findByText(message)).toBeTruthy();
      expect(create.matches(":disabled, [aria-disabled=true]")).toBe(true);
    };
    await refused("Check Out", /starting with a letter/);
    await refused("pay", /already has an action graph named pay/);
    fireEvent.change(name, { target: { value: "checkout" } });
    fireEvent.click(create);
    const editor = await screen.findByRole("dialog", { name: /Flow checkout/ }, { timeout: 10_000 });
    expect(createdDocuments).toEqual(["actions/checkout.graph.json"]);
    fireEvent.click(await within(editor).findByRole("button", { name: "Add logout to the graph" }));
    await waitFor(() =>
      expect(contentOf(s, "actions/checkout.graph.json")).toMatchObject({
        kind: "actionGraph",
        key: "checkout",
        steps: [{ id: "logout1", action: "logout" }],
      }),
    );
  }, 60_000);

  test("a flow in use is not deleted: the panel lists where; an unused one is, once confirmed (STU-072)", async () => {
    const deletedDocuments: string[] = [];
    await open(
      [
        plugin,
        page([{ id: "call", action: "callFlow", input: { flow: "pay" } }], ["f1"]),
        flow("f1", "pay"),
        flow("f2", "spare"),
      ],
      { deletedDocuments },
    );
    const group = await logic();
    fireEvent.click(within(group).getByRole("button", { name: "Delete flow pay" }));
    const blocked = await screen.findByRole("dialog", { name: "This cannot be deleted yet" });
    expect(within(blocked).getByText(/2 uses/)).toBeTruthy();
    expect(within(blocked).getAllByRole("button", { name: /Home/ }).length).toBe(2);
    fireEvent.click(within(blocked).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(screen.queryByRole("dialog") === null).toBe(true));
    fireEvent.click(within(group).getByRole("button", { name: "Delete flow spare" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Delete flow spare?" });
    fireEvent.click(within(confirm).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(deletedDocuments).toEqual(["actions/spare.graph.json"]));
  }, 60_000);

  test("a flow is neither renamed nor deleted before the app's other plugins are read (E-A-f4-02) [STU-072]", async () => {
    let answer: () => void = () => undefined;
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    await open([plugin, page([]), flow("f1", "pay")], { listingHeld: held });
    const group = await logic();
    const off = () =>
      ["Rename flow pay", "Delete flow pay"].map((name) =>
        within(group).getByRole("button", { name }).matches(":disabled, [aria-disabled=true]"),
      );
    expect(off()).toEqual([true, true]);
    answer();
    await waitFor(() => expect(off()).toEqual([false, false]));
  }, 60_000);

  test("a rename is one change set that every callFlow follows", async () => {
    const changeSets: NonNullable<State["changeSets"]> = [];
    await open(
      [plugin, page([{ id: "call", action: "callFlow", input: { flow: "pay" } }]), flow("f1", "pay"), flow("f2", "b")],
      { changeSets },
    );
    const group = await logic();
    fireEvent.click(within(group).getByRole("button", { name: "Rename flow pay" }));
    const dialog = await screen.findByRole("dialog", { name: "Rename flow pay" });
    const name = within(dialog).getByRole("textbox", { name: "Name" }) as HTMLInputElement;
    expect(name.value).toBe("pay");
    fireEvent.change(name, { target: { value: "checkout" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Rename" }));
    await waitFor(() => expect(changeSets.length).toBe(1), { timeout: 5000 });
    const edits = changeSets[0]?.drafts.flatMap((d) => d.edits) ?? [];
    expect(edits.map((e) => e.path)).toEqual([
      "actions/pay.graph.json",
      "actions/checkout.graph.json",
      "pages/home.page.json",
    ]);
    expect(edits[2]?.patch.map((o) => [o.op, new TextDecoder().decode(o.value)])).toEqual([
      ["test", '"pay"'],
      ["replace", '"checkout"'],
    ]);
  }, 60_000);

  test("a page's guards offer a new flow, made as a guard and set in the same undo step (NAV-009)", async () => {
    const s = await open([plugin, page([])]);
    fireEvent.click(screen.getByRole("tab", { name: /^Page/ }));
    fireEvent.click(await screen.findByRole("button", { name: /^Route/ }));
    const add = await screen.findByRole("combobox", { name: "Add a guard" });
    await pick(add, "New flow…");
    const dialog = await screen.findByRole("dialog", { name: "New flow" });
    expect(within(dialog).getByRole("combobox", { name: "Use" }).textContent).toContain("Page guard");
    fireEvent.change(within(dialog).getByRole("textbox", { name: "Name" }), { target: { value: "require-sign-in" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(() => expect(contentOf(s, "actions/require-sign-in.graph.json")).toBeDefined(), { timeout: 5000 });
    const made = contentOf(s, "actions/require-sign-in.graph.json");
    expect(made["output"]).toBe("GuardResult");
    await waitFor(() =>
      expect(contentOf(s, pagePath)["routeOptions"]).toEqual({ guards: [{ $graph: made["id"] as string }] }),
    );
    expect(await screen.findByRole("button", { name: "Remove guard require-sign-in" })).toBeTruthy();
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(contentOf(s, pagePath)["routeOptions"]).toBeUndefined());
    await waitFor(() => expect(contentOf(s, "actions/require-sign-in.graph.json")).toBeUndefined());
  }, 60_000);

  test("a callFlow step picks its flow from the plugin's flows", async () => {
    const s = await open([
      plugin,
      page([{ id: "call", action: "callFlow", input: { flow: "" } }]),
      flow("f1", "pay"),
      flow("f2", "refund"),
    ]);
    s.store.setState({ selection: { ids: ["btn"], anchor: "btn", scope: null } });
    const group = await logic();
    fireEvent.click(within(group).getByRole("button", { name: "Action graph" }));
    const step = await screen.findByRole("region", { name: "call", hidden: true }, { timeout: 10_000 });
    await pick(within(step).getByRole("combobox", { name: /^flow/, hidden: true }), "refund");
    await waitFor(() =>
      expect(JSON.stringify(contentOf(s, pagePath))).toContain('"action":"callFlow","input":{"flow":"refund"}'),
    );
  }, 60_000);
});
