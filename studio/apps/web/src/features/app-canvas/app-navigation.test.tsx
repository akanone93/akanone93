// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { JsonPatchOp, JsonValue } from "../editor/json-patch.ts";
import { applyPatch } from "../editor/json-patch.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import type { ValidatorClient } from "../problems/validator-client.ts";

afterEach(cleanup);

type State = NonNullable<Parameters<typeof renderApp>[1]>;
type Sent = NonNullable<State["sent"]>;

const surface = (): CanvasSurface => ({
  layoutScreens: async () => [],
  setViewport: () => undefined,
  pan: () => undefined,
  zoomAbout: () => undefined,
  viewport: { x: 0, y: 0, zoom: 1 },
  dispose: () => undefined,
});

/** The compiler's findings for a path that names a parameter its page has not, and for a label that is no text. */
const validator = (): ValidatorClient => ({
  load: async () => [],
  validatePage: async (file, data) => {
    const at = "/navigation/deepLinks/routes/0/path";
    return data.includes("{city}")
      ? [{ code: "PLX-1205", severity: "error", file, path: at, message: 'route "place" has no parameter "city"' }]
      : [];
  },
  dispose: () => undefined,
});

const appOf = (navigation?: object) => ({
  kind: "app",
  path: "app.json",
  json: {
    schemaVersion: "1.0.0",
    kind: "app",
    id: "a1",
    key: "travel",
    name: "Travel",
    entryRoute: "home",
    ...(navigation === undefined ? {} : { navigation }),
  },
});
const page = (key: string, title: string, params: readonly string[] = []) => ({
  kind: "page",
  path: `plugins/travel/pages/${key}.page.json`,
  json: {
    kind: "page",
    id: `p-${key}`,
    key,
    route: key,
    title,
    pageKind: "screen",
    params: params.map((name) => ({ name, type: "string", required: true })),
    root: { id: `r-${key}`, type: "Text" },
  },
});
const plugin = {
  kind: "plugin",
  path: "plugins/travel/plugin.json",
  json: { kind: "plugin", id: "travel", key: "travel", name: "Travel", entryPage: "p-home", pages: ["p-home"] },
};
const pages = [page("home", "Home"), page("place", "Place", ["name"]), page("lost", "Lost")];

/** `app.json` › `navigation` as the server has it after every patch sent. */
function savedNavigation(app: ReturnType<typeof appOf>, sent: Sent): unknown {
  let json = app.json as unknown as JsonValue;
  for (const s of sent.filter((x) => x.path === "app.json")) {
    json = applyPatch(json, s.ops as readonly JsonPatchOp[]);
  }
  return (json as Record<string, unknown>)["navigation"];
}

async function openForm(app: ReturnType<typeof appOf>, sent: Sent, permissions: string[] = editor) {
  renderApp(`/o/${orgA}/apps/app1`, {
    surface: () => surface(),
    summaries: [{ id: "travel", key: "travel", name: "Travel" }],
    permissions,
    appDocuments: [app],
    pluginDocuments: { travel: [plugin, ...pages] },
    sent,
    validator,
  });
  // The first render loads the whole app, which takes a while on a cold start.
  fireEvent.click(await screen.findByRole("tab", { name: /Overview/ }, { timeout: 15_000 }));
  fireEvent.click(await screen.findByRole("button", { name: "App navigation…" }));
  return screen.findByRole("dialog", { name: "App navigation" });
}

const editor = ["app.read", "app.manage", "plugin.read", "plugin.edit"];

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

/** Types in a field and leaves it, which is when the form writes it. */
function type(field: HTMLElement, value: string): void {
  fireEvent.change(field, { target: { value } });
  fireEvent.blur(field);
}

const isOff = (e: HTMLElement) => e.matches(":disabled, [aria-disabled=true]");

