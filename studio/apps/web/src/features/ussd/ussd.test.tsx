// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { Code } from "@connectrpc/connect";
import { ShortCodeState } from "@plux/api";
import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { orgA, renderApp, type Upstream } from "../../test-harness.tsx";
import { moved } from "./route-model.ts";

afterEach(cleanup);

// The first screen of a file loads the area's code, which takes a while on a busy machine.
const slow = { timeout: 10_000 };

const manage = ["ussd.view", "ussd.shortcodes.manage"];

const open = (path: string, state: Upstream = {}) =>
  renderApp(`/o/${orgA}/ussd${path}`, { permissions: manage, ...state });

const type = (label: string, value: string) =>
  fireEvent.change(screen.getByRole("textbox", { name: label }), { target: { value } });

describe("short codes", () => {
  // Verifies: STU-140.
  test("registers a code and shows what to dial to prove it [STU-140]", async () => {
    const sent: unknown[] = [];
    open("", { ussd: { sent } });
    await screen.findByText("No short code is registered yet.", {}, slow);
    type("Code, without star and hash", "804");
    type("Country (two letters)", "et");
    fireEvent.click(screen.getByRole("button", { name: "Register short code" }));
    await screen.findByText("Not proven");
    fireEvent.click(screen.getByRole("button", { name: "Prove ownership" }));
    await screen.findByText(/\*804\*4471#/);
    expect(sent).toEqual([{ register: "804", country: "ET" }, { prove: "sc1" }]);
  });

  // Verifies: STU-140.
  test("asks before a code is released [STU-140]", async () => {
    const sent: unknown[] = [];
    open("", { ussd: { sent, codes: [{ id: "sc1", code: "804" }] } });
    fireEvent.click(await screen.findByRole("button", { name: "Release" }, slow));
    const dialog = await screen.findByRole("alertdialog", { name: "Release 804?" });
    expect(sent).toEqual([]);
    fireEvent.click(within(dialog).getByRole("button", { name: "Release" }));
    await screen.findByText("No short code is registered yet.");
    expect(sent).toEqual([{ release: "sc1" }]);
  });

  // Verifies: STU-140.
  test("disables changes without the permission [STU-140]", async () => {
    renderApp(`/o/${orgA}/ussd`, { permissions: ["ussd.view"], ussd: { codes: [{ id: "sc1", code: "804" }] } });
    const release = await screen.findByRole("button", { name: "Release" }, slow);
    expect(release.getAttribute("aria-disabled")).toBe("true");
    expect(screen.getByRole("button", { name: "Register short code" }).getAttribute("aria-disabled")).toBe("true");
  });

  // Verifies: STU-140.
  test("lets an installation administrator approve a proven code, and refuse only with a note [STU-140]", async () => {
    const sent: unknown[] = [];
    renderApp("/installation/ussd", {
      installationAdmin: true,
      ussd: { sent, codes: [{ id: "sc1", code: "804", orgId: orgA, state: ShortCodeState.PROVEN }] },
    });
    const refuse = await screen.findByRole("button", { name: "Refuse" }, slow);
    expect(refuse.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(screen.getByRole("button", { name: "Approve" }));
    await screen.findByText("No short code waits for a decision.");
    expect(sent).toEqual([{ decide: "sc1", approve: true, note: "" }]);
  });
});

describe("routes and menu", () => {
  const menu = [
    { appId: "app1", environment: "production", label: "Pay" },
    { appId: "app2", environment: "production", label: "Save" },
  ];
  const state = (extra: object): Upstream => ({
    ussd: { codes: [{ id: "sc1", code: "804" }], routes: { version: 3, menu }, ...extra },
  });

  // Verifies: STU-139.
  test("reorders the menu from the keyboard, previews it and saves the version it read [STU-139]", async () => {
    const sent: unknown[] = [];
    open("/codes/sc1", state({ sent }));
    fireEvent.click(await screen.findByRole("button", { name: "Move entry 2 up" }, slow));
    expect(screen.getByText("1. Save")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByText("Saved.");
    expect(sent).toEqual([{ version: 3, menu: ["app2", "app1"] }]);
  });

  // Verifies: STU-139.
  test("reorders the menu by dragging an entry onto another [STU-139]", async () => {
    open("/codes/sc1", state({}));
    fireEvent.dragStart(await screen.findByRole("button", { name: "Drag to reorder entry 2" }, slow));
    fireEvent.drop(screen.getByRole("listitem", { name: "Entry 1" }));
    await screen.findByText("1. Save");
  });

  // Verifies: STU-140.
  test("says on the entry why the server blocks it [STU-140]", async () => {
    open("/codes/sc1", state({ refuseRoutes: "PLX-3201: menu entry 2 opens an app the organisation does not have" }));
    fireEvent.click(await screen.findByRole("button", { name: "Save" }, slow));
    const entry = screen.getByRole("listitem", { name: "Entry 2" });
    await waitFor(() => expect(within(entry).queryByRole("alert") !== null).toBe(true));
    expect(within(entry).getByRole("alert").textContent).toContain("the organisation does not have");
  });

  // Verifies: STU-140.
  test("offers to reload after someone else changed the routes [STU-140]", async () => {
    open("/codes/sc1", state({ refuseRoutes: "PLX-1030: the routes are at version 4, not 3; read them again" }));
    fireEvent.click(await screen.findByRole("button", { name: "Save" }, slow));
    await screen.findByText("Someone else changed the routes. Reload to see them.");
    expect(screen.getByRole("button", { name: "Reload" })).toBeTruthy();
  });

  test("moving past either end leaves the order", () => {
    expect(moved([1, 2], 0, -1)).toEqual([1, 2]);
    expect(moved([1, 2, 3], 2, 0)).toEqual([3, 1, 2]);
  });
});

describe("connections", () => {
  // Verifies: STU-141.
  test("creates a connection from a profile and keeps the secret out of the page [STU-141]", async () => {
    const sent: unknown[] = [];
    open("/connections", { permissions: ["ussd.view", "ussd.adapters.manage"], ussd: { sent } });
    await screen.findByText("No connection is configured yet.", {}, slow);
    type("Connection name", "Primary");
    type("Endpoint", "https://gw.example");
    fireEvent.change(screen.getByLabelText("Password"), { target: { value: "s3cret" } });
    fireEvent.click(screen.getByRole("button", { name: "Create connection" }));
    await screen.findByText("/ussd/in/abc123");
    expect(sent).toEqual([
      { create: "Primary", values: { url: "https://gw.example" }, secrets: { password: "s3cret" } },
    ]);
    expect((screen.getByLabelText("Password") as HTMLInputElement).value).toBe("");
  });

  // Verifies: STU-141.
  test("keeps a stored secret on edit and says the change waits for approval [STU-141]", async () => {
    const sent: unknown[] = [];
    open("/connections", {
      permissions: ["ussd.view", "ussd.adapters.manage"],
      ussd: { sent, pendingApproval: "apr1", connections: [{ id: "a1", name: "Primary", secretsSet: ["password"] }] },
    });
    fireEvent.click(await screen.findByRole("button", { name: "Edit" }, slow));
    screen.getByText("Set. Type a new value to replace it.");
    type("Endpoint", "https://other.example");
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByText("Waiting for approval");
    expect(sent).toEqual([{ update: "Primary", secrets: {}, version: 1 }]);
  });

  // Verifies: STU-145, USSD-037.
  test("warns about an endpoint outside the residency region without blocking [STU-145]", async () => {
    open("/connections", {
      permissions: ["ussd.view", "ussd.adapters.manage"],
      ussd: { connections: [{ id: "a1", name: "Primary", outside: true, problem: "no route" }] },
    });
    expect((await screen.findByRole("note", {}, slow)).textContent).toContain("PLX-6312");
    screen.getByText("Not ready: no route");
    expect(screen.getByRole("button", { name: "Edit" }).getAttribute("aria-disabled")).not.toBe("true");
  });
});

describe("server runtimes", () => {
  const admin = { permissions: ["ussd.runtimes.manage"], installationAdmin: true };

  // Verifies: STU-144.
  test("enrols a runtime from the printed request for the chosen apps [STU-144]", async () => {
    const sent: unknown[] = [];
    open("/runtimes", { ...admin, ussd: { sent } });
    await screen.findByText("No runtime is enrolled yet.", {}, slow);
    type("Enrolment request printed by the ussd role", "plux-enrol:abc");
    type("Name (lower-case letters, digits, hyphens)", "ussd-1");
    fireEvent.click(screen.getByRole("checkbox", { name: "Shop" }));
    fireEvent.click(screen.getByRole("button", { name: "Enrol runtime" }));
    await waitFor(() => expect(sent).toEqual([{ enrol: "ussd-1", request: "plux-enrol:abc", apps: ["app1"] }]));
  });

  // Verifies: STU-144.
  test("names the effect before a runtime is revoked [STU-144]", async () => {
    const sent: unknown[] = [];
    open("/runtimes", { ...admin, ussd: { sent, runtimes: [{ id: "r1", name: "ussd-1" }] } });
    fireEvent.click(await screen.findByRole("button", { name: "Details" }, slow));
    type("Reason for revoking", "key lost");
    fireEvent.click(screen.getByRole("button", { name: "Revoke runtime" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Revoke ussd-1?" });
    expect(dialog.textContent).toContain("stops serving its apps at once");
    fireEvent.click(within(dialog).getByRole("button", { name: "Revoke runtime" }));
    await waitFor(() => expect(sent).toEqual([{ revoke: "r1", reason: "key lost" }]));
  });

  // Verifies: STU-144.
  test("is refused to someone who does not administer the installation [STU-144]", async () => {
    open("/runtimes", { permissions: ["ussd.runtimes.manage"] });
    await screen.findByText("You do not have access", {}, slow);
  });
});

describe("exceptions", () => {
  const perms = ["ussd.view", "ussd.exceptions.request"];

  // Verifies: STU-142.
  test("requests an exception with its factors and end date behind its own warning [STU-142]", async () => {
    const sent: unknown[] = [];
    open("/exceptions", { permissions: perms, ussd: { sent } });
    await screen.findByText("No exception has been requested for this app and environment.", {}, slow);
    expect(screen.getByText("An exception lowers the security profile")).toBeTruthy();
    const submit = screen.getByRole("button", { name: "Request exception" });
    expect(submit.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(screen.getByRole("checkbox", { name: "PIN verified by the institution" }));
    type("Reason", "Balance on feature phones");
    fireEvent.change(screen.getByLabelText("End date"), { target: { value: "2027-03-01" } });
    fireEvent.click(submit);
    await screen.findByText("Open the approval request");
    expect(sent).toEqual([
      {
        request: "app1",
        environment: "production",
        factors: ["pin"],
        guards: [],
        unknown: false,
        reason: "Balance on feature phones",
        ends: "2027-03-01T23:59:59.000Z",
      },
    ]);
  });

  // Verifies: STU-142.
  test("shows state and approval, and revokes only with a reason [STU-142]", async () => {
    const sent: unknown[] = [];
    const exceptions = [{ id: "x1", state: "active", factors: ["sim"], approval: "apr1" }];
    open("/exceptions", { permissions: perms, ussd: { sent, exceptions } });
    await screen.findByText("In force", {}, slow);
    expect(screen.getByRole("link", { name: "Open the approval request" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Revoke" }));
    const confirm = screen.getByRole("button", { name: "Revoke exception" });
    expect(confirm.getAttribute("aria-disabled")).toBe("true");
    type("Why it is revoked", "no longer needed");
    fireEvent.click(confirm);
    await waitFor(() => expect(sent).toEqual([{ revoke: "x1", reason: "no longer needed" }]));
  });
});

describe("SMS settings", () => {
  // Verifies: CHN-027.
  test("phones send only once somebody allows it, and the switched-off templates stay [CHN-027]", async () => {
    const sent: unknown[] = [];
    open("/settings", {
      permissions: ["ussd.view", "sms.templates.manage"],
      ussd: {
        sent,
        connections: [{ id: "c1", name: "Operator" }],
        sms: { adapterId: "c1", sender: "Bank", disabledTemplates: ["a/b"] },
      },
    });
    const sms = within(await screen.findByRole("region", { name: "SMS" }, slow));
    const phones = await sms.findByRole("checkbox", { name: "Let phones send" }, slow);
    expect(phones.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(phones);
    fireEvent.click(sms.getByRole("button", { name: "Save SMS settings" }));
    await waitFor(() => expect(sent).toEqual([{ sms: "c1", sender: "Bank", phones: true, off: ["a/b"], version: 3 }]));
  });

  test("nobody changes them without the permission [CHN-027]", async () => {
    open("/settings", { permissions: ["ussd.view"], ussd: {} });
    const sms = within(await screen.findByRole("region", { name: "SMS" }, slow));
    const save = await sms.findByRole("button", { name: "Save SMS settings" }, slow);
    expect(save.getAttribute("aria-disabled")).toBe("true");
  });
});

describe("delegates", () => {
  const perms = ["ussd.view", "ussd.manage"];

  // Verifies: STU-147.
  test("keeps the stored key, never shows it and warns about the region [STU-147]", async () => {
    const sent: unknown[] = [];
    open("/delegates", { permissions: perms, ussd: { sent, delegates: [{ purpose: "auth", outside: true }] } });
    const auth = within(await screen.findByRole("region", { name: "Auth delegate" }, slow));
    expect((await auth.findByRole("note")).textContent).toContain("residency");
    expect(auth.getByText("A key is stored and is never shown. Leave empty to keep it.")).toBeTruthy();
    fireEvent.click(auth.getByRole("button", { name: "Save delegate" }));
    await waitFor(() =>
      expect(sent).toEqual([
        { put: "auth", endpoint: "https://bank.example/auth", key: "", enabled: false, version: 4 },
      ]),
    );
    const storage = within(screen.getByRole("region", { name: "Storage delegate" }));
    expect(await storage.findByText("Not configured yet.")).toBeTruthy();
  });

  // Verifies: SEC-163.
  test("a private address is off until chosen, and then warned about [SEC-163]", async () => {
    const sent: unknown[] = [];
    open("/delegates", { permissions: perms, ussd: { sent, delegates: [{ purpose: "auth" }] } });
    const auth = within(await screen.findByRole("region", { name: "Auth delegate" }, slow));
    const box = await auth.findByRole("checkbox", { name: "Allow private and loopback addresses" });
    expect(box.getAttribute("aria-checked")).toBe("false");
    expect(auth.queryByRole("alert")).toBeNull();
    fireEvent.click(box);
    expect(auth.getByRole("alert").textContent).toContain("Unsafe");
    fireEvent.click(auth.getByRole("button", { name: "Save delegate" }));
    await waitFor(() => expect(sent).toMatchObject([{ put: "auth", private: true }]));
  });

  // Verifies: STU-147.
  test("adds a key and tests without a PIN, clearing the number [STU-147]", async () => {
    const sent: unknown[] = [];
    open("/delegates", { permissions: perms, ussd: { sent, delegates: [{ purpose: "auth" }] } });
    const auth = within(await screen.findByRole("region", { name: "Auth delegate" }, slow));
    fireEvent.change(await auth.findByRole("textbox", { name: "Key name" }), { target: { value: "k1" } });
    type("Public key (base64 of the uncompressed P-256 point)", "BAEC");
    fireEvent.click(auth.getByRole("button", { name: "Add key" }));
    await waitFor(() => expect(sent).toEqual([{ key: "k1", use: "pin", bytes: [4, 1, 2] }]));
    expect(auth.getByText(/without a real PIN/)).toBeTruthy();
    const number = auth.getByLabelText("Phone number to test with") as HTMLInputElement;
    fireEvent.change(number, { target: { value: "+251900000000" } });
    fireEvent.click(auth.getByRole("button", { name: "Run test" }));
    await auth.findByText("The delegate failed the test.");
    expect(sent.at(-1)).toEqual({ test: "+251900000000" });
    expect(auth.getByText(/bad reply/)).toBeTruthy();
    expect(number.value).toBe("");
  });
});

describe("text sessions", () => {
  // Verifies: STU-150.
  test("shows metered usage and the live events, each once [STU-150]", async () => {
    const usage = [{ day: "2026-12-20", sessions: 42 }];
    const funnels = [{ id: "f1", name: "Pay", steps: ["menu", "confirm"], counts: [10, 4] }];
    const perms = ["ussd.view", "ussd.debug", "analytics.read"];
    open("/sessions", { permissions: perms, analytics: { funnels }, ussd: { usage, events: ["menu shown"] } });
    await screen.findByText("42", {}, slow);
    await screen.findByText("menu shown");
    // A second poll asks after what it has, so nothing is repeated.
    await new Promise((done) => setTimeout(done, 2300));
    expect(screen.getAllByText("menu shown")).toHaveLength(1);
    expect(await screen.findByText("confirm", {}, slow)).toBeTruthy();
    expect(screen.getByText("40%")).toBeTruthy();
  });

  // Verifies: STU-150.
  test("allows a test number for hours, forgets it and removes one [STU-150]", async () => {
    const sent: unknown[] = [];
    const testNumbers = [{ id: "n1", label: "QA phone" }];
    open("/sessions", { permissions: ["ussd.view", "ussd.debug"], ussd: { sent, testNumbers } });
    fireEvent.click(await screen.findByRole("button", { name: "Remove" }, slow));
    const number = screen.getByLabelText("Phone number") as HTMLInputElement;
    fireEvent.change(number, { target: { value: "+251900000000" } });
    type("Label for the number", "QA");
    fireEvent.click(screen.getByRole("button", { name: "Allow number" }));
    await waitFor(() => expect(number.value).toBe(""));
    expect(sent).toEqual([{ remove: "n1" }, { allow: "+251900000000", label: "QA", ttl: 86_400 }]);
  });
});

describe("push", () => {
  // Verifies: STU-143.
  test("switches each use on its own, shows the rules and waits for approval [STU-143]", async () => {
    const sent: unknown[] = [];
    open("/push", { permissions: ["ussd.view", "ussd.push.manage"], ussd: { sent, pushApproval: "apr9" } });
    const prompt = await screen.findByRole("checkbox", { name: "Prompts started by the app's server" }, slow);
    expect(screen.getByText(/at most \d+ pushes a day/)).toBeTruthy();
    expect(screen.getByText("A push goes only to a person who has agreed to pushes.")).toBeTruthy();
    fireEvent.click(prompt);
    fireEvent.click(screen.getByRole("button", { name: "Save" }));
    await screen.findByText("Open the approval request");
    expect(sent).toEqual([{ version: 2, uses: [false, true, false], name: "Shop", start: "21:00" }]);
  });
});

describe("removing", () => {
  const perms = ["ussd.view", "ussd.manage"];

  // Verifies: STU-147.
  test("retires a key only after confirming [STU-147]", async () => {
    const sent: unknown[] = [];
    open("/delegates", { permissions: perms, ussd: { sent, delegates: [{ purpose: "auth", keys: ["k1"] }] } });
    fireEvent.click(await screen.findByRole("button", { name: "Retire" }, slow));
    const dialog = await screen.findByRole("alertdialog", { name: "Retire key k1?" });
    expect(sent).toEqual([]);
    fireEvent.click(within(dialog).getByRole("button", { name: "Retire" }));
    await waitFor(() => expect(sent).toEqual([{ retire: "k1" }]));
  });

  // Verifies: STU-147.
  test("removes a delegate only after confirming, at the version read [STU-147]", async () => {
    const sent: unknown[] = [];
    open("/delegates", { permissions: perms, ussd: { sent, delegates: [{ purpose: "storage" }] } });
    fireEvent.click(await screen.findByRole("button", { name: "Remove delegate" }, slow));
    const dialog = await screen.findByRole("alertdialog", { name: "Remove delegate" });
    expect(sent).toEqual([]);
    fireEvent.click(within(dialog).getByRole("button", { name: "Delete" }));
    await waitFor(() => expect(sent).toEqual([{ delete: "storage", version: 4 }]));
  });
});

describe("refused and failed reads", () => {
  const pages = [
    ["/exceptions", "listUssdExceptions", "No exception has been requested for this app and environment.", "STU-142"],
    ["/delegates", "getUssdDelegate", "Not configured yet.", "STU-147"],
    ["/user-data", "listDocuments", "Switching moves no data", "STU-146"],
    ["/sessions", "getUssdUsage", "Nothing was metered in this period.", "STU-150"],
    ["/push", "getUssdPushSettings", "Rules in force", "STU-143"],
  ] as const;
  const permissions = ["ussd.view", "ussd.debug", "app.read", "analytics.read"];
  const appDocuments = [{ kind: "app", path: "app.json", json: { key: "shop", channels: { ussd: {} } } }];

  for (const [path, method, content, id] of pages) {
    test(`${path} says that permission is missing [${id}]`, async () => {
      const fail = { [method]: { code: Code.PermissionDenied, times: 99 } };
      open(path, { permissions, appDocuments, ussd: { fail } });
      await screen.findAllByText("You don't have access", {}, slow);
      expect(screen.queryByText(content) === null).toBe(true);
    });

    test(`${path} loads after a failure once tried again [${id}]`, async () => {
      // Two delegates are read at once, so both fail once.
      const fail = { [method]: { code: Code.Internal, times: method === "getUssdDelegate" ? 2 : 1 } };
      open(path, { permissions, appDocuments, ussd: { fail } });
      const [again] = await screen.findAllByRole("button", { name: "Try again" }, slow);
      fireEvent.click(again as HTMLElement);
      expect((await screen.findAllByText(content, {}, slow)).length).toBeGreaterThan(0);
    });
  }

  // Verifies: STU-150.
  test("says why the live events stopped and starts them again [STU-150]", async () => {
    const fail = { readUssdDebugEvents: { code: Code.Internal, times: 1 } };
    open("/sessions", { permissions, ussd: { fail, events: ["menu shown"] } });
    await screen.findByText("The events stopped.", {}, slow);
    fireEvent.click(screen.getByRole("button", { name: "Reload" }));
    await screen.findByText("menu shown", {}, slow);
  });
});
