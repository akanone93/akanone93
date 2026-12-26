// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";
import { AiTask } from "@plux/api";
import { type AiFixture, type AiOutcome, change } from "../apps/web/src/test-ai.ts";
import { orgA, type UpstreamData } from "../apps/web/src/test-upstream.ts";
import { mockUpstream } from "./upstream.ts";

const axeTags = ["wcag2a", "wcag2aa", "wcag21aa"];
const id = (n: number) => `0190f3a1-7b2c-7000-8000-${n.toString(16).padStart(12, "0")}`;
const FILE = "plugins/pl/pages/home.page.json";
const LOGIN = "plugins/pl/pages/login.page.json";
const PLUGIN = "plugins/pl/plugin.json";

const words = (n: number, data: string) => ({ id: id(n), type: "Text", props: { data, style: "titleLarge" } });
const button = (n: number, label: string) => ({
  id: id(n),
  type: "FilledButton",
  slots: { child: { id: id(n + 1), type: "Text", props: { data: label } } },
});
const screenOf = (n: number, key: string, title: string, children: object[]) => ({
  id: id(n),
  key,
  title,
  route: key,
  kind: "page",
  pageKind: "screen",
  root: {
    id: id(n + 1),
    type: "Scaffold",
    slots: {
      body: { id: id(n + 2), type: "Column", props: { spacing: 16, mainAxisSize: "min" }, children },
    },
  },
});
const home = screenOf(16, "home", "Home", [words(32, "Hello"), button(48, "Continue")]);
const friendlier = (ids: readonly number[]) =>
  screenOf(16, "home", "Home", [
    words(32, ids.includes(1) ? "Welcome back" : "Hello"),
    ...(ids.includes(2) ? [words(33, "Nice to see you")] : []),
    button(48, "Continue"),
  ]);
const login = screenOf(64, "login", "Sign in", [words(80, "Sign in to your account"), button(96, "Sign in")]);
const plugin = (...pages: string[]) => ({ kind: "plugin", id: "pl", key: "pl", name: "pl", pages, entryPage: id(16) });

/** The recorded answer to "Say it friendlier": a new text, a new widget, and a change that needs its own decision. */
const change1: AiFixture = {
  result: {
    summary: "The greeting is warmer, and a second line follows it.",
    changes: [
      change(1, "setValue", {
        target: id(32),
        path: "/props/data",
        file: FILE,
        before: "Hello",
        after: "Welcome back",
      }),
      change(2, "insertNode", { target: id(18), node: id(33), file: FILE, after: words(33, "Nice to see you") }),
      change(3, "unsetValue", {
        target: id(16),
        path: "/screenshotProtection",
        file: FILE,
        before: true,
        security: ["The screen loses its protection against screenshots."],
      }),
    ],
  },
  outcome: (ids): AiOutcome => ({ [FILE]: { before: home, after: friendlier(ids) } }),
};

/** The recorded answer to "A sign-in screen". */
const screen1: AiFixture = {
  result: {
    summary: "A sign-in screen with a title and a button.",
    changes: [change(1, "createDocument", { node: id(64), file: LOGIN, after: login })],
  },
  outcome: (): AiOutcome => ({
    [LOGIN]: { before: null, after: login },
    [PLUGIN]: { before: plugin(id(16)), after: plugin(id(16), id(64)) },
  }),
};

async function open(p: Page, ai: AiFixture, rest: Partial<UpstreamData> = {}): Promise<void> {
  await p.setViewportSize({ width: 1440, height: 900 });
  await mockUpstream(p, {
    permissions: ["plugin.read", "plugin.edit"],
    summaries: [{ id: "pl", key: "pl", name: "Loans" }],
    documents: [
      { kind: "plugin", path: PLUGIN, json: plugin(id(16)) },
      { kind: "page", path: FILE, json: home },
    ],
    ai,
    ...rest,
  });
  await p.goto(`/o/${orgA}/apps/app1/plugins/pl`);
  // The canvas starts its worker, CanvasKit and the fonts first.
  await expect(p.getByRole("application")).toBeAttached({ timeout: 30_000 });
}

const violations = async (p: Page) => (await new AxeBuilder({ page: p }).withTags(axeTags).analyze()).violations;

