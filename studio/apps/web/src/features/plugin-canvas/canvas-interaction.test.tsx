// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { create } from "@bufbuild/protobuf";
import { Code } from "@connectrpc/connect";
import { DevEventSchema } from "@plux/api";
import type { RangeConfig, RangeFinding, ScreenHeight } from "@plux/canvas";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import { menuEntries } from "./canvas-menu.tsx";
import type { Box } from "./select/geometry.ts";
import type { CanvasSurface } from "./surface.ts";

afterEach(cleanup);

const text = (id: string, data: string) => ({ id, type: "Text", props: { data } });
const page = (id: string, body: unknown[]) => ({
  kind: "page",
  path: `pages/${id}.page.json`,
  json: {
    id,
    key: id,
    route: id,
    kind: "page",
    pageKind: "screen",
    root: { id: `${id}-root`, type: "Scaffold", slots: { body: { id: `${id}-body`, type: "Column", children: body } } },
  },
});
const plugin = {
  kind: "plugin",
  path: "plugin.json",
  json: { id: "pl", kind: "plugin", entryPage: "home", pages: ["home", "detail"] },
};
const documents = [plugin, page("home", [text("t1", "Hello")]), page("detail", [text("t2", "Two")])];
const path = `/o/${orgA}/apps/app1/plugins/pl`;

/**
 * A surface whose hit index is the real one's shape: widgets answer as `<screen>/<node>` items and their parts, screens
 * as their frame (their names are the header bars above them, MR-2). Where a screen stands follows the documents the
 * page lays out.
 */
function surface(
  found: Readonly<Record<string, Partial<ScreenHeight>>> = {},
  range?: readonly RangeFinding[],
  bodyTop = 100,
) {
  const at = new Map<string, { x: number; y: number }>();
  const layouts: { id: string; x: number; y: number }[][] = [];
  const checked: (readonly RangeConfig[])[] = [];
  const boxes = (): Record<string, Box> => {
    const out: Record<string, Box> = {};
    for (const [id, p] of at) {
      out[`screen:${id}`] = { l: p.x, t: p.y, r: p.x + 390, b: p.y + 844 };
    }
    const home = at.get("home");
    if (home !== undefined) {
      out["home/home-body"] = { l: home.x, t: home.y + bodyTop, r: home.x + 390, b: home.y + 844 };
      out["home/t1#paint0"] = { l: home.x + 10, t: home.y + 110, r: home.x + 100, b: home.y + 130 };
    }
    return out;
  };
  const inside = (b: Box, x: number, y: number) => x >= b.l && x <= b.r && y >= b.t && y <= b.b;
  const area = (b: Box) => (b.r - b.l) * (b.b - b.t);
  const s: CanvasSurface = {
    layoutScreens: (docs) => {
      layouts.push(docs.map((d) => ({ id: d.id, x: d.x, y: d.y })));
      for (const d of docs) {
        at.set(d.id, { x: d.x, y: d.y });
      }
      return Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300, ...found[d.id] })));
    },
    setViewport: () => undefined,
    pan: () => undefined,
    zoomAbout: () => undefined,
    viewport: { x: 0, y: 0, zoom: 1 },
    hitTest: (x, y) =>
      Object.entries(boxes())
        .filter(([, b]) => inside(b, x, y))
        .sort(([, a], [, b]) => area(a) - area(b))
        .map(([id]) => id),
    boundsOf: (id) => boxes()[id] ?? boxes()[`${id}#paint0`],
    setSelection: () => undefined,
    dispose: () => undefined,
    ...(range === undefined
      ? {}
      : {
          checkRange: (_screens: unknown, _style: unknown, configs: readonly RangeConfig[]) => {
            checked.push(configs);
            return Promise.resolve(range);
          },
        }),
  };
  return { factory: () => s, at, layouts, checked };
}

const press = (canvas: HTMLElement, x: number, y: number, mods: Record<string, boolean> = {}) => {
  fireEvent.pointerDown(canvas, { clientX: x, clientY: y, button: 0, ...mods });
  fireEvent.pointerUp(canvas, { clientX: x, clientY: y, button: 0, ...mods });
};

