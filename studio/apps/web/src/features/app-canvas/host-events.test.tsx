// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, beforeAll, describe, expect, setDefaultTimeout, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import type { ValidatorClient } from "../problems/validator-client.ts";

// Booting the whole app takes seconds under the coverage run.
setDefaultTimeout(60_000);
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

const app = (json: Json = {}) => ({
  kind: "app",
  path: "app.json",
  json: { schemaVersion: "1.0.0", kind: "app", entryRoute: "home", ...json },
});
const pluginDocs = (prefix: string, steps: readonly Json[]) => [
  {
    kind: "plugin",
    path: `${prefix}plugin.json`,
    json: { id: "pl", key: "bank", name: "Bank", kind: "plugin", entryPage: "home", pages: ["home"] },
  },
  {
    kind: "page",
    path: `${prefix}pages/home.page.json`,
    json: {
      id: "home",
      key: "home",
      title: "Home",
      route: "home",
      kind: "page",
      pageKind: "screen",
      root: { id: "btn", type: "ElevatedButton", events: { onPressed: { steps } } },
    },
  },
];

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
}
const disabled = (el: HTMLElement) => el.matches(":disabled, [aria-disabled=true]");

/** Opens the host events of an app whose one plugin runs `steps`, and answers with what is sent to the server. */
async function openHostEvents(json: Json, steps: readonly Json[] = []): Promise<NonNullable<State["sent"]>> {
  const sent: NonNullable<State["sent"]> = [];
  renderApp(`/o/${orgA}/apps/app1`, {
    surface,
    validator,
    summaries: [{ id: "pl", key: "bank", name: "Bank" }],
    permissions: ["app.read", "app.manage", "plugin.read", "plugin.edit"],
    appDocuments: [app(json)],
    pluginDocuments: { pl: pluginDocs("plugins/bank/", steps) },
    sent,
  });
  fireEvent.click(await screen.findByRole("tab", { name: /Overview/ }, { timeout: 20_000 }));
  fireEvent.click(await screen.findByRole("button", { name: "Host events…" }));
  return sent;
}

describe("[HST-013] [ACT-060] the app's host events on the app canvas (E-A-x3-02)", () => {
  test("a host event is declared with its name, direction and fields in app.json", async () => {
    const sent = await openHostEvents({});
    const dialog = await screen.findByRole("dialog", { name: "Host events" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Add host event" }));
    const name = await within(dialog).findByRole("textbox", { name: "Host event name" });
    fireEvent.change(name, { target: { value: "Job Started" } });
    expect(await within(dialog).findByText(/^Start with a small letter/)).toBeTruthy();
    fireEvent.change(name, { target: { value: "jobStarted" } });
    fireEvent.blur(name);
    await within(dialog).findByRole("group", { name: "jobStarted" });
    await pick(within(dialog).getByRole("combobox", { name: "Direction" }), "Both ways");
    fireEvent.click(within(dialog).getByRole("button", { name: "Add a field to jobStarted" }));
    const field = await within(dialog).findByRole("textbox", { name: "Field name" });
    fireEvent.change(field, { target: { value: "jobId" } });
    fireEvent.blur(field);
    await pick(await within(dialog).findByRole("combobox", { name: "Type: type" }), "int");
    await waitFor(
      () => {
        const last = sent.filter((s) => s.path === "app.json").flatMap((s) => s.ops);
        const text = JSON.stringify(last);
        for (const part of ["jobStarted", "both", "jobId", '"int"']) {
          expect(text).toContain(part);
        }
      },
      { timeout: 5000 },
    );
  });

  test("a host event a plugin's step sends keeps its name and is not removed; another one is", async () => {
    await openHostEvents({ hostEvents: [{ name: "jobStarted" }, { name: "spare" }] }, [
      { id: "tell", action: "emitHostEvent", input: { event: "jobStarted" } },
    ]);
    const dialog = await screen.findByRole("dialog", { name: "Host events" });
    const remove = (name: string) => within(dialog).getByRole("button", { name: `Remove host event ${name}` });
    await waitFor(() => expect(disabled(remove("spare"))).toBe(false));
    expect(disabled(remove("jobStarted"))).toBe(true);
    const started = within(dialog).getByRole("group", { name: "jobStarted" });
    expect(within(started).getByText(/^A plugin sends this event/)).toBeTruthy();
    expect(within(started).getByRole("textbox", { name: "Host event name" }).hasAttribute("readonly")).toBe(true);
    fireEvent.click(remove("spare"));
    await waitFor(() => expect(within(dialog).queryByRole("group", { name: "spare" }) === null).toBe(true));
  });

  test("emitHostEvent in a plugin picks one of the host events the app declares", async () => {
    let edit: EditSession | undefined;
    renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
      permissions: ["plugin.edit"],
      documents: pluginDocs("", [{ id: "tell", action: "emitHostEvent" }]),
      appDocuments: [app({ hostEvents: [{ name: "jobStarted" }, { name: "told", direction: "toPlux" }] })],
      surface,
      validator,
      editor: (e) => {
        edit = e;
      },
    });
    fireEvent.click(await screen.findByRole("tab", { name: /^Editors/ }, { timeout: 20_000 }));
    edit?.store.setState({ selection: { ids: ["btn"], anchor: "btn", scope: null } });
    const logic = within(await screen.findByRole("region", { name: "Logic" }));
    fireEvent.click(logic.getByRole("button", { name: "Action graph" }));
    const step = await screen.findByRole("region", { name: "tell", hidden: true }, { timeout: 10_000 });
    await pick(await within(step).findByRole("combobox", { name: /^event/, hidden: true }), "jobStarted");
    await waitFor(() =>
      expect(JSON.stringify(edit?.store.getState().docs["pages/home.page.json"]?.content)).toContain(
        '"action":"emitHostEvent","input":{"event":"jobStarted"}',
      ),
    );
    // What only the host sends is not the plugin's to send.
    fireEvent.click(within(step).getByRole("combobox", { name: /^event/, hidden: true }));
    await screen.findByRole("option", { name: "jobStarted" });
    expect(screen.queryByRole("option", { name: "told" }) === null).toBe(true);
  });
});
