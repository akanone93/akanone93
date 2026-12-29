// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { EditSession } from "../editor/edit-session.ts";
import type { ValidatorClient } from "../problems/validator-client.ts";
import { grantsOf, withGrants } from "./plugin-grants.tsx";

setDefaultTimeout(30000);
afterEach(cleanup);

const plugin = {
  id: "pl",
  kind: "plugin",
  key: "pay",
  capabilities: { nativeRoutes: ["/help"], networkDomains: ["api.example.com"] },
};
const documents = [{ kind: "plugin", path: "plugin.json", json: plugin }];
const validator = (): ValidatorClient => ({
  load: async () => [],
  validatePage: async (file, data) =>
    data.includes("camera")
      ? [
          {
            code: "PLX-2061",
            severity: "error",
            file,
            path: "/capabilities/deviceApis/0",
            message: 'the app does not approve the device API "camera"',
          },
        ]
      : [],
  tool: async () => undefined,
  dispose: () => undefined,
});
const open = (observe: (edit: EditSession) => void, extra: object = {}) =>
  renderApp(`/o/${orgA}/apps/app1/security/plugins`, {
    permissions: ["app.read", "app.edit"],
    documents,
    appDocuments: [{ kind: "app", path: "app.json", json: { id: "app1", kind: "app" } }],
    pluginDocuments: { pl: documents },
    appsGrid: { apps: [], calls: [], plugins: [{ id: "pl", key: "pay", name: "Payments" }] },
    functions: {
      functions: [
        { name: "bank.fee", version: 3 },
        { name: "bank.limits", version: 1 },
      ],
    },
    validator,
    editor: observe,
    ...extra,
  });
const disabled = (el: HTMLElement) => el.matches(":disabled, [aria-disabled=true]");
const choose = async (label: string, option: string) => {
  fireEvent.click(await screen.findByRole("combobox", { name: label }));
  const found = await screen.findByRole("option", { name: option });
  await new Promise((resolve) => setTimeout(resolve, 300));
  for (const press of [fireEvent.pointerDown, fireEvent.mouseDown, fireEvent.pointerUp, fireEvent.mouseUp]) {
    press(found);
  }
  fireEvent.click(found);
};
const saved = (edit: EditSession | undefined) =>
  (edit?.store.getState().docs["plugin.json"]?.content as Record<string, unknown> | undefined)?.["capabilities"] as
    | Record<string, unknown>
    | undefined;

describe("[STU-115] what a plugin asks for [SEC-080] [FN-012]", () => {
  test("nothing listed is nothing granted, and what the form does not know is kept", () => {
    const bare = { id: "pl" };
    expect(withGrants(bare, grantsOf(bare))).toEqual(bare);
    expect(withGrants(plugin, { ...grantsOf(plugin), domains: "" })["capabilities"]).toEqual({
      nativeRoutes: ["/help"],
      networkDomains: [],
    });
  });

  test("grants a deployed function, a device API and a domain through the plugin's edit session (E-B3-08)", async () => {
    let edit: EditSession | undefined;
    open((e) => (edit = e));
    expect((await screen.findByRole("combobox", { name: "Plugin" })).textContent).toContain("Payments");
    await screen.findByText("This plugin may call no function.");
    await choose("Add a function", "bank.fee");
    fireEvent.change(await screen.findByLabelText("Alias of bank.fee"), { target: { value: "stable" } });
    fireEvent.click(screen.getByRole("checkbox", { name: "Haptics" }));
    fireEvent.change(screen.getByLabelText("Network domains"), {
      target: { value: "api.example.com\n *.example.org \n" },
    });
    await waitFor(() => expect(disabled(screen.getByRole("button", { name: "Apply" }))).toBe(false));
    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(saved(edit)).toHaveProperty("functions"));
    expect(saved(edit)).toEqual({
      nativeRoutes: ["/help"],
      networkDomains: ["api.example.com", "*.example.org"],
      functions: [{ id: expect.any(String), function: "bank.fee", alias: "stable" }],
      deviceApis: ["haptics"],
    });
  });

  test("what the app does not approve is not applied, with the reason", async () => {
    open(() => undefined);
    fireEvent.click(await screen.findByRole("checkbox", { name: "Camera" }));
    expect(await screen.findByText(/the app does not approve the device API/)).toBeTruthy();
    expect(disabled(screen.getByRole("button", { name: "Apply" }))).toBe(true);
  });

  test("is read-only while someone else edits the plugin", async () => {
    open(() => undefined, { lockHeldElsewhere: true });
    await waitFor(() => expect(disabled(screen.getByRole("checkbox", { name: "Camera" }))).toBe(true));
  });
});
