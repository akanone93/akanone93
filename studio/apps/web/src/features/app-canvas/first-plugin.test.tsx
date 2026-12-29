// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp, type Upstream } from "../../test-harness.tsx";

afterEach(cleanup);

const path = `/o/${orgA}/apps/app-new`;
const empty = (over: Upstream = {}): Upstream => ({
  permissions: ["app.read", "app.manage"],
  creation: { calls: [] },
  summaries: [],
  pluginDocuments: {},
  appDocuments: [],
  ...over,
});

describe("the first plugin of a new app [STU-015]", () => {
  test("an app with no plugins says so, and New plugin creates the first one", async () => {
    const state = empty();
    renderApp(path, state);
    await screen.findByText("This app has no plugins yet.");
    fireEvent.click(screen.getByRole("button", { name: "New plugin" }));
    const dialog = await screen.findByRole("dialog", { name: "New plugin" });
    fireEvent.change(within(dialog).getByLabelText("Name"), { target: { value: "Loans" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await waitFor(() => expect(state.creation?.calls).toEqual(["plugin:app-new:loans:Loans:starter"]));
    await waitFor(() => expect(screen.queryByText("This app has no plugins yet.") === null).toBe(true));
  });

  test("From an AI prompt creates it and opens it with the assistant asking for its screens [AI-010]", async () => {
    const state = empty({ ai: {} });
    const { router } = renderApp(path, state);
    await screen.findByText("This app has no plugins yet.");
    fireEvent.click(screen.getByRole("button", { name: "New plugin" }));
    const dialog = await screen.findByRole("dialog", { name: "New plugin" });
    const describeIt = within(dialog).getByRole("button", { name: "From an AI prompt" });
    expect(describeIt.matches(":disabled, [aria-disabled=true]")).toBe(true);
    fireEvent.change(within(dialog).getByLabelText("Name"), { target: { value: "Loans" } });
    fireEvent.click(describeIt);
    await waitFor(() => expect(router.state.location.pathname).toBe(`${path}/plugins/plugin-loans`));
    expect(state.creation?.calls).toEqual(["plugin:app-new:loans:Loans:starter"]);
    expect(await screen.findByRole("textbox", { name: "Describe the screens" }, { timeout: 4000 })).toBeTruthy();
  });

  test("a refused plugin is reported and the dialog stays on the canvas", async () => {
    const state = empty({ creation: { calls: [], refuse: { plugin: "no" } } });
    renderApp(path, state);
    await screen.findByText("This app has no plugins yet.");
    fireEvent.click(screen.getByRole("button", { name: "New plugin" }));
    const dialog = await screen.findByRole("dialog", { name: "New plugin" });
    fireEvent.change(within(dialog).getByLabelText("Name"), { target: { value: "Loans" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save" }));
    await screen.findByText("The change could not be saved.");
  });

  test("an app at its plugin limit says so in the dialog", async () => {
    const reason = "PLX-1320: the app has 2 plugins, the limit app.plugins";
    const state = empty({ creation: { calls: [], refuse: { plugin: reason } } });
    renderApp(path, state);
    await screen.findByText("This app has no plugins yet.");
    fireEvent.click(screen.getByRole("button", { name: "New plugin" }));
    const dialog = await screen.findByRole("dialog", { name: "New plugin" });
    fireEvent.change(within(dialog).getByLabelText("Name"), { target: { value: "Loans" } });
    const save = within(dialog).getByRole("button", { name: "Save" });
    fireEvent.click(save);
    const alert = await within(dialog).findByRole("alert");
    expect(alert.textContent).toContain(reason);
    await waitFor(() => expect(save.getAttribute("aria-disabled")).not.toBe("true"));
  });

  test("Cancel is not styled as the dialog's primary action", async () => {
    renderApp(path, empty());
    await screen.findByText("This app has no plugins yet.");
    fireEvent.click(screen.getByRole("button", { name: "New plugin" }));
    const dialog = await screen.findByRole("dialog", { name: "New plugin" });
    const classes = (name: string) => within(dialog).getByRole("button", { name }).className;
    expect(classes("Cancel")).not.toContain("bg-primary");
    expect(classes("Save")).toContain("bg-primary");
  });
});
