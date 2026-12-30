// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { create, type MessageInitShape } from "@bufbuild/protobuf";
import {
  AiModelTest,
  AiProviderSchema,
  AiProviders,
  AiTask,
  AiTaskModelSchema,
  type AiUsageRow,
  AiUsageRowSchema,
} from "@plux/api";
import { choiceFor, hostOf, isTesting, missingFor, modelOptions, periodDays, tokensOf, usageBy } from "./ai-setup.ts";

const provider = (init: MessageInitShape<typeof AiProviderSchema>) =>
  create(AiProviderSchema, { enabled: true, ...init });
const ready = provider({ id: "p1", name: "Example", models: [{ id: "m1", name: "Large", test: AiModelTest.PASSED }] });
const choice = (task: AiTask, modelId: string, installation = false) =>
  create(AiTaskModelSchema, { task, modelId, installation });
const any = { enabled: true, providers: AiProviders.ANY };

describe("what is missing [AI-001, AI-040]", () => {
  const tasks = [choice(AiTask.UNSPECIFIED, "m1")];

  test("the operator's switch comes first, whatever else is set up", () => {
    expect(missingFor({ ...any, enabled: false }, undefined)).toBe("installation");
    expect(missingFor({ ...any, enabled: false }, { providers: [ready], tasks })).toBe("installation");
  });

  test("a model counts only when its test passed and its provider is in use", () => {
    const untested = provider({ models: [{ id: "m2", test: AiModelTest.FAILED }] });
    expect(missingFor(any, { providers: [], tasks: [] })).toBe("model");
    expect(missingFor(any, { providers: [untested], tasks })).toBe("model");
    expect(missingFor(any, { providers: [provider({ ...ready, enabled: false })], tasks })).toBe("model");
    expect(missingFor(any, { providers: [untested, ready], tasks })).toBeUndefined();
  });

  test("an organisation that never chose has no AI, and local means a model inside the installation", () => {
    const setup = { providers: [ready], tasks };
    expect(missingFor({ enabled: true, providers: AiProviders.UNSPECIFIED }, setup)).toBe("policy");
    expect(missingFor({ enabled: true, providers: AiProviders.OFF }, setup)).toBe("policy");
    const local = { enabled: true, providers: AiProviders.LOCAL };
    expect(missingFor(local, setup)).toBe("local");
    expect(missingFor(local, { ...setup, providers: [ready, provider({ ...ready, local: true })] })).toBeUndefined();
  });

  test("a ready model that no task uses is named, and an unread list is not guessed at", () => {
    expect(missingFor(any, { providers: [ready], tasks: [] })).toBe("choice");
    expect(missingFor(any, undefined)).toBeUndefined();
  });
});

describe("models and tasks [AI-001]", () => {
  test("a model is testing until its test ends", () => {
    expect(isTesting(undefined)).toBe(false);
    expect(isTesting([ready])).toBe(false);
    expect(isTesting([ready, provider({ models: [{ test: AiModelTest.TESTING }] })])).toBe(true);
  });

  test("a model of a provider that is switched off is listed as not ready", () => {
    expect(modelOptions([ready, provider({ ...ready, enabled: false, name: "Other" })])).toEqual([
      { id: "m1", name: "Large", provider: "Example", ready: true },
      { id: "m1", name: "Large", provider: "Other", ready: false },
    ]);
  });

  test("without a choice of its own a task takes the organisation's for everything, then the installation's two", () => {
    const [page, all] = [choice(AiTask.PAGE, "i-page", true), choice(AiTask.UNSPECIFIED, "i-all", true)];
    const mine = choice(AiTask.UNSPECIFIED, "mine");
    expect(choiceFor([page, all, mine], AiTask.PAGE, false)).toEqual({ own: undefined, otherwise: mine });
    expect(choiceFor([page, all], AiTask.PAGE, false).otherwise).toBe(page);
    expect(choiceFor([page, all], AiTask.EDIT, false).otherwise).toBe(all);
    expect(choiceFor([all, mine], AiTask.UNSPECIFIED, false)).toEqual({ own: mine, otherwise: all });
    // The installation's own page knows nothing of an organisation's choices.
    expect(choiceFor([page, all], AiTask.PAGE, true)).toEqual({ own: page, otherwise: all });
    expect(choiceFor([all], AiTask.UNSPECIFIED, true)).toEqual({ own: all, otherwise: undefined });
  });

  test("hosts and token counts are read from what people type", () => {
    expect(hostOf("https://api.example.com:8443/v1")).toBe("api.example.com:8443");
    expect(hostOf("api.example.com")).toBe("");
    expect([tokensOf(""), tokensOf("32000"), tokensOf("32,000"), tokensOf("32.000")]).toEqual([0, 32000, 32000, 32000]);
    expect([tokensOf("32k"), tokensOf("-1"), tokensOf("1234567890")]).toEqual([undefined, undefined, undefined]);
  });
});

describe("use [AI-041]", () => {
  test("a period is days in UTC, over the ends of months and years", () => {
    const now = new Date("2027-01-05T23:30:00Z");
    expect(periodDays("month", now)).toEqual({ from: "2027-01-01", to: "2027-01-05" });
    expect(periodDays("last", now)).toEqual({ from: "2026-12-01", to: "2026-12-31" });
    expect(periodDays("quarter", now)).toEqual({ from: "2026-10-08", to: "2027-01-05" });
  });

  const row = (id: string, task: AiTask, model: string, tokens: bigint): AiUsageRow =>
    create(AiUsageRowSchema, {
      actor: { id, display: id },
      task,
      provider: "Example",
      model,
      usage: { requests: 1n, calls: 2n, inputTokens: tokens, outputTokens: 1n },
    });
  const rows = [
    row("ada", AiTask.PAGE, "large", 100n),
    row("bo", AiTask.PAGE, "large", 500n),
    row("ada", AiTask.EDIT, "small", 50n),
  ];
  const total = { requests: 3n, calls: 6n, input: 650n, output: 3n };
  const sums = (group: "person" | "model" | "task") =>
    usageBy(rows, total, group).lines.map((l) => [l.key, l.requests, l.calls, l.input, l.output]);

  test("the rows add up per person, model and task, the most tokens first", () => {
    expect(sums("person")).toEqual([
      ["bo", 1n, 2n, 500n, 1n],
      ["ada", 2n, 4n, 150n, 2n],
    ]);
    expect(sums("model").map((l) => l[0])).toEqual(["Example/large", "Example/small"]);
    expect(sums("task").map((l) => l[3])).toEqual([600n, 50n]);
    expect(usageBy(rows, total, "person").rest).toBeUndefined();
  });

  test("what the total counts beyond the named rows is not lost", () => {
    const more = { requests: 5n, calls: 10n, input: 700n, output: 5n };
    expect(usageBy(rows, more, "person").rest).toEqual({ requests: 2n, calls: 4n, input: 50n, output: 2n });
  });
});