describe("a Row or Column cut at its box's edge (build log row 423)", () => {
  test("[STU-005] the canvas marks the cut edge with a band at the widget's bottom and lists the overflow in Problems", async () => {
    const s = surface({ home: { flexOverflows: [{ id: "home-body", type: "Column", side: "bottom", pixels: 732 }] } });
    renderApp(path, { documents, surface: s.factory });
    // The first render of the app in a file loads its routes: it takes longer than the default second.
    await screen.findByLabelText("Plugin canvas", {}, { timeout: 10_000 });
    await waitFor(() => expect(document.querySelector('.pc-cut[data-side="bottom"]') === null).toBe(false));
    const home = s.at.get("home") ?? { x: 0, y: 0 };
    const band = document.querySelector<HTMLElement>(".pc-cut");
    const px = (name: string) => Number(band?.style.getPropertyValue(name));
    // A narrow band inside the body's box, along its bottom edge, as wide as the box (the view is at 1:1).
    expect(px("--h")).toBe(6);
    expect(px("--y") + px("--h")).toBe(home.y + 844);
    expect([px("--x"), px("--w")]).toEqual([home.x, 390]);
    // Always shown, without a view switched on: only the one widget is marked.
    expect(document.querySelectorAll(".pc-cut")).toHaveLength(1);
    fireEvent.click(await screen.findByRole("button", { name: "Problems" }, { timeout: 5000 }));
    expect(await screen.findByText(/^Column overflows by 732 px at the bottom in the \d+ × \d+ frame$/)).toBeTruthy();
  }, 30_000);

  test("[STU-005] across the device range, Problems lists one problem per widget and side, naming where it happens (build log row 453)", async () => {
    const s = surface({ home: { flexOverflows: [{ id: "home-body", type: "Column", side: "bottom", pixels: 12 }] } }, [
      {
        screen: "home",
        id: "home-body",
        type: "Column",
        side: "bottom",
        pixels: 28,
        devices: ["android-small", "iphone-se"],
        where: "narrow",
        limit: 380,
      },
      {
        screen: "detail",
        id: "detail-body",
        type: "Column",
        side: "bottom",
        pixels: 6,
        devices: ["iphone-se"],
        where: "short",
        limit: 700,
        scaleFrom: 1.3,
      },
    ]);
    renderApp(path, { documents, surface: s.factory });
    await screen.findByLabelText("Plugin canvas", {}, { timeout: 10_000 });
    // The frame shown keeps its band.
    await waitFor(() => expect(document.querySelector('.pc-cut[data-side="bottom"]') === null).toBe(false));
    fireEvent.click(await screen.findByRole("button", { name: "Problems" }, { timeout: 5000 }));
    expect(
      await screen.findByText(
        "Column overflows by up to 28 px at the bottom on screens narrower than 380 dp (Small Android phone and iPhone SE)",
        {},
        { timeout: 5000 },
      ),
    ).toBeTruthy();
    expect(
      screen.getByText(
        "Column overflows by up to 6 px at the bottom on screens shorter than 700 dp (iPhone SE) at text 1.3× and above",
      ),
    ).toBeTruthy();
    // One problem for the widget: the frame's own cut is not listed beside it.
    expect(screen.queryByText(/in the \d+ × \d+ frame/)).toBeNull();
    // Checked on every phone STU-057 names, at the default and the largest text scale.
    const configs = s.checked.at(-1) ?? [];
    expect(new Set(configs.filter((c) => c.adaptiveOnly !== true).map((c) => c.device))).toEqual(
      new Set(["android-small", "iphone-se", "galaxy-a", "iphone", "pixel", "iphone-pro-max"]),
    );
    expect(new Set(configs.map((c) => c.textScale))).toEqual(new Set([1, 2]));
  }, 30_000);

  /** A paired device's report of a RenderFlex overflow at a node, as the runtime sends it (build log row 390). */
  const reported = (sequence: bigint, nodePath: string, pixels: number) =>
    create(DevEventSchema, {
      sequence,
      deviceId: "d1",
      payload: {
        case: "error",
        value: {
          error: {
            code: "PLX-4001",
            reason: "nodeBuildFailed",
            message: `node ${nodePath}: A RenderFlex overflowed by ${pixels} pixels on the bottom.`,
          },
          nodePath,
        },
      },
    });

  test("[DEV-020] a device's overflow at a node is listed once in Problems, the latest report first, and shows on the widget selected on the canvas", async () => {
    const s = surface();
    renderApp(path, {
      documents,
      surface: s.factory,
      permissions: ["plugin.edit", "devsession.create"],
      devSession: {
        devices: [{ id: "d1", name: "Pixel 9", connected: true }],
        // The body twice (its page and JSON Pointer, as the device names it, build log row 499), then a node only the runtime's path names.
        events: [
          reported(1n, "/pages/home/root/slots/body", 732),
          reported(2n, "/pages/home/root/slots/body", 40),
          reported(3n, "pl/home/8", 12),
        ],
      },
    });
    const canvas = await screen.findByLabelText("Plugin canvas", {}, { timeout: 10_000 });
    fireEvent.click(await screen.findByRole("button", { name: "Problems" }, { timeout: 5000 }));
    expect(await screen.findByText("Reported by Pixel 9: Column overflows by 40 px at the bottom")).toBeTruthy();
    expect(screen.queryByText(/overflows by 732 px/)).toBeNull();
    expect(
      screen.getByText(/^Reported by Pixel 9: a Row, Column or Flex overflows by 12 px at the bottom/),
    ).toBeTruthy();
    expect(screen.getByText(/pl\/home\/8/)).toBeTruthy();
    // The device's log lines stay as they were.
    fireEvent.click(screen.getByRole("tab", { name: "Logs" }));
    expect(
      await screen.findByText(/^PLX-4001 node \/pages\/home\/root\/slots\/body: A RenderFlex overflowed by 732 pixels/),
    ).toBeTruthy();
    // Selected on the canvas, the body shows the device's report under it, as any problem pinned to a widget.
    const home = s.at.get("home") ?? { x: 0, y: 0 };
    press(canvas, home.x + 200, home.y + 500, { ctrlKey: true });
    await waitFor(() =>
      expect(document.querySelector(".pc-problem-tag")?.textContent).toContain(
        "Reported by Pixel 9: Column overflows by 40 px at the bottom",
      ),
    );
  }, 30_000);
});

