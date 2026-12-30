// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";
import { orgA } from "../apps/web/src/test-upstream.ts";
import { widgets } from "../packages/schema/src/index.ts";
import { mockUpstream } from "./upstream.ts";

const axeTags = ["wcag2a", "wcag2aa", "wcag21aa"];
const app = `/o/${orgA}/apps/app1`;

async function accessible(p: Page): Promise<void> {
  // Entrances fade in from transparent and axe measures colours as drawn: check the page as it stays.
  await p.waitForFunction(() =>
    document
      .getAnimations()
      .every((a) => a.playState !== "running" || a.effect?.getComputedTiming().endTime === Number.POSITIVE_INFINITY),
  );
  expect((await new AxeBuilder({ page: p }).withTags(axeTags).analyze()).violations).toEqual([]);
}

/** The starter app on USSD, with a widget USSD cannot show on its entry page. */
function blockedProject() {
  const root = join(import.meta.dirname, "../../schema/testdata/documents/starter");
  const docs = readdirSync(root, { recursive: true, encoding: "utf8" })
    .filter((path) => path.endsWith(".json"))
    .map((path) => {
      const json = JSON.parse(readFileSync(join(root, path), "utf8"));
      return { kind: String(json.kind), path, json };
    });
  const appDocuments = docs.filter((d) => !d.path.startsWith("plugins/"));
  const own = docs.filter((d) => d.path.startsWith("plugins/welcome/"));
  const plugin = own.find((d) => d.kind === "plugin");
  const entry = own.find((d) => d.json.id === plugin?.json.entryPage);
  const manifest = appDocuments.find((d) => d.kind === "app");
  const blocked = widgets.find((w) => w.channels["ussd"]?.class === "blocked" && w.props.every((x) => !x.required));
  if (plugin === undefined || entry === undefined || manifest === undefined || blocked === undefined) {
    throw new Error("the starter project or the widget registry changed");
  }
  plugin.json.channels = { ussd: { enabled: true } };
  manifest.json.channels = { ussd: {} };
  const id = (n: number) => `01920000-0000-7000-8000-${String(n).padStart(12, "0")}`;
  entry.json.root = { id: id(1), type: "Column", children: [entry.json.root, { id: id(2), type: blocked.type }] };
  return { appDocuments, own, id: String(plugin.json.id), widget: blocked.type };
}

/** The simulator beside the canvas plays a session from the dial to its end (USSD-003, STU-135). */
async function simulate(p: Page): Promise<void> {
  const sent: unknown[] = [];
  await mockUpstream(p, {
    permissions: ["plugin.read", "plugin.edit", "ussd.view", "ussd.simulate"],
    summaries: [{ id: "pl", key: "pl", name: "Wallet" }],
    documents: [
      {
        kind: "plugin",
        path: "plugins/pl/plugin.json",
        json: { kind: "plugin", id: "pl", key: "pl", name: "pl", pages: ["home"], entryPage: "home" },
      },
      {
        kind: "page",
        path: "plugins/pl/pages/home.page.json",
        json: {
          id: "home",
          key: "home",
          route: "home",
          title: "home",
          kind: "page",
          pageKind: "screen",
          root: { id: "home-root", type: "Column", children: [] },
        },
      },
    ],
    ussd: {
      sent,
      screens: [{ text: "Abay Bank\n1. My money" }, { text: "You have Birr 100", end: true }],
    },
  });
  await p.goto(`${app}/plugins/pl`);
  const opener = p.getByRole("toolbar", { name: "Canvas actions" }).getByRole("button", { name: "USSD simulator" });
  await expect(opener).toBeEnabled({ timeout: 30_000 });
  await opener.click();
  const panel = p.getByRole("region", { name: "USSD simulator" });
  const phone = panel.getByRole("region", { name: "Phone screen" });
  await panel.getByRole("button", { name: "Dial" }).click();
  await expect(phone).toContainText("1. My money");
  await accessible(p);
  await panel.getByRole("textbox", { name: "Reply" }).fill("1");
  await panel.getByRole("button", { name: "Send" }).click();
  await expect(phone).toContainText("You have Birr 100");
  await expect(phone).toContainText("The session ended.");
  await expect(panel.getByRole("button", { name: "Send" })).toBeDisabled();
  expect(sent).toHaveLength(1);
  await accessible(p);
}

