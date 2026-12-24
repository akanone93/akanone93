// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import type { MessageInitShape } from "@bufbuild/protobuf";
import { AiModelTest, type AiProviderSchema, AiProviders, AiTask } from "@plux/api";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp, type Upstream } from "../../test-harness.tsx";
import { periodDays } from "./ai-setup.ts";

afterEach(cleanup);

type ProviderInit = MessageInitShape<typeof AiProviderSchema>;

const hosted: ProviderInit = {
  id: "p1",
  key: "example",
  name: "Example AI",
  baseUrl: "https://api.example.com/v1",
  credentialHint: "…x9Qa",
  enabled: true,
  models: [
    {
      id: "m1",
      model: "example-large",
      name: "Large",
      contextTokens: 128000,
      test: AiModelTest.PASSED,
      format: "strict",
      images: true,
      reportsUsage: true,
    },
    { id: "m2", model: "example-small", name: "example-small", test: AiModelTest.PASSED, format: "json" },
  ],
};
const own: ProviderInit = {
  id: "p2",
  key: "ollama",
  name: "Our server",
  baseUrl: "http://ollama:11434/v1",
  enabled: true,
  installation: true,
  local: true,
  models: [{ id: "m3", model: "open-weights", name: "Open", test: AiModelTest.PASSED, format: "schema" }],
};

const open = (state: Upstream = {}) => {
  const full = {
    permissions: ["organization.manage", "ai.manage"],
    ...state,
    aiAdmin: { calls: [], ...state.aiAdmin },
  };
  renderApp(`/o/${orgA}/admin/ai`, full);
  return { calls: full.aiAdmin.calls ?? [] };
};
const write = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });
const press = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));
/** Opens the menu of a provider or a model and takes an entry. */
async function menu(of: string, entry: string): Promise<void> {
  fireEvent.click(await screen.findByRole("button", { name: `Actions for ${of}` }));
  fireEvent.click(await screen.findByRole("menuitem", { name: entry }));
}
/** Base UI takes a choice once its open animation settles, from a full press. */
async function choose(list: string, option: string): Promise<void> {
  fireEvent.click(await screen.findByRole("combobox", { name: list }));
  const found = await screen.findByRole("option", { name: option });
  await new Promise((resolve) => setTimeout(resolve, 400));
  fireEvent.pointerDown(found);
  fireEvent.mouseDown(found);
  fireEvent.pointerUp(found);
  fireEvent.mouseUp(found);
  fireEvent.click(found);
}

