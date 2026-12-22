// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, setDefaultTimeout, test } from "bun:test";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { applyDraft, choose, expected, openDesigner, press, type, unfold } from "./source-form.test-kit.tsx";

// Booting the whole app (router, documents, validator) takes seconds under the coverage run.
setDefaultTimeout(60000);
afterEach(cleanup);

describe("[STU-063] a data source is configured in a form, without JSON [DAT-001]", () => {
  test("a REST source: base URL, path, parameters, header, sign-in and the value inside the answer", async () => {
    const designer = await openDesigner();
    press("Add data source");
    type("Name", "openTasks");
    await choose("Value type: type", "Task");
    await choose("Value type: one or many", "A list of");
    await choose("Base URL", "apiBaseUrl");
    expect(screen.getByText("Production: https://api.example.com/v1")).toBeTruthy();
    type("Path", "/users/{user}/tasks");

    unfold("Parameters");
    press("Add parameter");
    type("Name of entry 1", "user");
    type("Value of user", "me");
    press("Add parameter");
    type("Name of entry 2", "size");
    await choose("Kind of size", "Expression");
    type("Value of size", "10 + 5");

    unfold("Headers and sign-in");
    fireEvent.click(screen.getByRole("switch", { name: "Send the user's sign-in" }));
    press("Add header");
    type("Name of entry 1", "Accept-Language", screen.getByRole("list", { name: "Headers and sign-in" }));
    type("Value of Accept-Language", "en");

    unfold("Response");
    type("Take the value from", "items");
    await applyDraft();
    expect(designer.sources()[0]).toEqual({ ...expected("openTasks"), id: expect.any(String) });
  });

  test("a REST source that sends a POST and transforms the answer [DAT-004]", async () => {
    const designer = await openDesigner();
    press("Add data source");
    type("Name", "taskCount");
    await choose("Value type: type", "int");
    await choose("Base URL", "apiBaseUrl");
    await choose("Method", "POST");
    type("Path", "/tasks/count");
    unfold("Response");
    await choose("Read the answer as: type", "Count");
    type("Transform", "response.total");
    await applyDraft();
    expect(designer.sources()[0]).toEqual({ ...expected("taskCount"), id: expect.any(String) });
  });

  test("a static source: its value is filled in field by field from the type", async () => {
    const designer = await openDesigner();
    press("Add data source");
    type("Name", "categories");
    await choose("Kind", "Fixed data");
    await choose("Value type: type", "Profile");
    await choose("Value type: one or many", "A list of");
    press("Add item");
    type("name", "Education");
    await applyDraft();
    expect(designer.sources()[0]).toEqual({ ...expected("categories"), id: expect.any(String) });
  });

  test("a database source: collection, conditions, order and amount [DB-006]", async () => {
    const designer = await openDesigner();
    press("Add data source");
    type("Name", "saved");
    await choose("Kind", "On-device database");
    await choose("Value type: type", "Task");
    await choose("Value type: one or many", "A list of");
    await choose("Collection", "tasks");
    unfold("Parameters");
    press("Add parameter");
    type("Name of entry 1", "words");
    type("Value of words", "plux");

    press("Add condition");
    await choose("Field", "done");
    press("Add condition");
    const conditions = within(screen.getByRole("group", { name: "Conditions" })).getAllByRole("listitem");
    const second = conditions[1] as HTMLElement;
    await choose("Field", "title", second);
    await choose("Comparison", "contains", second);
    await choose("Compare with", "A parameter", second);

    await choose("Sort by", "title");
    fireEvent.click(screen.getByRole("switch", { name: "Largest or latest first" }));
    type("At most", "20");
    await applyDraft();
    expect(designer.sources()[0]).toEqual({ ...expected("saved"), id: expect.any(String) });
  });
});

const source = (config: Record<string, unknown>, more: Record<string, unknown> = {}) => ({
  dataSources: [
    {
      id: "01a0c450-6c00-7014-8000-000000000c0f",
      name: "tasks",
      kind: "rest",
      type: "string",
      mock: "",
      config,
      ...more,
    },
  ],
});

