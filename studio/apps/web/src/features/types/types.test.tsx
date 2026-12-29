// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import type { ValidatorClient } from "../problems/validator-client.ts";

// Booting the whole app takes seconds under the coverage run.
setDefaultTimeout(60_000);
afterEach(cleanup);

type State = NonNullable<Parameters<typeof renderApp>[1]>;
type Json = Record<string, unknown>;

const surface = (): CanvasSurface => ({
  layoutScreens: async (docs) => docs.map((d) => ({ id: d.id, contentHeight: 300 })),
  setViewport: () => undefined,
  setPaused: () => undefined,
  pan: () => undefined,
  zoomAbout: () => undefined,
  viewport: { x: 0, y: 0, zoom: 1 },
  dispose: () => undefined,
});
const validator = (): ValidatorClient => ({
  load: async () => [],
  validatePage: async () => [],
  dispose: () => undefined,
});

const pluginOf = (json: Json = {}) => ({
  kind: "plugin",
  path: "plugin.json",
  json: { id: "pl", key: "bank", name: "Bank", kind: "plugin", entryPage: "home", pages: ["home"], ...json },
});
const page = (json: Json = {}) => ({
  kind: "page",
  path: "pages/home.page.json",
  json: {
    id: "home",
    key: "home",
    title: "Home",
    route: "home",
    kind: "page",
    pageKind: "screen",
    root: { id: "txt", type: "Text" },
    ...json,
  },
});
const loan = { name: "Loan", fields: [{ name: "amount", type: "decimal" }] };
const status = { name: "Status", enum: ["open", "closed"] };

async function openPlugin(documents: NonNullable<State["documents"]>, extra: State = {}): Promise<() => Json> {
  let edit: EditSession | undefined;
  renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
    permissions: ["plugin.edit"],
    documents,
    surface,
    validator,
    editor: (e) => {
      edit = e;
    },
    ...extra,
  });
  fireEvent.click(await screen.findByRole("tab", { name: /^Editors/ }, { timeout: 20_000 }));
  await screen.findByRole("region", { name: "Data" });
  return () => edit?.store.getState().docs["plugin.json"]?.content as Json;
}

/** The list of the declared types; the page draws it anew at every edit. */
const types = () => within(screen.getByRole("region", { name: "Types", hidden: true }));

/** Picks an option of a select; Base UI ignores a pick made at once after the popup opens. */
async function pick(select: HTMLElement, name: string): Promise<void> {
  fireEvent.click(select);
  const option = await screen.findByRole("option", { name });
  await new Promise((r) => setTimeout(r, 400));
  fireEvent.pointerDown(option);
  fireEvent.mouseDown(option);
  fireEvent.pointerUp(option);
  fireEvent.mouseUp(option);
  fireEvent.click(option);
  await waitFor(() => expect(screen.queryByRole("option", { name }) === null).toBe(true));
}

const disabled = (el: HTMLElement) => el.matches(":disabled, [aria-disabled=true]");

