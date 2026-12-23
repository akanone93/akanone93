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

const pagePath = "pages/home.page.json";
const cardPath = "components/card.component.json";
const plugin = {
  kind: "plugin",
  path: "plugin.json",
  json: {
    id: "pl",
    key: "shop",
    kind: "plugin",
    entryPage: "home",
    pages: ["home"],
    types: [{ name: "Offer", fields: [{ name: "amount", type: "decimal" }] }],
  },
};
const home = (events: Json = {}) => ({
  kind: "page",
  path: pagePath,
  json: {
    id: "home",
    key: "home",
    title: "Home",
    route: "home",
    kind: "page",
    pageKind: "screen",
    root: { id: "col", type: "Column", children: [{ id: "inst", component: { id: "c1", version: 1 }, events }] },
  },
});
const card = (events: readonly Json[], steps: readonly Json[] = []) => ({
  kind: "component",
  path: cardPath,
  json: {
    schemaVersion: "1.0.0",
    kind: "component",
    id: "c1",
    key: "card",
    name: "Card",
    version: 1,
    props: [],
    slots: [],
    ...(events.length === 0 ? {} : { events }),
    root: {
      id: "box",
      type: "Column",
      children: [
        { id: "lbl", type: "Text", props: { data: "Loan" } },
        { id: "buy", type: "ElevatedButton", ...(steps.length === 0 ? {} : { events: { onPressed: { steps } } }) },
      ],
    },
  },
});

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

async function open(documents: NonNullable<State["documents"]>): Promise<EditSession> {
  let edit: EditSession | undefined;
  renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
    permissions: ["plugin.edit"],
    documents,
    surface,
    validator,
    editor: (e) => {
      edit = e;
    },
  });
  // The first render loads the whole plugin canvas, which takes a while on a cold start.
  fireEvent.click(await screen.findByRole("tab", { name: /^Editors/ }, { timeout: 20_000 }));
  await screen.findByRole("region", { name: "Components" });
  return edit as unknown as EditSession;
}

const contentOf = (s: EditSession, path: string) => s.store.getState().docs[path]?.content as Json;
const components = () => within(screen.getByRole("region", { name: "Components" }));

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