describe("a device's report names its screen (build log row 453)", () => {
  test("[DEV-020] after the device's screenshot, its overflow report names its size and text scale", async () => {
    const s = surface();
    const shot = create(DevEventSchema, {
      sequence: 1n,
      deviceId: "d1",
      payload: {
        case: "screenshot",
        value: { commandId: "c1", width: 1233, height: 2673, pixelRatio: 3, textScale: 1.3, png: new Uint8Array([1]) },
      },
    });
    const overflow = create(DevEventSchema, {
      sequence: 2n,
      deviceId: "d1",
      payload: {
        case: "error",
        value: {
          error: {
            code: "PLX-4001",
            reason: "nodeBuildFailed",
            message: "node /pages/home/root/slots/body: A RenderFlex overflowed by 40 pixels on the bottom.",
          },
          nodePath: "/pages/home/root/slots/body",
        },
      },
    });
    renderApp(path, {
      documents,
      surface: s.factory,
      permissions: ["plugin.edit", "devsession.create"],
      devSession: { devices: [{ id: "d1", name: "Pixel 9", connected: true }], events: [shot, overflow] },
    });
    await screen.findByLabelText("Plugin canvas", {}, { timeout: 10_000 });
    fireEvent.click(await screen.findByRole("button", { name: "Problems" }, { timeout: 5000 }));
    expect(
      await screen.findByText("Reported by Pixel 9 (411 × 891 dp, text 1.3×): Column overflows by 40 px at the bottom"),
    ).toBeTruthy();
  }, 30_000);
});