describe("[NAV-005] [NAV-006] [NAV-008] [NAV-011] the app's navigation in a form on the app canvas", () => {
  test("picks the not-found page and takes it away again, leaving no empty navigation", async () => {
    const app = appOf();
    const sent: Sent = [];
    const dialog = await openForm(app, sent);
    const notFound = within(dialog).getByRole("combobox", { name: "Not-found page" });
    expect(notFound.textContent).toContain("Plux's own");
    await pick(notFound, /Lost/);
    await waitFor(() => expect(savedNavigation(app, sent)).toEqual({ notFound: "lost" }), { timeout: 5000 });
    await pick(within(dialog).getByRole("combobox", { name: "Not-found page" }), /Plux's own/);
    await waitFor(() => expect(savedNavigation(app, sent)).toBeUndefined(), { timeout: 5000 });

    // Each choice is one step of the app canvas's undo.
    fireEvent.click(within(dialog).getByRole("button", { name: "Close app navigation" }));
    await waitFor(() => expect(screen.queryByRole("dialog") === null).toBe(true));
    fireEvent.keyDown(document.body, { key: "z", code: "KeyZ", ctrlKey: true });
    await waitFor(() => expect(savedNavigation(app, sent)).toEqual({ notFound: "lost" }), { timeout: 5000 });
  }, 60_000);

  test("adds a checked path for a page, shows the compiler's finding next to it, and lists hosts and schemes", async () => {
    const app = appOf();
    const sent: Sent = [];
    const dialog = await openForm(app, sent);
    const links = within(dialog).getByRole("region", { name: "Deep links" });
    const add = within(links).getByRole("button", { name: "Add path" });
    const path = within(links).getByRole("textbox", { name: "New path" });
    fireEvent.change(path, { target: { value: "places" } });
    expect(await within(links).findByText(/starts with a slash/)).toBeTruthy();
    expect(isOff(add)).toBe(true);
    fireEvent.change(path, { target: { value: "/p/places" } });
    expect(await within(links).findByText(/reserved/)).toBeTruthy();
    fireEvent.change(path, { target: { value: "/places/{city}" } });
    await pick(within(links).getByRole("combobox", { name: "Page of the new path" }), /Place/);
    fireEvent.click(add);
    await waitFor(
      () =>
        expect(savedNavigation(app, sent)).toEqual({
          deepLinks: { routes: [{ path: "/places/{city}", route: "place" }] },
        }),
      { timeout: 5000 },
    );
    const row = within(links).getByRole("listitem", { name: "Path /places/{city}" });
    const saved = within(row).getByRole("textbox", { name: "Path" });
    await waitFor(() => expect(saved.getAttribute("aria-invalid")).toBe("true"), { timeout: 5000 });
    expect(within(row).getByText('route "place" has no parameter "city"')).toBeTruthy();
    expect(within(row).getByText("Parameters: name")).toBeTruthy();
    type(saved, "/places/{name}");
    await waitFor(
      () =>
        expect(savedNavigation(app, sent)).toEqual({
          deepLinks: { routes: [{ path: "/places/{name}", route: "place" }] },
        }),
      { timeout: 5000 },
    );

    fireEvent.change(within(links).getByRole("textbox", { name: "New host" }), { target: { value: "Bad host" } });
    expect(isOff(within(links).getByRole("button", { name: "Add host" }))).toBe(true);
    fireEvent.change(within(links).getByRole("textbox", { name: "New host" }), { target: { value: "travel.example" } });
    fireEvent.click(within(links).getByRole("button", { name: "Add host" }));
    fireEvent.change(within(links).getByRole("textbox", { name: "New scheme" }), { target: { value: "https" } });
    expect(isOff(within(links).getByRole("button", { name: "Add scheme" }))).toBe(true);
    fireEvent.change(within(links).getByRole("textbox", { name: "New scheme" }), { target: { value: "travel" } });
    fireEvent.click(within(links).getByRole("button", { name: "Add scheme" }));
    fireEvent.click(await within(links).findByRole("button", { name: "Remove path /places/{name}" }));
    await waitFor(
      () =>
        expect(savedNavigation(app, sent)).toEqual({ deepLinks: { hosts: ["travel.example"], schemes: ["travel"] } }),
      { timeout: 5000 },
    );
    fireEvent.click(await within(links).findByRole("button", { name: "Remove host travel.example" }));
    fireEvent.click(await within(links).findByRole("button", { name: "Remove scheme travel" }));
    await waitFor(() => expect(savedNavigation(app, sent)).toBeUndefined(), { timeout: 5000 });
  }, 90_000);

  test("adds a shell of two tabs, and edits, orders, adds and removes its tabs", async () => {
    const app = appOf();
    const sent: Sent = [];
    const dialog = await openForm(app, sent);
    const shells = within(dialog).getByRole("region", { name: "Tabbed shells" });
    fireEvent.click(within(shells).getByRole("button", { name: "Add shell" }));
    const tab = (key: string, label: unknown, icon: string) => ({
      key,
      label,
      icon: { name: icon, set: "material" },
      initialRoute: key,
    });
    const first = { shells: [{ key: "main", tabs: [tab("home", "Home", "circle"), tab("lost", "Lost", "circle")] }] };
    await waitFor(() => expect(savedNavigation(app, sent)).toEqual(first), { timeout: 5000 });
    const home = await within(shells).findByRole("listitem", { name: "Tab home" });
    // A shell has at least two tabs (NAV-006), so neither of two goes.
    expect(isOff(within(home).getByRole("button", { name: "Remove tab home" }))).toBe(true);
    expect(isOff(within(home).getByRole("button", { name: "Move tab home up" }))).toBe(true);

    type(within(home).getByRole("textbox", { name: "Label" }), "Start");
    fireEvent.click(within(home).getByRole("button", { name: /icon.*: circle/i }));
    fireEvent.change(await screen.findByRole("textbox", { name: "Search icons" }, { timeout: 10_000 }), {
      target: { value: "rocket launch" },
    });
    fireEvent.click(await screen.findByRole("button", { name: "rocket_launch" }, { timeout: 10_000 }));
    fireEvent.click(within(shells).getByRole("button", { name: "Add tab to main" }));
    const place = await within(shells).findByRole("listitem", { name: "Tab place" });
    fireEvent.click(within(place).getByRole("button", { name: "Move tab place up" }));
    await waitFor(
      () =>
        expect(savedNavigation(app, sent)).toEqual({
          shells: [
            {
              key: "main",
              tabs: [
                tab("home", "Start", "rocket_launch"),
                tab("place", "Place", "circle"),
                tab("lost", "Lost", "circle"),
              ],
            },
          ],
        }),
      { timeout: 5000 },
    );

    const lost = within(shells).getByRole("listitem", { name: "Tab lost" });
    const key = within(lost).getByRole("textbox", { name: "Key" });
    type(key, "home");
    expect(await within(lost).findByText(/Another tab of this shell/)).toBeTruthy();
    type(key, "help");
    const help = await within(shells).findByRole("listitem", { name: "Tab help" });
    await pick(within(help).getByRole("combobox", { name: "Page" }), /Home/);
    fireEvent.click(within(shells).getByRole("button", { name: "Remove tab place" }));
    await waitFor(
      () =>
        expect(savedNavigation(app, sent)).toEqual({
          shells: [
            {
              key: "main",
              tabs: [tab("home", "Start", "rocket_launch"), { ...tab("help", "Lost", "circle"), initialRoute: "home" }],
            },
          ],
        }),
      { timeout: 5000 },
    );
    fireEvent.click(within(shells).getByRole("button", { name: "Remove shell main" }));
    await waitFor(() => expect(savedNavigation(app, sent)).toBeUndefined(), { timeout: 5000 });
  }, 90_000);

  test("a translated label and one bound to an expression keep their kind; without the right to edit all is read-only", async () => {
    const tabs = [
      { key: "a", label: { $t: "k1" }, icon: { name: "home" }, initialRoute: "home" },
      { key: "b", label: { $expr: "flags.name" }, icon: { name: "star" }, initialRoute: "gone" },
    ];
    const app = appOf({ shells: [{ key: "main", tabs }] });
    const dialog = await openForm(app, [], ["app.read", "plugin.read"]);
    const [a, b] = await Promise.all(["Tab a", "Tab b"].map((name) => within(dialog).findByRole("listitem", { name })));
    expect(within(a as HTMLElement).getByRole("combobox", { name: "Label is" }).textContent).toContain("Translated");
    expect(within(b as HTMLElement).getByRole("combobox", { name: "Label is" }).textContent).toContain("expression");
    expect((within(b as HTMLElement).getByRole("textbox", { name: "Label" }) as HTMLInputElement).value).toBe(
      "flags.name",
    );
    // A page that is gone stays shown by its route name.
    expect(within(b as HTMLElement).getByRole("combobox", { name: "Page" }).textContent).toContain("gone");
    expect(isOff(within(dialog).getByRole("button", { name: "Add shell" }))).toBe(true);
    expect(isOff(within(b as HTMLElement).getByRole("combobox", { name: "Page" }))).toBe(true);
  }, 60_000);
});
