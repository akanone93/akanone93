// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp } from "../../test-harness.tsx";
import type { CanvasSurface } from "../plugin-canvas/surface.ts";
import type { ValidatorClient } from "../problems/validator-client.ts";

afterEach(cleanup);

type Sent = NonNullable<NonNullable<Parameters<typeof renderApp>[1]>["sent"]>;

const surface = (): CanvasSurface => ({
  layoutScreens: async () => [],
  setViewport: () => undefined,
  pan: () => undefined,
  zoomAbout: () => undefined,
  viewport: { x: 0, y: 0, zoom: 1 },
  dispose: () => undefined,
});

/** The server's check of a value against its variable's type, as the validator reports it: `retries` is an `int`. */
const validator = (): ValidatorClient => ({
  load: async () => [],
  validatePage: async (file, data) => {
    const doc = JSON.parse(data) as { environments?: { values?: Record<string, unknown> }[] };
    const retries = doc.environments?.[1]?.values?.["retries"];
    return retries === undefined || typeof retries === "number"
      ? []
      : [
          {
            code: "PLX-1201",
            severity: "error",
            file,
            path: "/environments/1/values/retries",
            message: `${JSON.stringify(retries)} is not a int`,
          },
        ];
  },
  dispose: () => undefined,
});

const app = {
  kind: "app",
  path: "app.json",
  json: {
    schemaVersion: "1.0.0",
    kind: "app",
    entryRoute: "home",
    variables: [
      { name: "apiBaseUrl", type: "string" },
      { name: "mapTiles", type: "string" },
      { name: "retries", type: "int" },
      { name: "apiKey", type: "string", sensitive: true },
    ],
    environments: [
      { key: "production", name: "Production", values: { apiBaseUrl: "https://api.example.test" } },
      {
        key: "staging",
        name: "Staging",
        values: { apiBaseUrl: "https://staging.example.test", retries: 3, apiKey: "s3cr3t-token" },
      },
    ],
  },
};

function sentOp(sent: Sent, op: string, path: string): { value?: unknown } | undefined {
  return sent.flatMap((s) => (s.path === "app.json" ? s.ops : [])).find((o) => o.op === op && o.path === path);
}

async function openForm(permissions: string[], sent: Sent): Promise<HTMLElement> {
  renderApp(`/o/${orgA}/apps/app1`, {
    surface: () => surface(),
    summaries: [{ id: "loans", key: "loans", name: "Loans" }],
    permissions,
    appDocuments: [app],
    sent,
    validator,
  });
  // The first render loads the whole app, which takes a while on a cold start.
  fireEvent.click(await screen.findByRole("tab", { name: /Overview/ }, { timeout: 15_000 }));
  fireEvent.click(await screen.findByRole("button", { name: "Environment variables…" }));
  return screen.findByRole("dialog", { name: /Environment variables/ });
}

const editor = ["app.read", "app.manage", "plugin.read", "plugin.edit"];