describe("[STU-067] the plugin canvas's pointer on real canvas items", () => {
  test("[STU-067] a click on a widget's item selects it: the bar, the inspector and the overlay show it", async () => {
    const s = surface();
    renderApp(path, { documents, surface: s.factory });
    const canvas = await screen.findByLabelText("Plugin canvas");
    await waitFor(() => expect(s.at.get("home")).toBeDefined());
    const home = s.at.get("home") ?? { x: 0, y: 0 };
    press(canvas, home.x + 20, home.y + 120, { ctrlKey: true });
    // The bar and the live region both say it, by what it is (not its id).
    expect((await screen.findAllByText("Text selected")).length).toBe(2);
    expect(((await screen.findByRole("textbox", { name: "data" })) as HTMLInputElement).value).toBe("Hello");
    await waitFor(() => expect(document.querySelector('.pc-outline[data-kind="selected"]') === null).toBe(false));
    expect(document.querySelector(".pc-tag")?.textContent).toBe("Text");
    // A click on the screen's header bar selects the screen, marked as its device frame; a page without a title is
    // named after its first text, on its header as in the bar.
    const header = await screen.findByRole("toolbar", { name: "Screen Hello" });
    press(header, home.x + 100, home.y - 20);
    await waitFor(() => expect(document.querySelector('.pc-outline[data-kind="screen"]') === null).toBe(false));
    expect(header.getAttribute("data-selected")).toBe("true");
    expect(header.querySelector(".pc-header-name")?.textContent).toBe("Hello");
    // A click on the empty canvas clears.
    press(canvas, home.x - 300, home.y - 300);
    await waitFor(() => expect(document.querySelector(".pc-outline") === null).toBe(true));
  });

  test("[STU-067] a widget at the top of its screen has its name tag inside its box, clear of the screen's header bar (build log row 507)", async () => {
    // The body starts 4 px under the frame's top: its tag above it would cover the header bar.
    const s = surface({}, undefined, 4);
    renderApp(path, { documents, surface: s.factory });
    const canvas = await screen.findByLabelText("Plugin canvas");
    await waitFor(() => expect(s.at.get("home")).toBeDefined());
    const home = s.at.get("home") ?? { x: 0, y: 0 };
    press(canvas, home.x + 200, home.y + 500, { ctrlKey: true });
    await waitFor(() => expect(document.querySelector('.pc-outline[data-kind="selected"]') === null).toBe(false));
    const tag = document.querySelector(".pc-tag");
    expect(tag?.textContent).toBe("Column");
    expect(tag?.hasAttribute("data-inside")).toBe(true);
    // A widget further down keeps its tag above its box.
    press(canvas, home.x + 20, home.y + 120, { ctrlKey: true });
    await waitFor(() => expect(document.querySelector(".pc-tag")?.textContent).toBe("Text"));
    expect(document.querySelector(".pc-tag")?.hasAttribute("data-inside")).toBe(false);
  });

  test("[STU-050] dragging a screen by its header bar saves every screen's place in the plugin's canvas document", async () => {
    const s = surface();
    let edit: EditSession | undefined;
    const canvasDoc = {
      kind: "canvas",
      path: "canvas.json",
      json: { schemaVersion: "1.0.0", kind: "canvas", id: "01c0c450-6c00-7000-8000-0000000000c1", positions: [] },
    };
    renderApp(path, {
      documents: [...documents, canvasDoc],
      surface: s.factory,
      editor: (e) => (edit = e),
      permissions: ["plugin.edit"],
    });
    const canvas = await screen.findByLabelText("Plugin canvas");
    await waitFor(() => expect(edit?.store.getState().docs["canvas.json"]).toBeDefined());
    await waitFor(() => expect(s.at.get("detail")).toBeDefined());
    const detail = s.at.get("detail") ?? { x: 0, y: 0 };
    const from = { x: detail.x + 100, y: detail.y - 20 };
    expect(canvas).toBeTruthy();
    const header = await screen.findByRole("toolbar", { name: "Screen Two" });
    fireEvent.pointerDown(header, { clientX: from.x, clientY: from.y, button: 0 });
    fireEvent.pointerMove(header, { clientX: from.x + 120, clientY: from.y + 200, button: 0 });
    // The drag shows the screen at its new place before anything is saved.
    await waitFor(() => expect(s.layouts.at(-1)?.find((d) => d.id === "detail")?.y).toBe(detail.y + 200));
    fireEvent.pointerUp(header, { clientX: from.x + 120, clientY: from.y + 200, button: 0 });
    await waitFor(() => {
      const content = edit?.store.getState().docs["canvas.json"]?.content as { positions?: unknown[] } | undefined;
      const positions = content?.positions;
      expect(positions).toContainEqual({ id: "detail", x: detail.x + 120, y: detail.y + 200 });
      expect(positions?.length).toBe(2);
    });
    expect((await screen.findAllByText("Scaffold selected")).length).toBe(2);
  });

  test("[STU-050] a move whose creation of the canvas document hits the rate limit stays and is saved by a retry (build log row 454)", async () => {
    const s = surface();
    let edit: EditSession | undefined;
    const created: string[] = [];
    // No canvas document yet: the first move creates it, and the first try is refused as busy (PLX-8040).
    renderApp(path, {
      documents,
      surface: s.factory,
      editor: (e) => (edit = e),
      permissions: ["plugin.edit"],
      putFailures: [Code.ResourceExhausted],
      createdDocuments: created,
    });
    await screen.findByLabelText("Plugin canvas", {}, { timeout: 10_000 });
    await waitFor(() => expect(s.at.get("detail")).toBeDefined());
    const detail = s.at.get("detail") ?? { x: 0, y: 0 };
    const from = { x: detail.x + 100, y: detail.y - 20 };
    const header = await screen.findByRole("toolbar", { name: "Screen Two" });
    fireEvent.pointerDown(header, { clientX: from.x, clientY: from.y, button: 0 });
    fireEvent.pointerMove(header, { clientX: from.x + 120, clientY: from.y + 200, button: 0 });
    await waitFor(() => expect(s.layouts.at(-1)?.find((d) => d.id === "detail")?.y).toBe(detail.y + 200));
    const moved = s.layouts.length - 1;
    fireEvent.pointerUp(header, { clientX: from.x + 120, clientY: from.y + 200, button: 0 });
    await waitFor(
      () => {
        const content = edit?.store.getState().docs["canvas.json"]?.content as { positions?: unknown[] } | undefined;
        expect(content?.positions).toContainEqual({ id: "detail", x: detail.x + 120, y: detail.y + 200 });
      },
      { timeout: 5000 },
    );
    expect(created).toEqual(["canvas.json"]);
    // The screen never went back, and nothing says it did.
    expect(s.layouts.slice(moved).some((l) => l.find((d) => d.id === "detail")?.y === detail.y)).toBe(false);
    expect(screen.queryByText(/could not be saved/)).toBeNull();
  }, 20_000);
});