describe("AI in Admin", () => {
  test("from nothing to usable: a provider, a model with its test, and what is allowed [AI-001, AI-040]", async () => {
    const { calls } = open();
    await screen.findByText("No model is ready. Add a provider and a model; the model is tested when you add it.");
    press("Add provider");
    write("Name", "Example AI");
    expect((screen.getByLabelText("Short name") as HTMLInputElement).value).toBe("example-ai");
    write("Address of the API", "https://api.example.com/v1");
    const secret = screen.getByLabelText("API key") as HTMLInputElement;
    expect(secret.type).toBe("password");
    fireEvent.change(secret, { target: { value: "secret-token-1234" } });
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Add provider" }));

    const card = await screen.findByRole("group", { name: "Example AI" });
    expect(card.textContent).toContain("Key …1234");
    expect(card.textContent).toContain("Outside the installation");
    expect(document.body.textContent).not.toContain("secret-token-1234");
    expect(calls[0]?.request).toMatchObject({
      key: "example-ai",
      installationWide: false,
      spec: { credential: "secret-token-1234", enabled: true, offeredToAll: false },
    });

    press("Add model to Example AI");
    write("Model", "example-large");
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Add model" }));
    const list = await screen.findByRole("list", { name: "Models of Example AI" });
    await within(list).findByText("Being tested");
    // The page asks again until the test has ended.
    await within(list).findByText("Ready", {}, { timeout: 6000 });
    expect(list.textContent).toContain("Follows a JSON Schema");

    // The model is there, but an organisation has no AI until somebody allows it.
    await screen.findByText("This organisation does not allow AI. Choose below what it allows.");
    expect(screen.getByRole("radio", { name: "No AI" }).getAttribute("aria-checked")).toBe("true");
    fireEvent.click(screen.getByRole("radio", { name: "Any provider" }));
    press("Save");
    await screen.findByText("AI can be used");
    expect(calls.at(-1)).toMatchObject({ method: "setAiPolicy", request: { providers: AiProviders.ANY } });
  }, 15000);

  test("an installation without AI says who turns it on [AI-001]", async () => {
    open({ aiAdmin: { enabled: false } });
    await screen.findByText(/Its operator turns it on with the setting ai\.enabled\./);
  });

  test("the list wants a recent confirmation; what is allowed and the use are shown without it [AI-040, AI-041]", async () => {
    open({ aiAdmin: { providers: [hosted], refuse: { listAiProviders: "PLX-6200: confirm with your security key" } } });
    await screen.findByRole("button", { name: /confirm/i });
    expect(screen.getByRole("radio", { name: "No AI" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Use" })).toBeTruthy();
    expect(screen.queryByRole("group", { name: "Example AI" })).toBeNull();
  });

  test("a change without a key keeps the stored one, and another host asks for the key again [AI-001]", async () => {
    const { calls } = open({ aiAdmin: { providers: [structuredClone(hosted)] } });
    await menu("Example AI", "Edit");
    await screen.findByText("Leave it empty to keep the stored key …x9Qa.");
    expect(screen.queryByLabelText("Short name")).toBeNull();
    write("Address of the API", "https://elsewhere.example.net/v1");
    press("Save");
    await screen.findByText(/Give the key again, so that the stored one is not sent to a stranger\./);
    write("Address of the API", "not an address");
    await screen.findByText("Give an address that starts with https:// or http://.");
    expect(calls).toEqual([]);

    write("Address of the API", "https://api.example.com/v2");
    fireEvent.click(screen.getByRole("switch", { name: "In use" }));
    press("Save");
    await screen.findByText("Switched off");
    expect(calls[0]?.request).toMatchObject({
      id: "p1",
      spec: { baseUrl: "https://api.example.com/v2", credential: "", clearCredential: false, enabled: false },
    });

    await menu("Example AI", "Edit");
    fireEvent.click(await screen.findByRole("checkbox", { name: "Remove the stored key" }));
    press("Save");
    await screen.findByText("No key");
    expect(calls[1]?.request).toMatchObject({ spec: { credential: "", clearCredential: true } });
  });

  test("a refused change says why, and the form keeps what was typed [AI-001]", async () => {
    const reason = "PLX-4001: name the host of a provider: an address is refused by the egress proxy";
    open({ aiAdmin: { providers: [], refuse: { createAiProvider: reason } } });
    fireEvent.click(await screen.findByRole("button", { name: "Add provider" }));
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Add provider" }));
    await screen.findByText("Give it a name.");
    write("Name", "Ours");
    write("Address of the API", "http://10.0.0.7/v1");
    fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Add provider" }));
    await screen.findByText(reason);
    expect((screen.getByLabelText("Address of the API") as HTMLInputElement).value).toBe("http://10.0.0.7/v1");
  });

  test("a failed test shows its reason and is repeated; a model's name and context change [AI-001]", async () => {
    const broken = {
      ...hosted,
      models: [
        {
          id: "m1",
          model: "example-large",
          name: "Large",
          test: AiModelTest.FAILED,
          testCode: "PLX-9003",
          testMessage: "the provider refused the credential",
        },
      ],
    };
    const { calls } = open({ aiAdmin: { providers: [broken] } });
    await screen.findByText("PLX-9003 the provider refused the credential");
    expect(screen.getByText("Test failed")).toBeTruthy();
    await menu("Large", "Test again");
    await screen.findByText("Being tested");
    expect(calls[0]).toMatchObject({ method: "testAiModel", request: { id: "m1", installationWide: false } });

    await menu("Large", "Edit");
    write("Context window in tokens", "32k");
    write("Name shown to people", "");
    press("Save");
    await screen.findByText("Give a whole number, such as 32000.");
    write("Context window in tokens", "32,000");
    press("Save");
    await screen.findByText(/32,000 tokens of context/);
    expect(calls[1]?.request).toMatchObject({ id: "m1", name: "example-large", contextTokens: 32000 });
  });

  test("removing is asked first and takes the models with it [AI-001]", async () => {
    const { calls } = open({ aiAdmin: { providers: [structuredClone(hosted)], tasks: [{ modelId: "m1" }] } });
    await menu("example-small", "Remove");
    const first = await screen.findByRole("alertdialog", { name: "Remove example-small?" });
    fireEvent.click(within(first).getByRole("button", { name: "Cancel" }));
    expect(calls).toEqual([]);
    await menu("example-small", "Remove");
    fireEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(screen.queryByText("example-small") === null).toBe(true));
    await menu("Example AI", "Remove");
    const second = await screen.findByRole("alertdialog", { name: "Remove Example AI?" });
    expect(second.textContent).toContain("Its models and its stored key are removed with it.");
    fireEvent.click(within(second).getByRole("button", { name: "Remove" }));
    await screen.findByText(/No provider yet\./);
    expect(calls.map((c) => c.method)).toEqual(["deleteAiModel", "deleteAiProvider"]);
  });

  test("an organisation sees what the installation offers it, and changes only its own [AI-001]", async () => {
    open({ aiAdmin: { providers: [own, hosted] } });
    const card = await screen.findByRole("group", { name: "Our server" });
    expect(card.textContent).toContain("From the installation");
    expect(card.textContent).toContain("Inside the installation");
    // The key and the offer are the installation's business.
    expect(card.textContent).not.toContain("No key");
    expect(card.textContent).not.toContain("Offered");
    expect(within(card).queryAllByRole("button")).toEqual([]);
    expect(within(screen.getByRole("group", { name: "Example AI" })).getAllByRole("button").length).toBe(4);
  });

  test("a task has its own model and one that takes over, or says which model does it instead [AI-001]", async () => {
    const { calls } = open({
      aiAdmin: { providers: [own, structuredClone(hosted)], tasks: [{ modelId: "m3", installation: true }] },
    });
    const model = await screen.findByRole("combobox", { name: "Model for: New screens" });
    expect(model.textContent).toContain("No choice of its own: Open at Our server");
    expect(screen.getByRole("combobox", { name: "Takes over for: New screens" }).hasAttribute("disabled")).toBe(true);

    await choose("Model for: New screens", "Large at Example AI");
    await waitFor(() => expect(model.textContent).toBe("Large at Example AI"));
    await choose("Takes over for: New screens", "Open at Our server");
    await waitFor(() => expect(calls).toHaveLength(2));
    expect(calls.map((c) => c.request)).toMatchObject([
      { task: AiTask.PAGE, modelId: "m1", fallbackModelId: "" },
      { task: AiTask.PAGE, modelId: "m1", fallbackModelId: "m3" },
    ]);
    // A model cannot take over for itself: choosing the second one as the first leaves the second place empty.
    await choose("Model for: New screens", "Open at Our server");
    await waitFor(() => expect(calls[2]?.request).toMatchObject({ modelId: "m3", fallbackModelId: "" }));
    await choose("Model for: New screens", "No choice of its own: Open at Our server");
    await waitFor(() => expect(calls[3]?.request).toMatchObject({ task: AiTask.PAGE, modelId: "" }));
  }, 15000);

  test("a chosen model that cannot be used says so [AI-001]", async () => {
    open({ aiAdmin: { providers: [{ ...hosted, enabled: false }], tasks: [{ modelId: "m1" }] } });
    const model = await screen.findByRole("combobox", { name: "Model for: Everything else" });
    expect(model.textContent).toBe("Large at Example AI (not ready)");
  });

  test("the use per person, model and task, in total and beside the monthly limit [AI-041]", async () => {
    const usageAsked: { from: string; to: string }[] = [];
    const use = (requests: bigint, inputTokens: bigint) => ({
      requests,
      calls: requests * 2n,
      inputTokens,
      outputTokens: 10n,
    });
    open({
      ai: {
        usageAsked,
        usage: {
          rows: [
            {
              actor: { id: "u1", display: "Ada" },
              task: AiTask.PAGE,
              provider: "Example AI",
              model: "Large",
              usage: use(3n, 9000n),
            },
            {
              actor: { id: "u2", display: "" },
              task: AiTask.EDIT,
              provider: "Example AI",
              model: "Large",
              usage: use(1n, 500n),
            },
          ],
          total: { ...use(4n, 9500n), outputTokens: 20n },
          limits: [{ key: "ai.tokensPerMonthPerOrganization", value: 9520n, effective: 100000000n }],
        },
      },
    });
    const table = await screen.findByRole("table", { name: "Use" });
    const rows = () =>
      within(screen.getByRole("table", { name: "Use" }))
        .getAllByRole("row")
        .map((r) => [...r.children].map((c) => c.textContent));
    expect(within(table).getByRole("columnheader", { name: "Person" })).toBeTruthy();
    expect(rows().slice(1)).toEqual([
      ["Ada", "3", "6", "9,000", "10"],
      ["Someone who left", "1", "2", "500", "10"],
      ["Total", "4", "8", "9,500", "20"],
    ]);
    expect(
      screen.getByRole("meter", { name: "Tokens of this organisation this month" }).getAttribute("aria-valuetext"),
    ).toBe("9,520 of 100,000,000");

    press("Task");
    await waitFor(() => expect(rows()[1]?.[0]).toBe("New screens"));
    press("Model");
    await waitFor(() => expect(rows()[1]?.slice(0, 2)).toEqual(["Large at Example AI", "4"]));
    press("Last month");
    await waitFor(() => expect(usageAsked).toHaveLength(2));
    const now = new Date();
    expect(usageAsked).toEqual([periodDays("month", now), periodDays("last", now)]);
  });

  test("without the permission the page is not offered [AI-001]", async () => {
    renderApp(`/o/${orgA}/admin`, { permissions: ["organization.manage"], admin: { calls: [] } });
    await screen.findByRole("textbox", { name: "Organisation name" });
    expect(screen.queryByRole("link", { name: "AI" })).toBeNull();
  });
});

describe("AI of the installation", () => {
  test("a provider is offered to chosen organisations or to every one [AI-001]", async () => {
    const calls: NonNullable<NonNullable<Upstream["aiAdmin"]>["calls"]> = [];
    renderApp("/installation/ai", {
      installationAdmin: true,
      admin: {
        calls: [],
        installation: {
          organizations: [
            { id: "o1", name: "Acme", createdAtMs: 1n, memberCount: 1n, appCount: 1n },
            { id: "o2", name: "Globex", createdAtMs: 1n, memberCount: 1n, appCount: 1n },
          ],
        },
      },
      aiAdmin: { calls, providers: [structuredClone(own)] },
    });
    await screen.findByText("Offered to no organisation");
    // What an organisation allows and used is its own business.
    expect(screen.queryByRole("radio", { name: "No AI" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Use" })).toBeNull();
    await menu("Our server", "Edit");
    fireEvent.click(await screen.findByRole("checkbox", { name: "Globex" }));
    press("Save");
    await screen.findByText("Offered to one organisation");
    expect(calls[0]?.request).toMatchObject({
      installationWide: true,
      spec: { offeredToAll: false, offeredTo: ["o2"] },
    });
    await menu("Our server", "Edit");
    fireEvent.click(await screen.findByRole("checkbox", { name: "Every organisation" }));
    await waitFor(() => expect(screen.queryByRole("checkbox", { name: "Acme" }) === null).toBe(true));
    press("Save");
    await screen.findByText("Offered to every organisation");
    expect(calls[1]?.request).toMatchObject({ spec: { offeredToAll: true, offeredTo: [] } });
  });
});
