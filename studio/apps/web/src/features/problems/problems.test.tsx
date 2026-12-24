// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, beforeAll, describe, expect, test } from "bun:test";
import type { Problem } from "@plux/validator";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import { countProblems, groupByFile, splitNotes } from "./project-files.ts";
import type { ValidatorClient } from "./validator-client.ts";

// The canvas page is a lazy route: whichever test ran first compiled its modules inside its own wait for the console,
// which a busy machine then exceeded. They are loaded before any test waits.
beforeAll(async () => {
  await import("../plugin-canvas/index.ts");
});
afterEach(cleanup);

/** The Problems tab is in the developer console under the canvas: its bar opens it on Problems. */
async function openConsole() {
  fireEvent.click(await screen.findByRole("button", { name: "Problems" }, { timeout: 5000 }));
}

const problems: Problem[] = [
  {
    code: "PLX-0100",
    severity: "error",
    file: "plugins/pl/pages/home.page.json",
    path: "/root",
    message: "Unknown widget",
  },
  {
    code: "PLX-0200",
    severity: "warning",
    file: "plugins/pl/pages/home.page.json",
    path: "/root/1",
    message: "Low contrast",
  },
  { code: "PLX-0300", severity: "info", file: "", path: "", message: "Project note" },
];
/** A note in the page, such as a runtime-feature note (PLX-2013): listed apart from the problems (#226). */
const pageNote: Problem = {
  code: "PLX-2013",
  severity: "info",
  file: "plugins/pl/pages/home.page.json",
  path: "/root/2",
  message: "Runs only on newer runtimes",
};
/**
 * What the page's own check answers: the findings the load has in that page, as the compiler's does for a fault of the
 * page itself. A stub that finds nothing there would say the page is clean, and the load's findings in it leave the
 * list when the check answers (`usePageChecks`).
 */
const pageFindings = (list: readonly Problem[]) => (file: string) =>
  Promise.resolve(list.filter((p) => p.file === file));
const pluginDocument = {
  kind: "plugin",
  path: "plugins/pl/plugin.json",
  json: { id: "pl", kind: "plugin", pages: [] },
};
const documents = [
  pluginDocument,
  { kind: "page", path: "plugins/pl/pages/home.page.json", json: { id: "home", kind: "page" } },
];
const path = `/o/${orgA}/apps/app1/plugins/pl`;

describe("S2.1 validation against the whole project", () => {
  test("loads app.json with the plugin's files and shows no problems for a valid project", async () => {
    const validator = (): ValidatorClient => ({
      // Like the real validator: a plugin without its app.json is a layout problem.
      load: async (files) => {
        const paths = files.map((f) => f.path);
        return paths.includes("app.json")
          ? [{ code: "PLX-0900", severity: "error", file: "plugins/other/plugin.json", path: "", message: "Elsewhere" }]
          : [
              {
                code: "PLX-0001",
                severity: "error",
                file: "plugins/pl/plugin.json",
                path: "",
                message: "Not listed in app.json",
              },
            ];
      },
      validatePage: async () => [],
      dispose: () => undefined,
    });
    const appDocuments = [
      { kind: "app", path: "app.json", json: { id: "app1", kind: "app", plugins: ["pl", "other"] } },
      ...documents,
    ];
    renderApp(path, { documents, appDocuments, validator });
    await openConsole();
    expect(await screen.findByText("No problems found.")).toBeTruthy();
  });

  test("loads every plugin of the app, so a cross-plugin reference is not a problem", async () => {
    const other = [{ kind: "plugin", path: "plugins/other/plugin.json", json: { id: "other", kind: "plugin" } }];
    const validator = (): ValidatorClient => ({
      load: async (files) =>
        files.some((f) => f.path === "plugins/other/plugin.json")
          ? []
          : [
              {
                code: "PLX-0002",
                severity: "error",
                file: "plugins/pl/plugin.json",
                path: "",
                message: "Unknown plugin other",
              },
            ],
      validatePage: async () => [],
      dispose: () => undefined,
    });
    renderApp(path, {
      documents,
      appDocuments: [{ kind: "app", path: "app.json", json: { id: "app1", kind: "app" } }],
      pluginDocuments: { pl: documents, other },
      validator,
    });
    await openConsole();
    expect(await screen.findByText("No problems found.")).toBeTruthy();
    expect(screen.queryByText("Not listed in app.json")).toBeNull();
    expect(screen.queryByText("Elsewhere")).toBeNull();
  });
});