test("a change is asked for, seen on the canvas, chosen, accepted and undone by keyboard [AI-005] [AI-006]", async ({
  page: p,
}) => {
  test.setTimeout(120_000);
  const ai: AiFixture = { ...change1, started: [], applied: [] };
  await open(p, ai);
  await p.getByRole("application").focus();
  await p.keyboard.press("Control+i");
  await p.getByRole("group", { name: "What to do" }).getByRole("button", { name: "Change" }).click();
  await p.getByRole("textbox", { name: "Describe the change" }).fill("Say it friendlier");
  expect(await violations(p)).toEqual([]);
  await p.keyboard.press("Control+Enter");

  await expect(p.getByText("The greeting is warmer, and a second line follows it.")).toBeVisible();
  await expect(p.getByText("AI preview. Nothing is in the draft yet.")).toBeVisible();
  // The new and the changed widget are marked where they are drawn.
  await expect(p.locator('.pc-outline[data-kind="proposal-added"]')).toHaveCount(1);
  await expect(p.locator('.pc-outline[data-kind="proposal-changed"]')).toHaveCount(1);
  await expect(p.getByRole("checkbox", { name: /Clear screenshotProtection/ })).not.toBeChecked();
  expect(await violations(p)).toEqual([]);

  // Side by side, both versions are drawn.
  await p.getByRole("button", { name: "Side by side" }).click();
  await expect(p.getByRole("img", { name: "Home, Before" })).toBeVisible({ timeout: 30_000 });
  await expect(p.getByRole("img", { name: "Home, After" })).toBeVisible();
  expect(await violations(p)).toEqual([]);
  await p.keyboard.press("Escape");

  await p.getByRole("checkbox", { name: /Add Text/ }).click();
  await expect(p.locator('.pc-outline[data-kind="proposal-added"]')).toHaveCount(0);
  await p.getByRole("checkbox", { name: /Add Text/ }).click();
  await p.getByRole("button", { name: "Accept 2 of 3 changes" }).focus();
  await p.keyboard.press("Enter");
  await expect(p.getByText("2 changes are in the draft. Undo takes them back as one step.")).toBeVisible();
  expect(ai.applied?.map((a) => a.changes)).toEqual([[1, 2]]);
  await expect(p.locator('.pc-outline[data-kind^="proposal"]')).toHaveCount(0);

  await p.getByRole("tab", { name: "Layers" }).click();
  await p.getByRole("button", { name: "Expand all" }).click();
  const added = p.locator(`[role="treeitem"][data-item-id="${id(33)}"]`);
  await expect(added).toBeVisible();
  await p.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(added).toHaveCount(0);
});

test("a new screen from the dialog's AI entry comes into view and joins the plugin [AI-010] [STU-055]", async ({
  page: p,
}) => {
  test.setTimeout(120_000);
  await open(p, screen1);
  await p.getByRole("toolbar", { name: "Canvas actions" }).getByRole("button", { name: "New screen" }).click();
  await p.getByRole("dialog", { name: "New screen" }).getByRole("button", { name: "From an AI prompt" }).click();
  await p.getByRole("textbox", { name: "Describe the screen" }).fill("A sign-in screen");
  await p.getByRole("button", { name: "Create screen" }).click();
  await expect(p.getByRole("button", { name: "Show on the canvas: New screen Sign in" })).toBeVisible();
  await expect(p.getByRole("toolbar", { name: "Screen Sign in" })).toBeVisible();
  await p.getByRole("button", { name: "Accept the change" }).click();
  await expect(p.getByText("One change is in the draft. Undo takes it back.")).toBeVisible();
  await expect(p.getByRole("toolbar", { name: "Screen Sign in" })).toBeVisible();
});

test("a plugin's screens are made with one request, seen together and accepted together [AI-010]", async ({
  page: p,
}) => {
  test.setTimeout(120_000);
  const empty = {
    ...screenOf(16, "home", "Home", []),
    root: { id: id(17), type: "Scaffold" },
  };
  const ai: AiFixture = {
    started: [],
    applied: [],
    result: {
      summary: "The start screen leads to a sign-in screen.",
      changes: [
        change(1, "replaceNode", { target: id(17), file: FILE, before: empty.root, after: home.root }),
        change(2, "createDocument", { node: id(64), file: LOGIN, after: login }),
      ],
    },
    outcome: (): AiOutcome => ({
      [FILE]: { before: empty, after: home },
      [LOGIN]: { before: null, after: login },
      [PLUGIN]: { before: plugin(id(16)), after: plugin(id(16), id(64)) },
    }),
  };
  await open(p, ai, {
    documents: [
      { kind: "plugin", path: PLUGIN, json: plugin(id(16)) },
      { kind: "page", path: FILE, json: empty },
    ],
  });
  await p.getByRole("application").focus();
  await p.keyboard.press("Control+i");
  await p.getByRole("group", { name: "What to do" }).getByRole("button", { name: "Several screens" }).click();
  await p.getByRole("textbox", { name: "Describe the screens" }).fill("A start screen that leads to signing in");
  // Five kinds of request wrap in the narrow pane; none is cut off.
  const pane = p.locator(".ai-pane");
  expect(await pane.evaluate((e) => e.scrollWidth <= e.clientWidth)).toBe(true);
  expect(await violations(p)).toEqual([]);
  await p.getByRole("button", { name: "Create screens" }).click();
  await expect(p.getByRole("toolbar", { name: "Screen Sign in" })).toBeVisible();
  await expect(p.getByText("The start screen leads to a sign-in screen.")).toBeVisible();
  await p.getByRole("button", { name: "Accept all 2 changes" }).click();
  await expect(p.getByText("2 changes are in the draft. Undo takes them back as one step.")).toBeVisible();
  expect(ai.started?.map((r) => [r.task, r.document])).toEqual([[AiTask.PLUGIN, ""]]);
  expect(ai.applied?.map((a) => a.changes)).toEqual([[1, 2]]);
});