describe("[SCH-030] [STU-065] a component's events in Studio (E-A-x1-02)", () => {
  test("an event is added, named, typed and removed in the component's document, each an undo step", async () => {
    const s = await open([plugin, home(), card([])]);
    fireEvent.click(components().getByRole("button", { name: "Edit the events of Card" }));
    const dialog = await screen.findByRole("dialog", { name: "Events of Card" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Add event" }));
    await waitFor(() => expect(contentOf(s, cardPath)["events"]).toEqual([{ name: "onEvent" }]));
    const name = await within(dialog).findByRole("textbox", { name: "Event name" });
    fireEvent.change(name, { target: { value: "bought" } });
    expect(await within(dialog).findByText(/^Start with on and a capital letter/)).toBeTruthy();
    fireEvent.change(name, { target: { value: "onBought" } });
    fireEvent.blur(name);
    await waitFor(() => expect(contentOf(s, cardPath)["events"]).toEqual([{ name: "onBought" }]));
    await pick(within(dialog).getByRole("combobox", { name: "Payload: type" }), "Offer");
    await waitFor(() => expect(contentOf(s, cardPath)["events"]).toEqual([{ name: "onBought", payload: "Offer" }]));
    fireEvent.click(within(dialog).getByRole("button", { name: "Remove event onBought" }));
    await waitFor(() => expect(contentOf(s, cardPath)["events"]).toBeUndefined());
    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(contentOf(s, cardPath)["events"]).toEqual([{ name: "onBought", payload: "Offer" }]));
  });

  test("a rename takes the steps that emit the event and the handlers of the placed components along", async () => {
    const emit = { id: "emit", action: "emitEvent", input: { event: "onBuy" } };
    const s = await open([
      plugin,
      home({ onBuy: { steps: [{ id: "out", action: "logout" }] } }),
      card([{ name: "onBuy" }, { name: "onSkip" }], [emit]),
    ]);
    fireEvent.click(components().getByRole("button", { name: "Edit the events of Card" }));
    const dialog = await screen.findByRole("dialog", { name: "Events of Card" });
    const name = within(dialog).getAllByRole("textbox", { name: "Event name" })[0] as HTMLElement;
    fireEvent.change(name, { target: { value: "onSkip" } });
    expect(await within(dialog).findByText(/already has an event onSkip/)).toBeTruthy();
    fireEvent.change(name, { target: { value: "onBought" } });
    fireEvent.blur(name);
    await waitFor(() => expect(contentOf(s, cardPath)["events"]).toEqual([{ name: "onBought" }, { name: "onSkip" }]));
    expect(JSON.stringify(contentOf(s, cardPath)["root"])).toContain('"input":{"event":"onBought"}');
    expect(JSON.stringify(contentOf(s, pagePath)["root"])).toContain('"events":{"onBought":{"steps":');
    expect(JSON.stringify(contentOf(s, pagePath))).not.toContain("onBuy");
    fireEvent.click(within(dialog).getByRole("button", { name: "Close" }));
    fireEvent.click(await screen.findByRole("button", { name: "Undo" }));
    await waitFor(() => expect(JSON.stringify(contentOf(s, cardPath))).not.toContain("onBought"));
    await waitFor(() => expect(JSON.stringify(contentOf(s, pagePath))).not.toContain("onBought"));
  });

  test("emitEvent is added to a widget of the component and picks one of its declared events", async () => {
    const s = await open([plugin, home(), card([{ name: "onBuy", payload: "string" }, { name: "onSkip" }])]);
    fireEvent.click(components().getByRole("button", { name: "Edit the actions of Card" }));
    const editor = await screen.findByRole("dialog", { name: "Actions of Card" }, { timeout: 10_000 });
    // Only the widgets with events are offered; the button is the one that has any people fire.
    await pick(within(editor).getByRole("combobox", { name: "Widget" }), "ElevatedButton");
    await waitFor(() =>
      expect(within(editor).getByRole("combobox", { name: "Event" }).textContent).toContain("onPressed"),
    );
    fireEvent.click(await within(editor).findByRole("button", { name: "Add emitEvent to the graph" }));
    const step = await screen.findByRole("region", { name: "emitEvent1", hidden: true }, { timeout: 10_000 });
    await pick(within(step).getByRole("combobox", { name: /^event/, hidden: true }), "onBuy");
    fireEvent.change(await within(step).findByRole("textbox", { name: /payload/, hidden: true }), {
      target: { value: "42" },
    });
    await waitFor(() =>
      expect(JSON.stringify(contentOf(s, cardPath)["root"])).toContain(
        '"events":{"onPressed":{"steps":[{"id":"emitEvent1","action":"emitEvent","input":{"event":"onBuy","payload":"42"}}]}}',
      ),
    );
  });

  test("a placed component offers its declared events, in the action graph and in the Actions tab", async () => {
    const s = await open([plugin, home(), card([{ name: "onBuy" }, { name: "onSkip" }])]);
    s.store.setState({ selection: { ids: ["inst"], anchor: "inst", scope: null } });
    fireEvent.click(
      within(screen.getByRole("region", { name: "Logic" })).getByRole("button", { name: "Action graph" }),
    );
    const editor = await screen.findByRole("dialog", { name: "Action graph editor" }, { timeout: 10_000 });
    await pick(await within(editor).findByRole("combobox", { name: "Event" }), "onSkip");
    fireEvent.click(await within(editor).findByRole("button", { name: "Add logout to the graph" }));
    await waitFor(() =>
      expect(JSON.stringify(contentOf(s, pagePath)["root"])).toContain(
        '"events":{"onSkip":{"steps":[{"id":"logout1","action":"logout"}]}}',
      ),
    );
    fireEvent.click(await within(editor).findByRole("button", { name: "Close the action graph editor" }));
    fireEvent.click(await screen.findByRole("tab", { name: /^Actions/ }));
    expect((await screen.findByRole("combobox", { name: /event/i })).textContent).toContain("onBuy");
  });
});