/** The Problems tab lists the blocked element of an enabled channel and one click removes the entry (STU-136). */
async function fixBlocked(p: Page): Promise<void> {
  const project = blockedProject();
  await mockUpstream(p, {
    permissions: ["plugin.read", "plugin.edit"],
    summaries: [{ id: project.id, key: "welcome", name: "Welcome" }],
    appDocuments: project.appDocuments,
    // Not `pluginDocuments`: the fake applies an edit only to what `documents` or `appDocuments` hold.
    documents: project.own,
  });
  await p.goto(`${app}/plugins/${project.id}`);
  await expect(p.getByRole("application")).toBeVisible({ timeout: 30_000 });
  await p.getByRole("button", { name: "Problems", exact: true }).click();
  // The starter's host app actions are blocked too: the widget's own entry is the one that names it.
  const entries = p.getByRole("listitem").filter({ hasText: "PLX-2400" });
  const finding = entries.filter({ hasText: `${project.widget} is not available on USSD` });
  // The validator is the whole Go compiler in WebAssembly: its first run takes a while.
  await expect(finding).toHaveCount(1, { timeout: 60_000 });
  const before = await entries.count();
  await accessible(p);
  await finding.getByRole("button", { name: "Hide on USSD" }).click();
  await expect(finding).toHaveCount(0, { timeout: 30_000 });
  await expect(entries).toHaveCount(before - 1);
  await accessible(p);
  // Blocked again while the page is edited: the list says so without the project being opened again.
  await p.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(finding).toHaveCount(1, { timeout: 30_000 });
  await expect(entries).toHaveCount(before);
}

/** An exception asks for a step-up, then waits for its approval behind its own warning (STU-142). */
async function requestException(p: Page): Promise<void> {
  const sent: unknown[] = [];
  const stepUps: string[] = [];
  await mockUpstream(p, {
    permissions: ["ussd.view", "ussd.exceptions.request"],
    security: { stepUps },
    ussd: { sent },
  });
  // The server wants a recent step-up for the first try (SEC-103); the fake of the other calls answers the second.
  let refused = false;
  await p.route("**/api/plux.v1.UssdIdentityService/RequestUssdException", (route) => {
    if (refused) {
      return route.fallback();
    }
    refused = true;
    return route.fulfill({
      status: 403,
      contentType: "application/json",
      body: JSON.stringify({ code: "permission_denied", message: "PLX-6200: a security key is needed" }),
    });
  });
  // No authenticator answers for an IP address: the browser's answer is stood in for, the rest of the ceremony is real.
  await p.addInitScript(() => {
    const bytes = () => new Uint8Array([1]).buffer;
    const response = Object.create(AuthenticatorAssertionResponse.prototype, {
      clientDataJSON: { get: bytes },
      authenticatorData: { get: bytes },
      signature: { get: bytes },
    });
    const credential = Object.create(PublicKeyCredential.prototype, {
      rawId: { get: bytes },
      response: { get: () => response },
    });
    navigator.credentials.get = () => Promise.resolve(credential);
  });
  await p.goto(`/o/${orgA}/ussd/exceptions`);
  await expect(p.getByText("An exception lowers the security profile")).toBeVisible({ timeout: 30_000 });
  await p.getByRole("checkbox", { name: "PIN verified by the institution" }).click();
  await p.getByRole("textbox", { name: "Reason" }).fill("Balance on feature phones");
  await p.getByLabel("End date").fill("2027-03-01");
  await accessible(p);
  await p.getByRole("button", { name: "Request exception" }).click();
  const dialog = p.getByRole("dialog", { name: "Confirm it is you" });
  await expect(dialog).toBeVisible();
  await accessible(p);
  await dialog.getByRole("button", { name: "Use security key or passkey" }).click();
  await expect(p.getByText("Waiting for approval")).toBeVisible();
  await expect(p.getByRole("link", { name: "Open the approval request" })).toBeVisible();
  await expect(p.getByText("An exception lowers the security profile")).toBeVisible();
  expect(stepUps).toEqual(["begin", "complete:su-1"]);
  expect(sent).toHaveLength(1);
  await accessible(p);
}

test.describe.configure({ timeout: 120_000 });

for (const colorScheme of ["light", "dark"] as const) {
  test.describe(`USSD flows in ${colorScheme}`, () => {
    test.use({ colorScheme, viewport: { width: 1280, height: 800 } });
    test("the simulator plays beside the canvas [USSD-003 STU-135]", ({ page }) => simulate(page));
    test("a one-click fix removes a blocked element [STU-136]", ({ page }) => fixBlocked(page));
    test("an exception waits for approval after a step-up [STU-142]", ({ page }) => requestException(page));
  });
}