describe("[STU-117] each environment's variables in a form on the app canvas", () => {
  test("lists each environment's values, and edits, adds and removes them in app.json", async () => {
    const sent: Sent = [];
    const dialog = await openForm(editor, sent);
    const production = within(dialog).getByRole("region", { name: "Production" });
    const staging = within(dialog).getByRole("region", { name: "Staging" });
    const url = (await within(production).findByLabelText("Value of apiBaseUrl in Production")) as HTMLInputElement;
    expect(url.value).toBe("https://api.example.test");
    expect((within(staging).getByLabelText("Value of retries in Staging") as HTMLInputElement).value).toBe("3");

    fireEvent.change(url, { target: { value: "https://api2.example.test" } });
    await waitFor(() => expect(sentOp(sent, "replace", "/environments/0/values/apiBaseUrl")).toBeDefined(), {
      timeout: 5000,
    });
    expect(sentOp(sent, "replace", "/environments/0/values/apiBaseUrl")?.value).toBe("https://api2.example.test");

    // A value is written as its variable's type: `retries` is an int.
    fireEvent.change(within(staging).getByLabelText("Value of retries in Staging"), { target: { value: "5" } });
    await waitFor(() => expect(sentOp(sent, "replace", "/environments/1/values/retries")?.value).toBe(5), {
      timeout: 5000,
    });

    fireEvent.change(within(staging).getByLabelText("Name"), { target: { value: "mapTiles" } });
    fireEvent.change(within(staging).getByLabelText("Value"), { target: { value: "https://tiles.example.test" } });
    fireEvent.click(within(staging).getByRole("button", { name: "Add variable" }));
    await waitFor(() => expect(sentOp(sent, "add", "/environments/1/values/mapTiles")).toBeDefined(), {
      timeout: 5000,
    });
    expect(sentOp(sent, "add", "/environments/1/values/mapTiles")?.value).toBe("https://tiles.example.test");
    expect(await within(staging).findByLabelText("Value of mapTiles in Staging")).toBeTruthy();

    fireEvent.click(within(staging).getByRole("button", { name: "Remove retries from Staging" }));
    await waitFor(() => expect(sentOp(sent, "remove", "/environments/1/values/retries")).toBeDefined(), {
      timeout: 5000,
    });
    await waitFor(() => expect(within(staging).queryByLabelText("Value of retries in Staging") === null).toBe(true));
  }, 30_000);

  test("refuses the names the server refuses, and shows the server's finding on a value", async () => {
    const sent: Sent = [];
    const dialog = await openForm(editor, sent);
    const production = within(dialog).getByRole("region", { name: "Production" });
    const name = within(production).getByLabelText("Name");
    fireEvent.change(within(production).getByLabelText("Value"), { target: { value: "x" } });
    const add = within(production).getByRole("button", { name: "Add variable" });
    const refused = async (typed: string, message: RegExp) => {
      fireEvent.change(name, { target: { value: typed } });
      expect(await within(production).findByText(message)).toBeTruthy();
      expect(add.matches(":disabled, [aria-disabled=true]")).toBe(true);
    };
    await refused("Map-Tiles", /starts with a lower-case letter/);
    await refused("unknownVar", /No variable unknownVar is declared/);
    await refused("apiKey", /apiKey is sensitive/);
    await refused("apiBaseUrl", /Production already gives apiBaseUrl a value/);

    const staging = within(dialog).getByRole("region", { name: "Staging" });
    fireEvent.change(within(staging).getByLabelText("Value of retries in Staging"), { target: { value: "many" } });
    expect(await within(staging).findByText(/"many" is not a int/, {}, { timeout: 5000 })).toBeTruthy();
    expect(sentOp(sent, "add", "/environments/0/values/unknownVar")).toBeUndefined();
  }, 30_000);

  test("never shows the value of a sensitive variable, and does not let it be edited", async () => {
    const sent: Sent = [];
    const dialog = await openForm(editor, sent);
    const key = (await within(dialog).findByLabelText("Value of apiKey in Staging")) as HTMLInputElement;
    expect(key.value).toBe("");
    expect(key.disabled).toBe(true);
    expect(dialog.textContent).not.toContain("s3cr3t-token");
    expect(sent).toEqual([]);
  }, 30_000);

  test("[GOV-002] is read-only without app.manage, and sends nothing", async () => {
    const sent: Sent = [];
    const dialog = await openForm(["app.read", "plugin.read", "plugin.edit"], sent);
    const value = (await within(dialog).findByLabelText("Value of apiBaseUrl in Production")) as HTMLInputElement;
    expect(value.disabled).toBe(true);
    const production = within(dialog).getByRole("region", { name: "Production" });
    expect(
      within(production).getByRole("button", { name: "Add variable" }).matches(":disabled, [aria-disabled=true]"),
    ).toBe(true);
    expect(sent).toEqual([]);
  }, 30_000);
});