describe("[STU-067] the canvas's context menu", () => {
  const states = ["edit.copy", "edit.paste", "edit.delete", "screen.rename", "screen.delete", "screen.new"].map(
    (id) => ({
      command: { id, title: id, group: "edit" as const, permission: null, run: () => undefined },
      enabled: id !== "edit.paste",
    }),
  );
  const actions = {
    selectParent: () => undefined,
    selectChildren: () => undefined,
    zoomToSelection: () => undefined,
    fitAll: () => undefined,
  };
  const text = {
    selectParent: "parent",
    selectChildren: "children",
    zoomToSelection: "zoom",
    zoomToScreen: "zoom screen",
    fitAll: "fit",
  };
  const ids = (target: "node" | "screen" | "canvas") =>
    menuEntries(target, states, actions, text).flatMap((e) =>
      e.kind === "item" ? [`${e.id}${e.disabled === true ? "!" : ""}${e.danger === true ? "*" : ""}`] : [],
    );

  test("[STU-067] a widget, a screen and the empty canvas each offer their own registered actions", () => {
    expect(ids("node")).toEqual(["edit.copy", "edit.paste!", "parent", "children", "zoom", "edit.delete*"]);
    expect(ids("screen")).toEqual(["screen.rename", "edit.paste!", "children", "zoom", "screen.delete*"]);
    expect(ids("canvas")).toEqual(["screen.new", "edit.paste!", "fit"]);
  });
});
