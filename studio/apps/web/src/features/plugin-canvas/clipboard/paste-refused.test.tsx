// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, mock, test } from "bun:test";
import { createStudioI18n } from "@plux/i18n";
import { act, cleanup, render, screen } from "@testing-library/react";
import { I18nProvider } from "../../../i18n-provider.tsx";
import { CommandsProvider, useCommands } from "../../../lib/commands/commands-context.tsx";
import { createRegistry } from "../../../lib/commands/registry.ts";
import { loadSourceCatalogue } from "../../../test-harness.tsx";
import type { Board } from "./board.ts";
import { type ClipboardInput, useClipboard } from "./use-clipboard.tsx";

afterEach(cleanup);

/** A browser that takes what is written and refuses to be read. */
const unreadable: Board = {
  writeText: async () => undefined,
  readText: () => Promise.reject(new DOMException("denied", "NotAllowedError")),
};

function setup(edit: ClipboardInput["edit"]) {
  const run = new Map<string, () => unknown>();
  function Canvas() {
    const dialog = useClipboard({
      screens: [{ id: "s", root: { id: "r", type: "Column", children: [{ id: "a", type: "Text", props: {} }] } }],
      screenOf: new Map([["a", "s"]]),
      selected: () => ["a"],
      edit,
      canEdit: true,
      source: { app: "app", plugin: "plugin" },
      has: { functions: new Set(), translations: new Set(), assets: new Set(), dataSources: new Set() },
      validatePage: async () => [],
      clipboard: unreadable,
    });
    const { registry } = useCommands();
    for (const id of ["edit.copy", "edit.paste"]) {
      const command = registry.byShortcut(id === "edit.copy" ? "mod+c" : "mod+v");
      if (command !== undefined) {
        run.set(id, command.run);
      }
    }
    return dialog;
  }
  render(
    <I18nProvider studio={createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false })}>
      <CommandsProvider value={{ registry: createRegistry([]), states: [], permissions: ["plugin.edit"] }}>
        <Canvas />
      </CommandsProvider>
    </I18nProvider>,
  );
  return async (id: string) => {
    await act(async () => {
      await Bun.sleep(0);
      await run.get(id)?.();
    });
  };
}

describe("[STU-067] paste when the browser refuses to read the clipboard", () => {
  test("it says why when Studio has copied nothing", async () => {
    const edit = mock(() => undefined);
    const press = setup(edit);
    await Bun.sleep(50);
    await press("edit.paste");
    expect((await screen.findByRole("dialog")).textContent).toContain("did not let Studio read the clipboard");
    expect(edit).not.toHaveBeenCalled();
  });

  test("it pastes Studio's own last copy", async () => {
    const edit = mock(() => undefined);
    const press = setup(edit);
    await Bun.sleep(50);
    await press("edit.copy");
    await press("edit.paste");
    expect(edit).toHaveBeenCalledTimes(1);
  });
});
