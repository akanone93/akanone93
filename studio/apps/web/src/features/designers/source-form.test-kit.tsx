// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Problem } from "@plux/validator";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";

type Json = Record<string, unknown>;

/**
 * The documents the Go compiler accepts (`TestStudioSourceForms` in backend/internal/compiler): what the form saves
 * here is what that test compiles, so a form that writes a refused configuration fails one of the two.
 */
export const fixture = JSON.parse(
  readFileSync(
    join(import.meta.dir, "../../../../../../backend/internal/compiler/testdata/studio_sources.json"),
    "utf8",
  ),
) as {
  readonly collections: readonly Json[];
  readonly dataSources: readonly Json[];
  readonly triggers: { readonly dataSources: Readonly<Record<string, Json>> };
  readonly actionGraphs: readonly Json[];
};

/** One source of the fixture by its name, without the identity Studio makes. */
export function expected(name: string): Json {
  const found = fixture.dataSources.find((s) => s["name"] === name);
  if (found === undefined) {
    throw new Error(`no source ${name} in the fixture`);
  }
  const { id: _, ...rest } = found;
  return rest;
}

const app = JSON.parse(
  readFileSync(join(import.meta.dir, "../../../../../../schema/testdata/documents/data/app.json"), "utf8"),
) as Json;

const page = {
  kind: "page",
  path: "pages/home.page.json",
  json: { id: "home", key: "home", route: "home", kind: "page", pageKind: "screen", root: { id: "r", children: [] } },
};

const graphs = fixture.actionGraphs.map((json) => ({
  kind: "actionGraph",
  path: `actions/${String(json["key"])}.graph.json`,
  json,
}));

const surface = (): CanvasSurface => ({
  layoutScreens: (docs) => Promise.resolve(docs.map((d) => ({ id: d.id, contentHeight: 300 }))),
  setViewport: () => undefined,
  setPaused: () => undefined,
  pan: () => undefined,
  zoomAbout: () => undefined,
  viewport: { x: 0, y: 0, zoom: 1 },
  dispose: () => undefined,
});

export interface Designer {
  /** The plugin's data sources as the edit session holds them. */
  readonly sources: () => readonly Json[];
  readonly plugin: () => Json;
  /** What was saved to the app document, by JSON pointer: the app is edited in a session of its own. */
  readonly savedToApp: () => Json;
}

/** Opens the data source designer of a plugin whose app has the types, variables and environments of the fixture. */
export async function openDesigner(
  plugin: Json = {},
  options: {
    readonly app?: Json;
    readonly permissions?: readonly string[];
    readonly compiler?: (plugin: Json, app: Json) => readonly Partial<Problem>[];
  } = {},
): Promise<Designer> {
  let edit: EditSession | undefined;
  const sent: NonNullable<NonNullable<Parameters<typeof renderApp>[1]>["sent"]> = [];
  const pluginDocument: Json = {
    id: "pl",
    kind: "plugin",
    entryPage: "home",
    pages: ["home"],
    collections: fixture.collections,
    capabilities: { networkDomains: ["api.example.com", "staging.api.example.com", "*.example.org"] },
    ...plugin,
  };
  const appDocument: Json = { ...app, ...options.app };
  renderApp(`/o/${orgA}/apps/app1/plugins/pl`, {
    permissions: [...(options.permissions ?? ["plugin.edit", "app.edit"])],
    documents: [{ kind: "plugin", path: "plugin.json", json: pluginDocument }, page, ...graphs],
    appDocuments: [
      { kind: "app", path: "app.json", json: appDocument },
      { kind: "theme", path: "theme.json", json: { kind: "theme", tokens: {} } },
    ],
    surface,
    sent,
    editor: (e) => {
      edit = e;
    },
    validator: () => ({
      load: async () => [],
      validatePage: async () => [],
      checkPlugin: async (file, data, appData) =>
        (options.compiler?.(JSON.parse(data) as Json, JSON.parse(appData) as Json) ?? []).map((p) => ({
          code: "PLX-1",
          severity: "error" as const,
          file,
          path: "",
          message: "",
          ...p,
        })),
      dispose: () => undefined,
    }),
  });
  fireEvent.click(await screen.findByRole("tab", { name: /^Editors/ }, { timeout: 10000 }));
  const buttons = await screen.findAllByRole("button", { name: "Data sources" }, { timeout: 10000 });
  fireEvent.click(buttons[0] as HTMLElement);
  await screen.findByRole("button", { name: "Add data source" });
  const current = () => (edit?.store.getState().docs["plugin.json"]?.content as Json | undefined) ?? pluginDocument;
  return {
    plugin: current,
    sources: () => (current()["dataSources"] ?? []) as readonly Json[],
    savedToApp: () =>
      Object.fromEntries(
        sent
          .filter((s) => s.path === "app.json")
          .flatMap((s) => s.ops)
          .filter((op) => op.op !== "test")
          .map((op) => [op.path, "value" in op ? op.value : undefined]),
      ),
  };
}

/** Types into the field with this label, as a person sees it. */
export function type(label: string, value: string, inside: HTMLElement = document.body): void {
  fireEvent.change(within(inside).getByLabelText(label), { target: { value } });
}

export const press = (name: string, inside: HTMLElement = document.body): void => {
  fireEvent.click(within(inside).getByRole("button", { name }));
};

/** Opens a folding section by its title. */
export function unfold(title: string): void {
  const head = screen.getByRole("button", { name: new RegExp(`^${title}`) });
  if (head.getAttribute("aria-expanded") !== "true") {
    fireEvent.click(head);
  }
}

/** Chooses an entry of a list by its label and the entry's text. */
export async function choose(label: string, option: string, inside: HTMLElement = document.body): Promise<void> {
  const box = within(inside).getByRole("combobox", { name: label });
  fireEvent.click(box);
  const entry = await screen.findByRole("option", { name: option });
  // Base UI ignores a press that comes with the opening of the list.
  await act(() => new Promise((resolve) => setTimeout(resolve, 400)));
  fireEvent.pointerDown(entry, { pointerType: "mouse" });
  fireEvent.mouseDown(entry);
  fireEvent.pointerUp(entry, { pointerType: "mouse" });
  fireEvent.mouseUp(entry);
  fireEvent.click(entry);
  await waitFor(() => {
    if (screen.queryByRole("option", { name: option }) !== null) {
      throw new Error(`the list ${label} is still open`);
    }
  });
}

/** Applies the draft once the checks allow it. */
export async function applyDraft(): Promise<void> {
  const button = screen.getByRole("button", { name: "Apply" });
  await waitFor(() => {
    if (button.matches(":disabled, [aria-disabled=true]")) {
      throw new Error("Apply is disabled");
    }
  });
  fireEvent.click(button);
}