test.describe("in Arabic, dark", () => {
  test.use({ locale: "ar", colorScheme: "dark" });

  test("the pane, the marks and the comparison pass axe from right to left [AI-005] [STU-012]", async ({ page: p }) => {
    test.setTimeout(120_000);
    await open(p, change1);
    await p.getByRole("application").focus();
    await p.keyboard.press("Control+i");
    const pane = p.locator(".ai-pane");
    await pane.getByRole("group").getByRole("button", { name: "تعديل" }).click();
    await pane.getByRole("textbox").fill("اجعلها ألطف");
    await p.keyboard.press("Control+Enter");
    await expect(pane.getByRole("checkbox")).toHaveCount(3);
    await expect(p.locator('.pc-outline[data-kind="proposal-added"]')).toHaveCount(1);
    expect(await violations(p)).toEqual([]);
    await pane.getByRole("button", { name: "جنبًا إلى جنب" }).click();
    await expect(p.getByRole("dialog").getByRole("img")).toHaveCount(2, { timeout: 30_000 });
    expect(await violations(p)).toEqual([]);
  });
});

test("an administrator connects a model, allows AI and sees who used it [AI-001 AI-040 AI-041]", async ({
  page: p,
}) => {
  await mockUpstream(p, {
    permissions: ["organization.manage", "ai.manage"],
    ai: {
      usage: {
        rows: [
          {
            actor: { id: "u1", display: "Ada" },
            task: AiTask.PAGE,
            provider: "Example AI",
            model: "Large",
            usage: { requests: 3n, calls: 7n, inputTokens: 9000n, outputTokens: 800n },
          },
        ],
        total: { requests: 3n, calls: 7n, inputTokens: 9000n, outputTokens: 800n },
      },
    },
  });
  await p.goto(`/o/${orgA}/admin`);
  await p.getByRole("link", { name: "AI", exact: true }).click();
  await expect(p.getByText("AI cannot be used yet")).toBeVisible();

  await p.getByRole("button", { name: "Add provider" }).click();
  const dialog = p.getByRole("dialog");
  await dialog.getByLabel("Name", { exact: true }).fill("Example AI");
  await dialog.getByLabel("Address of the API").fill("https://api.example.com/v1");
  await dialog.getByLabel("API key").fill("secret-token-1234");
  expect(await violations(p)).toEqual([]);
  await p.keyboard.press("Enter");
  await expect(p.getByText("Key …1234")).toBeVisible();
  await expect(dialog).toHaveCount(0);

  await p.getByRole("button", { name: "Add model to Example AI" }).click();
  await dialog.getByLabel("Model", { exact: true }).fill("example-large");
  await dialog.getByLabel("Name shown to people").fill("Large");
  expect(await violations(p)).toEqual([]);
  await p.keyboard.press("Enter");
  const models = p.getByRole("list", { name: "Models of Example AI" });
  await expect(models.getByText("Ready")).toBeVisible({ timeout: 15_000 });

  await p.getByRole("radio", { name: "Any provider" }).click();
  await p.getByRole("button", { name: "Save" }).click();
  await expect(p.getByText("AI can be used")).toBeVisible();
  await expect(p.getByRole("combobox", { name: "Model for: Everything else" })).toHaveText("Large at Example AI");
  await expect(p.getByRole("table", { name: "Use" }).getByRole("cell", { name: "Ada" })).toBeVisible();
  expect(await violations(p)).toEqual([]);
});
