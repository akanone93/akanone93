// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { CanvasSurface, SurfaceFactory } from "./surface.ts";

afterEach(cleanup);

/** What the count reads of React's tree: what each component is, and whether the last commit ran it. */
interface Fiber {
  readonly type: unknown;
  readonly flags: number;
  readonly child: Fiber | null;
  readonly sibling: Fiber | null;
  readonly alternate: Fiber | null;
}

/** React's mark on a component whose function ran in the render (`PerformedWork`), as its developer tools read it. */
const PERFORMED_WORK = 1;

function componentName(type: unknown): string | undefined {
  if (typeof type === "function") {
    return type.name;
  }
  const inner = typeof type === "object" && type !== null ? (type as { type?: unknown; render?: unknown }) : undefined;
  return inner === undefined ? undefined : componentName(inner.type ?? inner.render);
}

/** Counts the components each commit rendered, by name, in the tree React keeps for the container. */
function renderCounter() {
  const counts = new Map<string, number>();
  let last = 0;
  const visit = (fiber: Fiber, before: Fiber | null) => {
    const name = componentName(fiber.type);
    if (name !== undefined && (before === null || (fiber.flags & PERFORMED_WORK) !== 0)) {
      counts.set(name, (counts.get(name) ?? 0) + 1);
    }
    // A subtree the commit did not enter is the one it had.
    if (before === null || fiber.child !== before.child) {
      for (let c = fiber.child; c !== null; c = c.sibling) {
        visit(c, c.alternate);
      }
    }
  };
  return {
    counts,
    onCommit: () => {
      last = performance.now();
      const container = document.body.lastElementChild;
      const key = Object.keys(container ?? {}).find((k) => k.startsWith("__reactContainer$"));
      const root =
        key === undefined
          ? undefined
          : (container as unknown as Record<string, { stateNode: { current: Fiber } }>)[key];
      if (root !== undefined) {
        visit(root.stateNode.current, root.stateNode.current.alternate);
      }
    },
    quietFor: () => performance.now() - last,
    total: () => [...counts.values()].reduce((n, c) => n + c, 0),
  };
}

const buttons = Array.from({ length: 12 }, (_, i) => ({
  id: `w${i}`,
  type: "ElevatedButton",
  slots: { child: { id: `t${i}`, type: "Text", props: { data: `Item ${i}` } } },
}));
const page = (key: string, children: readonly object[]) => ({
  kind: "page",
  path: `pages/${key}.page.json`,
  json: {
    id: key,
    key,
    route: key,
    kind: "page",
    pageKind: "screen",
    title: key,
    root: { id: `r-${key}`, type: "Scaffold", slots: { body: { id: `b-${key}`, type: "Column", children } } },
  },
});
const documents = [
  {
    kind: "plugin",
    path: "plugin.json",
    json: { id: "pl", kind: "plugin", entryPage: "home", pages: ["home", "two"] },
  },
  page("home", buttons),
  page("two", []),
];

/** A canvas whose hit test always finds the first button. */
const surface: SurfaceFactory = () =>
  ({
    layoutScreens: async (docs: readonly { readonly id: string }[]) =>
      docs.map((d) => ({ id: d.id, contentHeight: 300 })),
    setViewport: () => undefined,
    setPaused: () => undefined,
    pan: () => undefined,
    zoomAbout: () => undefined,
    viewport: { x: 0, y: 0, zoom: 1 },
    hitTest: () => ["w0"],
    boundsOf: () => ({ l: 10, t: 10, r: 110, b: 50 }),
    setSelection: () => undefined,
    dispose: () => undefined,
  }) as unknown as CanvasSurface;

test("[STU-121] a property change renders what shows it, not the bars, docks, menus and dialogs around it", async () => {
  const renders = renderCounter();
  renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
    documents,
    surface,
    permissions: ["plugin.edit"],
    onCommit: renders.onCommit,
  });
  const quiet = () => waitFor(() => expect(renders.quietFor()).toBeGreaterThan(700), { timeout: 20_000 });
  const canvas = await screen.findByLabelText("Plugin canvas", undefined, { timeout: 20_000 });
  fireEvent.pointerDown(canvas, { clientX: 1, clientY: 1, ctrlKey: true });
  fireEvent.pointerUp(canvas, { clientX: 1, clientY: 1, ctrlKey: true });
  const filter = await screen.findByRole("textbox", { name: "Filter properties" }, { timeout: 10_000 });
  fireEvent.change(filter, { target: { value: "autofocus" } });
  const toggle = await screen.findByRole("switch", { name: "autofocus" }, { timeout: 10_000 });
  await quiet();
  renders.counts.clear();

  fireEvent.click(toggle);
  await waitFor(() =>
    expect(screen.getByRole("switch", { name: "autofocus" }).getAttribute("aria-checked")).toBe("true"),
  );
  // The edit is saved, read back and checked: each of those commits counts.
  await quiet();

  // The inspector's field and the canvas's marks show the change.
  expect(renders.counts.get("PropertyField") ?? 0).toBeGreaterThan(0);
  expect(renders.counts.get("InteractionOverlay") ?? 0).toBeGreaterThan(0);
  // A closed dialog shows nothing.
  expect(renders.counts.get("BlockedDeletePanel") ?? 0).toBe(0);
  expect(renders.counts.get("TargetPicker") ?? 0).toBe(0);
  // 9,828 when each step of the save rendered the whole page, 913 since: the bound leaves room for new parts of the
  // page, and none for rendering it whole again.
  expect(renders.total()).toBeLessThan(1_800);
}, 60_000);