describe("[SCH-010] a plugin's declared types in the Editors pane", () => {
  test("an object is declared with its fields, and every picker offers it at once", async () => {
    const plugin = await openPlugin([
      pluginOf({
        types: [status],
        state: [{ id: "s1", name: "loan", type: "string", default: "", persistence: "memory" }],
      }),
      page(),
    ]);
    fireEvent.click(types().getByRole("button", { name: "New type" }));
    const dialog = await screen.findByRole("dialog", { name: "New type" });
    const create = within(dialog).getByRole("button", { name: "Create" });
    const name = within(dialog).getAllByRole("textbox", { name: "Name" })[0] as HTMLElement;
    const refused = async (typed: string, message: RegExp) => {
      fireEvent.change(name, { target: { value: typed } });
      expect(await within(dialog).findByText(message)).toBeTruthy();
      expect(disabled(create)).toBe(true);
    };
    await refused("loan offer", /^Use letters and digits only, starting with a capital/);
    await refused("EdgeInsets", /is the name of a built-in type/);
    await refused("Status", /already a type named Status/);
    fireEvent.change(name, { target: { value: "Offer" } });
    expect(within(dialog).getByText("Give every field a name to go on.")).toBeTruthy();
    const first = within(dialog).getByRole("group", { name: "Field 1" });
    fireEvent.change(within(first).getByRole("textbox", { name: "Name" }), { target: { value: "amount" } });
    const amount = within(dialog).getByRole("group", { name: "amount" });
    await pick(within(amount).getByRole("combobox", { name: "Type: type" }), "decimal");
    fireEvent.click(within(amount).getByRole("checkbox", { name: /^Sensitive/ }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Add field" }));
    const second = within(dialog).getByRole("group", { name: "Field 2" });
    fireEvent.change(within(second).getByRole("textbox", { name: "Name" }), { target: { value: "states" } });
    const states = within(dialog).getByRole("group", { name: "states" });
    await pick(within(states).getByRole("combobox", { name: "Type: one or many" }), "A list or nothing");
    await pick(within(states).getByRole("combobox", { name: "Type: type" }), "Status");
    fireEvent.click(create);
    await waitFor(() =>
      expect(plugin()["types"]).toEqual([
        status,
        {
          name: "Offer",
          fields: [
            { name: "amount", type: "decimal", sensitive: true },
            { name: "states", type: "list<Status>?" },
          ],
        },
      ]),
    );
    await waitFor(() => expect(screen.queryByRole("dialog") === null).toBe(true));

    // A page's parameters and the state offer it without a reload.
    fireEvent.click(screen.getByRole("tab", { name: /^Page/ }));
    await waitFor(() => expect(document.querySelector('#page-types option[value="Offer"]') === null).toBe(false));
    fireEvent.click(screen.getByRole("tab", { name: /^Editors/ }));
    fireEvent.click(await screen.findByRole("button", { name: "State designer" }));
    await pick(await screen.findByRole("combobox", { name: "Type" }), "Offer");
    await waitFor(() => expect((plugin()["state"] as Json[])[0]?.["type"]).toBe("Offer"));
  });

  test("a type is edited and undone in one step, and an enum needs its values", async () => {
    const plugin = await openPlugin([pluginOf({ types: [loan] }), page()]);
    fireEvent.click(types().getByRole("button", { name: "Edit type Loan" }));
    const edit = await screen.findByRole("dialog", { name: "Edit type Loan" });
    expect(disabled(within(edit).getByRole("button", { name: "Save" }))).toBe(true);
    fireEvent.click(within(edit).getByRole("button", { name: "Add field" }));
    const field = within(edit).getByRole("group", { name: "Field 2" });
    fireEvent.change(within(field).getByRole("textbox", { name: "Name" }), { target: { value: "amount" } });
    expect(within(edit).getAllByText("This type already has one of this name.").length).toBe(2);
    fireEvent.click(within(edit).getAllByRole("button", { name: "Remove field amount" })[0] as HTMLElement);
    fireEvent.click(within(edit).getByRole("button", { name: "Save" }));
    await waitFor(() =>
      expect(plugin()["types"]).toEqual([{ name: "Loan", fields: [{ name: "amount", type: "string" }] }]),
    );
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(plugin()["types"]).toEqual([loan]));

    fireEvent.click(types().getByRole("button", { name: "New type" }));
    const made = await screen.findByRole("dialog", { name: "New type" });
    await pick(within(made).getByRole("combobox", { name: "Kind" }), "Enum of values");
    fireEvent.change(within(made).getByRole("textbox", { name: "Name" }), { target: { value: "Status" } });
    expect(within(made).getByText(/An enum needs at least one value/)).toBeTruthy();
    fireEvent.change(within(made).getByRole("textbox", { name: "Value 1" }), { target: { value: "open" } });
    fireEvent.click(within(made).getByRole("button", { name: "Add value" }));
    fireEvent.change(within(made).getByRole("textbox", { name: "Value 2" }), { target: { value: "closed" } });
    fireEvent.click(within(made).getByRole("button", { name: "Create" }));
    await waitFor(() => expect(plugin()["types"]).toEqual([loan, status]));
  });

  test("a type in use is not deleted, and the panel goes to where it is used; an unused one is [STU-072]", async () => {
    const plugin = await openPlugin([
      pluginOf({
        types: [loan, status],
        state: [{ id: "s1", name: "current", type: "Loan?", default: null, persistence: "memory" }],
      }),
      page({ params: [{ name: "loan", type: "Loan" }] }),
    ]);
    fireEvent.click(types().getByRole("button", { name: "Delete type Loan" }));
    const blocked = await screen.findByRole("dialog", { name: "This cannot be deleted yet" });
    expect(within(blocked).getByText("Home › loan")).toBeTruthy();
    fireEvent.click(within(blocked).getByRole("button", { name: /Bank › current/ }));
    expect(await screen.findByRole("dialog", { name: "State designer" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Close the state designer" }));
    await waitFor(() => expect(screen.queryByRole("dialog") === null).toBe(true));
    fireEvent.click(types().getByRole("button", { name: "Delete type Status" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Delete type Status?" });
    fireEvent.click(within(confirm).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(plugin()["types"]).toEqual([loan]));
  });

  test("a rename is one change set with everything that names the type [STU-072]", async () => {
    const changeSets: NonNullable<State["changeSets"]> = [];
    await openPlugin([pluginOf({ types: [loan] }), page({ params: [{ name: "loan", type: "list<Loan>" }] })], {
      changeSets,
    });
    fireEvent.click(types().getByRole("button", { name: "Rename type Loan" }));
    const dialog = await screen.findByRole("dialog", { name: "Rename type Loan" });
    fireEvent.change(within(dialog).getByRole("textbox", { name: "Name" }), { target: { value: "Credit" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Rename" }));
    await waitFor(() => expect(changeSets.length).toBe(1), { timeout: 5000 });
    const edits = changeSets[0]?.drafts.flatMap((d) => d.edits) ?? [];
    expect(
      edits.flatMap((e) =>
        e.patch.filter((o) => o.op === "replace").map((o) => [e.path, o.path, new TextDecoder().decode(o.value)]),
      ),
    ).toEqual([
      ["plugin.json", "/types/0/name", '"Credit"'],
      ["pages/home.page.json", "/params/0/type", '"list<Credit>"'],
    ]);
  });

  test("closing a type with changes asks first, and a reader can change nothing", async () => {
    await openPlugin([pluginOf({ types: [loan] }), page()]);
    fireEvent.click(types().getByRole("button", { name: "Edit type Loan" }));
    const edit = await screen.findByRole("dialog", { name: "Edit type Loan" });
    fireEvent.click(within(edit).getByRole("button", { name: "Add field" }));
    fireEvent.click(within(edit).getByRole("button", { name: "Cancel" }));
    fireEvent.click(await screen.findByRole("button", { name: "Discard changes" }));
    await waitFor(() => expect(screen.queryByRole("dialog") === null).toBe(true));
    cleanup();
    await openPlugin([pluginOf({ types: [loan] }), page()], { permissions: [] });
    expect(disabled(types().getByRole("button", { name: "New type" }))).toBe(true);
    expect(disabled(types().getByRole("button", { name: "Delete type Loan" }))).toBe(true);
  });
});

describe("[SCH-010] the app's types on the app canvas", () => {
  const app = (json: Json) => ({
    kind: "app",
    path: "app.json",
    json: { schemaVersion: "1.0.0", kind: "app", id: "a1", key: "bank", name: "Bank", entryRoute: "home", ...json },
  });
  const user = {
    ...pluginOf({ id: "pl", state: [{ id: "s1", name: "mine", type: "Account?", default: null }] }),
    path: "plugins/bank/plugin.json",
  };

  test("they are declared under the app's lock, and one a plugin uses is kept", async () => {
    const sent: NonNullable<State["sent"]> = [];
    renderApp(`/o/${orgA}/apps/app1`, {
      surface,
      validator,
      summaries: [{ id: "pl", key: "bank", name: "Bank" }],
      permissions: ["app.read", "app.manage", "plugin.read", "plugin.edit"],
      appDocuments: [app({ types: [{ name: "Account", fields: [{ name: "id", type: "string" }] }] })],
      pluginDocuments: { pl: [user, { ...page(), path: "plugins/bank/pages/home.page.json" }] },
      sent,
    });
    fireEvent.click(await screen.findByRole("tab", { name: /Overview/ }, { timeout: 20_000 }));
    fireEvent.click(await screen.findByRole("button", { name: "App types…" }));
    await screen.findByRole("dialog", { name: "App types" });
    // Where a type is used is known once every plugin is loaded.
    const remove = () => types().getByRole("button", { name: "Delete type Account" });
    await waitFor(() => expect(disabled(remove())).toBe(false));
    fireEvent.click(remove());
    const blocked = await screen.findByRole("dialog", { name: "This cannot be deleted yet" });
    expect(within(blocked).getByText("Bank › mine")).toBeTruthy();
    fireEvent.click(within(blocked).getByRole("button", { name: "Close" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "This cannot be deleted yet" }) === null).toBe(true),
    );
    fireEvent.click(types().getByRole("button", { name: "New type" }));
    const dialog = await screen.findByRole("dialog", { name: "New type" });
    const [name] = within(dialog).getAllByRole("textbox", { name: "Name" });
    fireEvent.change(name as HTMLElement, { target: { value: "Branch" } });
    const field = within(dialog).getByRole("group", { name: "Field 1" });
    fireEvent.change(within(field).getByRole("textbox", { name: "Name" }), { target: { value: "city" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Create" }));
    await waitFor(
      () =>
        expect(sent.filter((x) => x.path === "app.json").flatMap((x) => x.ops)).toContainEqual({
          op: "add",
          path: "/types/1",
          value: { name: "Branch", fields: [{ name: "city", type: "string" }] },
        }),
      { timeout: 5000 },
    );
  });
});
