// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, createEvent, fireEvent, screen, waitFor } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { CanvasSurface } from "./surface.ts";

afterEach(cleanup);

const documents = [
  { kind: "plugin", path: "plugin.json", json: { id: "pl", kind: "plugin", entryPage: "home", pages: ["home"] } },
  {
    kind: "page",
    path: "pages/home.page.json",
    json: {
      id: "home",
      key: "home",
      route: "home",
      kind: "page",
      pageKind: "screen",
      title: "Home",
      root: { id: "r", type: "Scaffold", slots: { body: { id: "b", type: "Column", children: [] } } },
    },
  },
];

/** A surface whose hit test answers with the page's scaffold, which fills the frame; its body stands below the top. */
function surface(): CanvasSurface {
  return {
    layoutScreens: (docs) => Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 }))),
    setViewport: () => undefined,
    setPaused: () => undefined,
    pan: () => undefined,
    zoomAbout: () => undefined,
    viewport: { x: 0, y: 0, zoom: 1 },
    hitTest: () => ["r"],
    boundsOf: (id) => ({ l: 0, t: id === "home/b" ? 200 : 0, r: 390, b: 844 }),
    setSelection: () => undefined,
    dispose: () => undefined,
  };
}

/** What a browser hands the events of one drag: the types while it moves, the data on the drop. */
function transfer() {
  const data = new Map<string, string>();
  return {
    get types() {
      return [...data.keys()];
    },
    setData: (type: string, value: string) => void data.set(type, value),
    getData: (type: string) => data.get(type) ?? "",
    setDragImage: () => undefined,
    effectAllowed: "all",
    dropEffect: "none",
  };
}

/** Fires a drag event at a point of the page: happy-dom's drag events carry no position of their own. */
function dragAt(type: "dragOver" | "drop", target: Element, dataTransfer: object, x: number, y: number): boolean {
  const e = createEvent[type](target, { dataTransfer });
  Object.defineProperties(e, { clientX: { value: x }, clientY: { value: y } });
  return fireEvent(target, e);
}

describe("[STU-067] a widget dropped on what the canvas draws over a page", () => {
  test("lands on the page below when it is let go on the page's App bar button", async () => {
    renderApp(`/o/${orgA}/apps/app1/plugins/pl`, { documents, surface, permissions: ["plugin.edit"] });
    const canvas = await screen.findByLabelText("Plugin canvas", undefined, { timeout: 20_000 });
    fireEvent.pointerDown(canvas, { clientX: 1, clientY: 1, ctrlKey: true });
    fireEvent.pointerUp(canvas, { clientX: 1, clientY: 1, ctrlKey: true });
    const chip = await screen.findByRole("button", { name: "App bar" }, { timeout: 10_000 });
    fireEvent.change(screen.getByRole("textbox", { name: "Search widgets" }), { target: { value: "AppBar" } });
    const dataTransfer = transfer();
    fireEvent.dragStart(await screen.findByRole("button", { name: "Insert AppBar" }), { dataTransfer });
    // A browser fires the drop only where a drag-over was answered, which `false` says.
    expect(dragAt("dragOver", chip, dataTransfer, 195, 20)).toBe(false);
    dragAt("drop", chip, dataTransfer, 195, 20);
    // The page has its bar, so the button that would add one is gone.
    await waitFor(() => expect(screen.queryByRole("button", { name: "App bar" }) === null).toBe(true));
  }, 30_000);
});
