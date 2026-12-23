// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { createStudioI18n } from "@plux/i18n";
import { createMemoryHistory, createRootRoute, createRouter, RouterProvider } from "@tanstack/react-router";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { type ReactNode, useState } from "react";
import { ShortcutsPage } from "../../features/profile/shortcuts-page.tsx";
import { CommandPalette } from "../../features/shell/command-palette.tsx";
import { I18nProvider } from "../../i18n-provider.tsx";
import { loadSourceCatalogue } from "../../test-harness.tsx";
import {
  type Command,
  CommandsProvider,
  createRegistry,
  mergeScoped,
  useCommands,
  useScopedCommands,
} from "./index.ts";

afterEach(cleanup);

const noop = () => undefined;
const cmd = (id: string, title: string, extra: Partial<Command> = {}): Command => ({
  id,
  title,
  group: "navigate",
  permission: null,
  run: noop,
  ...extra,
});

describe("[STU-013] registry", () => {
  test("rejects duplicate ids and shortcut collisions", () => {
    expect(() => createRegistry([cmd("a", "A"), cmd("a", "B")])).toThrow("duplicate command id");
    expect(() => createRegistry([cmd("a", "A", { shortcut: "mod+k" }), cmd("b", "B", { shortcut: "Mod+K" })])).toThrow(
      "shortcut",
    );
  });

  test("[STU-013] the collision check spans global and scoped commands", () => {
    const global = createRegistry([cmd("a", "A", { shortcut: "mod+k" })]);
    expect(mergeScoped(global, [cmd("canvas.wrap", "Wrap", { shortcut: "mod+alt+g" })]).commands).toHaveLength(2);
    expect(() => mergeScoped(global, [cmd("a", "Again")])).toThrow("duplicate command id");
    expect(() => mergeScoped(global, [cmd("b", "B", { shortcut: "Mod+K" })])).toThrow("shortcut");
    expect(() =>
      mergeScoped(global, [cmd("c", "C", { shortcut: "mod+j" }), cmd("d", "D", { shortcut: "mod+j" })]),
    ).toThrow("shortcut");
  });

  test("a command without the permission is disabled and names it, not hidden", () => {
    const registry = createRegistry([cmd("a", "A", { permission: "app.manage" })]);
    expect(registry.stateFor([])[0]).toMatchObject({ enabled: false, missing: "app.manage" });
    expect(registry.stateFor(["app.manage"])[0]?.enabled).toBe(true);
  });
});

function wrap(commands: Command[], permissions: string[], children: ReactNode) {
  const registry = createRegistry(commands);
  const studio = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
  return (
    <I18nProvider studio={studio}>
      <CommandsProvider value={{ registry, states: registry.stateFor(permissions), permissions }}>
        {children}
      </CommandsProvider>
    </I18nProvider>
  );
}

describe("[STU-013] palette", () => {
  const ran: string[] = [];
  const commands = [
    cmd("home", "Go to home", { run: () => void ran.push("home") }),
    cmd("profile", "Go to profile"),
    cmd("publish", "Publish release", { permission: "release.publish" }),
  ];

  test("filters by fuzzy match and runs the active command on Enter", async () => {
    render(wrap(commands, [], <CommandPalette open onOpenChange={noop} />));
    const box = await screen.findByRole("combobox");
    fireEvent.change(box, { target: { value: "prof" } });
    expect(screen.getAllByRole("option")).toHaveLength(1);
    fireEvent.change(box, { target: { value: "home" } });
    fireEvent.keyDown(box, { key: "Enter" });
    expect(ran).toEqual(["home"]);
  });

  test("a disabled command shows the reason and does not run", async () => {
    render(wrap(commands, [], <CommandPalette open onOpenChange={noop} />));
    const option = (await screen.findByText("Publish release")).closest("[role=option]");
    expect(option?.getAttribute("aria-disabled")).toBe("true");
    expect(screen.getByText("Needs the permission release.publish")).toBeTruthy();
  });
});

describe("[STU-013] shortcut sheet", () => {
  test("lists exactly the commands that have a shortcut", async () => {
    // The sheet is a tab of the profile page, whose tabs are links.
    const root = createRootRoute({ component: ShortcutsPage });
    const router = createRouter({
      routeTree: root,
      history: createMemoryHistory({ initialEntries: ["/me/shortcuts"] }),
    });
    render(wrap([cmd("a", "Alpha", { shortcut: "alt+a" }), cmd("b", "Beta")], [], <RouterProvider router={router} />));
    await screen.findByRole("heading", { name: "Keyboard shortcuts" });
    expect(screen.getByText("Alpha")).toBeTruthy();
    expect(screen.queryByText("Beta")).toBeNull();
  });
});