describe("[STU-063] the form keeps and explains what it holds", () => {
  test("changing the kind drops what the new kind refuses and keeps keys Studio does not know", async () => {
    const designer = await openDesigner(source({ baseUrl: "apiBaseUrl", path: "/x", "x-import": { a: 1 } }));
    await screen.findByText('x-import: {"a":1}');
    await choose("Kind", "On-device database");
    await choose("Collection", "tasks");
    await applyDraft();
    expect(designer.sources()[0]?.["config"]).toEqual({ collection: "tasks", "x-import": { a: 1 } });
  });

  test("the compiler's problem is at its field, and a problem in a closed section is counted on its head", async () => {
    await openDesigner(source({ path: "tasks", select: "a b" }), {
      compiler: () => [
        { code: "PLX-1170", path: "/dataSources/0/config", message: "a rest source needs a baseUrl" },
        { code: "PLX-1171", path: "/dataSources/0/config/path", message: "path must start with /" },
        { code: "PLX-1172", path: "/dataSources/0/config/select", message: "select is not a dot path" },
        { code: "PLX-1000", path: "/pages/0", message: "not about a source" },
      ],
    });
    const path = await screen.findByLabelText("Path");
    await waitFor(() => expect(path.getAttribute("aria-invalid")).toBe("true"));
    expect(screen.getAllByText("path must start with /").length).toBe(2);
    expect(screen.getAllByText("a rest source needs a baseUrl").length).toBe(2);
    expect(screen.getByRole("button", { name: /^Response.*1 problem/ })).toBeTruthy();
    expect(screen.queryByText("not about a source")).toBeNull();
    type("Path", "/tasks");
    expect(await screen.findByText("You can apply it, but 3 problems stop a release.")).toBeTruthy();
    await applyDraft();
  });

  test("a header that carries a credential says why it is refused and is not saved [DAT-003]", async () => {
    await openDesigner(source({ baseUrl: "apiBaseUrl", path: "/x" }), {
      compiler: (plugin) =>
        JSON.stringify(plugin).includes("Authorization")
          ? [{ code: "PLX-1174", path: "/dataSources/0/config/headers/Authorization", message: "no credentials" }]
          : [],
    });
    await screen.findByLabelText("Path");
    unfold("Headers and sign-in");
    press("Add header");
    type("Name of entry 1", "Authorization");
    expect(await screen.findByText(/This header carries a credential/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Apply" }).matches(":disabled, [aria-disabled=true]")).toBe(true);
  });

  test("a new base URL is an app variable with an address in each environment, on a domain the plugin may reach [DAT-003] [SEC-080]", async () => {
    const designer = await openDesigner(source({ path: "/x" }));
    await screen.findByLabelText("Path");
    press("New base URL");
    type("Variable name", "apiBaseUrl");
    expect(screen.getByText("The app already has a variable with this name.")).toBeTruthy();
    type("Variable name", "shopUrl");
    type("Address in Production", "https://shop.example.net/v2");
    type("Address in Staging", "https://staging.example.org");
    press("Add base URL");
    press("Let this plugin reach shop.example.net");
    await applyDraft();
    expect(designer.sources()[0]?.["config"]).toEqual({ baseUrl: "shopUrl", path: "/x" });
    expect((designer.plugin()["capabilities"] as Record<string, unknown>)["networkDomains"]).toContain(
      "shop.example.net",
    );
    await waitFor(() =>
      expect(designer.savedToApp()).toEqual({
        "/variables/2": { name: "shopUrl", type: "string" },
        "/environments/0/values/shopUrl": "https://shop.example.net/v2",
        "/environments/1/values/shopUrl": "https://staging.example.org",
      }),
    );
  });

  test("an address an environment lacks is added where the base URL is chosen [DAT-003]", async () => {
    const designer = await openDesigner(source({ baseUrl: "apiBaseUrl", path: "/x" }), {
      app: {
        environments: [
          { key: "production", name: "Production", values: { apiBaseUrl: "https://api.example.com/v1" } },
          { key: "staging", name: "Staging" },
        ],
      },
    });
    expect(await screen.findByText("Staging: no address yet")).toBeTruthy();
    press("Add the missing addresses");
    expect(screen.queryByLabelText("Address in Production")).toBeNull();
    type("Address in Staging", "https://staging.api.example.com/v1");
    press("Set the addresses");
    expect(screen.getByText("Staging: https://staging.api.example.com/v1")).toBeTruthy();
    await applyDraft();
    await waitFor(() =>
      expect(designer.savedToApp()).toEqual({
        "/environments/1/values": { apiBaseUrl: "https://staging.api.example.com/v1" },
      }),
    );
  });

  test("a filter an import wrote is shown as it is, group in group, and edited in place [DB-006]", async () => {
    const designer = await openDesigner(
      source(
        {
          collection: "tasks",
          filter: {
            or: [{ field: "done", op: "eq", value: true }, { not: { field: "title", op: "in", value: ["a", "b"] } }],
          },
        },
        { kind: "database", type: "list<Task>", mock: [] },
      ),
    );
    const groups = await screen.findAllByRole("group", { name: "Conditions" });
    expect(groups.length).toBe(2);
    type("Values, separated by commas", "a, c", groups[1]);
    await choose("Comparison", "is empty", within(groups[0] as HTMLElement).getAllByRole("listitem")[0] as HTMLElement);
    await applyDraft();
    expect(designer.sources()[0]?.["config"]).toEqual({
      collection: "tasks",
      filter: { or: [{ field: "done", op: "isNull" }, { not: { field: "title", op: "in", value: ["a", "c"] } }] },
    });
    press("Remove group");
    press("Remove condition");
    await applyDraft();
    expect(designer.sources()[0]?.["config"]).toEqual({ collection: "tasks" });
  });

  test("a read-only source shows its configuration and lets nothing be changed", async () => {
    await openDesigner(source({ baseUrl: "apiBaseUrl", path: "/x" }), { permissions: [] });
    expect((await screen.findByLabelText("Path")).matches(":disabled")).toBe(true);
    expect(screen.getByRole("button", { name: "New base URL" }).matches(":disabled, [aria-disabled=true]")).toBe(true);
  });

  test("a Plux Function source says that apps do not load it yet", async () => {
    await openDesigner(source({}, { kind: "function" }));
    expect(await screen.findByRole("note")).toBeTruthy();
    expect(screen.queryByLabelText("Path")).toBeNull();
  });
});