describe("S2.1 the Problems tab and counts (F9)", () => {
  test("lists the validator's findings grouped by file and counts them in the action bar", async () => {
    const loaded: string[] = [];
    const validator = (): ValidatorClient => ({
      load: async (files) => {
        loaded.push(...files.map((f) => f.path));
        return [...problems, pageNote];
      },
      validatePage: pageFindings([...problems, pageNote]),
      dispose: () => undefined,
    });
    renderApp(path, { documents, validator });
    await openConsole();
    expect(await screen.findByText("Unknown widget")).toBeTruthy();
    expect(screen.getByText("Low contrast")).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Problems" })).toBeTruthy();
    expect(screen.getByLabelText("1 error")).toBeTruthy();
    expect(screen.getByLabelText("1 warning")).toBeTruthy();
    // The page's file heads its problems, and again its notes.
    expect(screen.getAllByLabelText("plugins/pl/pages/home.page.json")).toHaveLength(2);
    // The note is listed apart, folded under its own count: the list's problems are what the chip counts (#226).
    const notes = screen.getByText("1 note").closest("details");
    expect(notes?.open).toBe(false);
    expect(notes?.textContent).toContain("Runs only on newer runtimes");
    // The whole project in one listing, in the server's path order (#195).
    expect(loaded).toEqual(["plugins/pl/pages/home.page.json", "plugins/pl/plugin.json"]);
  });

  test("the bar's Problems chip counts errors and warnings, as the action bar does; a note alone does not raise it", async () => {
    const only = (list: Problem[]) => (): ValidatorClient => ({
      load: async () => list,
      validatePage: pageFindings(list),
      dispose: () => undefined,
    });
    const view = renderApp(path, { documents, validator: only(problems) });
    const chip = await screen.findByRole("button", { name: /^Problems/ }, { timeout: 5000 });
    await waitFor(() => expect(chip.textContent).toContain("2"));
    expect(chip.getAttribute("data-alert")).toBe("true");
    view.unmount();
    renderApp(path, { documents, validator: only(problems.filter((p) => p.severity === "info")) });
    const quiet = await screen.findByRole("button", { name: /^Problems/ }, { timeout: 5000 });
    await waitFor(() => expect(quiet.textContent).toContain("0"));
    expect(quiet.getAttribute("data-alert") === null).toBe(true);
  });

  test("says so when nothing is wrong, and when the validator fails", async () => {
    renderApp(path, { documents });
    await openConsole();
    expect(await screen.findByText("No problems found.")).toBeTruthy();
    cleanup();
    renderApp(path, {
      documents,
      validator: () => ({
        load: () => Promise.reject(new Error("x")),
        validatePage: async () => [],
        dispose: () => undefined,
      }),
    });
    await openConsole();
    expect(await screen.findByText("The validator could not run.")).toBeTruthy();
  });

  test("a finding in a page selects its widget on the canvas and brings it into view; others are plain text", async () => {
    const pageWithWidget = {
      kind: "page",
      path: "plugins/pl/pages/home.page.json",
      json: {
        id: "home",
        key: "home",
        route: "home",
        kind: "page",
        pageKind: "screen",
        root: {
          id: "home-root",
          slots: { body: { id: "home-body", children: [{ id: "hello", type: "Text", props: { data: "Hi" } }] } },
        },
      },
    };
    const found: Problem[] = [
      {
        code: "PLX-0100",
        severity: "error",
        file: "plugins/pl/pages/home.page.json",
        path: "/root/slots/body/children/0/props/data",
        message: "Unknown text",
      },
      {
        code: "PLX-0200",
        severity: "warning",
        file: "plugins/pl/pages/home.page.json",
        path: "/state/0",
        message: "Unused",
      },
      { code: "PLX-0300", severity: "error", file: "plugins/pl/plugin.json", path: "/pages", message: "Bad list" },
    ];
    const selected: (readonly string[])[] = [];
    const views: number[][] = [];
    const checked: string[] = [];
    const surface: CanvasSurface = {
      layoutScreens: (docs) => Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 }))),
      setViewport: (x, y, z) => views.push([x, y, z]),
      pan: () => undefined,
      zoomAbout: () => undefined,
      viewport: { x: 0, y: 0, zoom: 1 },
      setSelection: (ids) => selected.push(ids),
      boundsOf: (id) => (id === "home/hello" ? { l: 1000, t: 2000, r: 1100, b: 2040 } : undefined),
      dispose: () => undefined,
    };
    renderApp(path, {
      documents: [pluginDocument, pageWithWidget],
      surface: () => surface,
      validator: () => ({
        load: async () => found,
        validatePage: async (file) => {
          checked.push(file);
          return pageFindings(found)(file);
        },
        dispose: () => undefined,
      }),
    });
    await openConsole();
    await screen.findByRole("button", { name: /Unknown text/ });
    // The page's own check answers shortly after the load and takes its place for the page's file: the link stays.
    await waitFor(() => expect(checked).toEqual(["plugins/pl/pages/home.page.json"]));
    const widget = await screen.findByRole("button", { name: /Unknown text/ });
    fireEvent.click(widget);
    await waitFor(() => expect(selected.at(-1)).toEqual(["home/hello"]));
    // Brought into view as a panel's selection is (`reveal`): centred across and, the canvas being 0 × 0 here, the
    // widget counts as taller than the room, so its top sits 120 px below the view's.
    expect(views.at(-1)).toEqual([1050, 1880, 1]);
    // A finding outside any widget of the page selects the page's screen; the keyboard reaches it as a button.
    const page = screen.getByRole("button", { name: /Unused/ });
    expect(page.tagName).toBe("BUTTON");
    fireEvent.click(page);
    await waitFor(() => expect(selected.at(-1)).toEqual(["home/home-root"]));
    // A finding outside the pages has nothing on the canvas to select.
    expect(screen.getByText("Bad list")).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Bad list/ })).toBeNull();
  });

  test("counts by severity, splits the notes from the problems and groups project-level problems first (#226)", () => {
    expect(countProblems(problems)).toEqual({ error: 1, warning: 1, info: 1 });
    const { issues, notes } = splitNotes(problems);
    expect(issues.map((p) => p.code)).toEqual(["PLX-0100", "PLX-0200"]);
    expect(notes.map((p) => p.code)).toEqual(["PLX-0300"]);
    expect(groupByFile(problems).map(([f]) => f)).toEqual(["", "plugins/pl/pages/home.page.json"]);
  });
});