describe("[STU-013] global shortcuts", () => {
  test("fire outside inputs and are ignored inside them", async () => {
    const hits: string[] = [];
    render(wrap([cmd("t", "T", { shortcut: "alt+t", run: () => void hits.push("t") })], [], <input aria-label="x" />));
    const input = await screen.findByLabelText("x");
    // The shortcut listener is installed by an effect: wait until a press outside an input reaches it.
    await waitFor(() => {
      fireEvent.keyDown(document.body, { key: "t", code: "KeyT", altKey: true });
      expect(hits.length > 0).toBe(true);
    });
    hits.length = 0;
    fireEvent.keyDown(document.body, { key: "t", code: "KeyT", altKey: true });
    fireEvent.keyDown(input, { key: "t", code: "KeyT", altKey: true });
    expect(hits).toEqual(["t"]);
  });
});

describe("[STU-013] page-scoped commands", () => {
  /** Builds a new list and new closures on every render, and re-renders whenever the commands change. */
  function Fresh(props: { readonly hits: string[]; readonly renders: { n: number } }): ReactNode {
    const { states } = useCommands();
    const [count, setCount] = useState(0);
    props.renders.n++;
    useScopedCommands("page", [
      cmd("page.go", "Go", { shortcut: "alt+g", run: () => void props.hits.push(`go ${count}`) }),
    ]);
    return (
      <button type="button" onClick={() => setCount((c) => c + 1)}>
        {`${states.length} commands`}
      </button>
    );
  }

  test("a list rebuilt every render registers once, does not loop, and runs its latest closure", async () => {
    const hits: string[] = [];
    const renders = { n: 0 };
    render(wrap([], [], <Fresh hits={hits} renders={renders} />));
    await screen.findByText("1 commands");
    // Settled: the registration re-rendered the reader once, not without end.
    await new Promise((r) => setTimeout(r, 50));
    const settled = renders.n;
    expect(settled).toBeLessThan(6);
    await new Promise((r) => setTimeout(r, 50));
    expect(renders.n).toBe(settled);
    fireEvent.click(screen.getByRole("button"));
    await waitFor(() => {
      fireEvent.keyDown(document.body, { key: "g", code: "KeyG", altKey: true });
      expect(hits.at(-1)).toBe("go 1");
    });
  });

  /** Registers one page command that needs plugin.edit and shows its state. */
  function Guarded(props: { readonly hits: string[] }): ReactNode {
    const { states } = useCommands();
    useScopedCommands("page", [
      cmd("page.edit", "Edit", {
        shortcut: "alt+e",
        permission: "plugin.edit",
        run: () => void props.hits.push("edit"),
      }),
    ]);
    const state = states.find((s) => s.command.id === "page.edit");
    return <span>{state === undefined ? "none" : state.enabled ? "enabled" : `needs ${state.missing ?? "?"}`}</span>;
  }

  test("[GOV-002] a page command that names a permission runs for whoever holds it, and says what is missing otherwise", async () => {
    const hits: string[] = [];
    render(wrap([], ["plugin.edit"], <Guarded hits={hits} />));
    await screen.findByText("enabled");
    fireEvent.keyDown(document.body, { key: "e", code: "KeyE", altKey: true });
    expect(hits).toEqual(["edit"]);
    cleanup();
    render(wrap([], [], <Guarded hits={hits} />));
    await screen.findByText("needs plugin.edit");
    fireEvent.keyDown(document.body, { key: "e", code: "KeyE", altKey: true });
    expect(hits).toEqual(["edit"]);
  });
  /** A canvas page that registers its own Undo under its own key, as the app and plugin canvases do. */
  function Canvas(props: { readonly name: string; readonly hits: string[] }): ReactNode {
    const { states } = useCommands();
    useScopedCommands(props.name, [
      cmd("edit.undo", "Undo", { shortcut: "mod+z", run: () => void props.hits.push(`undo on ${props.name}`) }),
    ]);
    return <span>{`${props.name}: ${states.filter((st) => st.command.id === "edit.undo").length} undo`}</span>;
  }

  function Pages(props: { readonly hits: string[] }): ReactNode {
    const [page, setPage] = useState("app");
    return (
      <>
        <button type="button" onClick={() => setPage("plugin")}>
          Open the plugin
        </button>
        <Canvas key={page} name={page} hits={props.hits} />
      </>
    );
  }

  test("going from one page to another that registers the same command id swaps them in one step (row 342)", async () => {
    const hits: string[] = [];
    render(wrap([], [], <Pages hits={hits} />));
    await screen.findByText("app: 1 undo");
    // The app canvas leaves and the plugin canvas arrives in one commit: its Undo replaces the app canvas's.
    fireEvent.click(screen.getByRole("button", { name: "Open the plugin" }));
    await screen.findByText("plugin: 1 undo");
    fireEvent.keyDown(document.body, { key: "z", code: "KeyZ", ctrlKey: true });
    expect(hits).toEqual(["undo on plugin"]);
  });
});
