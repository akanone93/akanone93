// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** What the AI pages of the administration work out from the server's answers (AI-001, AI-040, AI-041). */

import {
  type AiModel,
  AiModelTest,
  type AiProvider,
  AiProviders,
  AiTask,
  type AiTaskModel,
  type AiUsage,
  type AiUsageRow,
} from "@plux/api";

/** The tasks a model can be chosen for; the last stands for every task without a choice of its own. */
export const aiTasks = [
  AiTask.PAGE,
  AiTask.PLUGIN,
  AiTask.EDIT,
  AiTask.GRAPH,
  AiTask.MOCK,
  AiTask.UNSPECIFIED,
] as const;

export const isReady = (model: AiModel): boolean => model.test === AiModelTest.PASSED;

/** Whether some model's test has not ended, so that the list is read again. */
export function isTesting(providers: readonly AiProvider[] | undefined): boolean {
  return providers?.some((p) => p.models.some((m) => m.test === AiModelTest.TESTING)) ?? false;
}

/** What keeps everybody from using AI: the first thing to put right. */
export type Missing = "installation" | "model" | "policy" | "local" | "choice";

/**
 * The first of the switches that is still off, in the order in which they are worked through; undefined when AI can
 * be used, or when the list of providers is not known.
 */
export function missingFor(
  policy: { readonly enabled: boolean; readonly providers: AiProviders },
  setup: { readonly providers: readonly AiProvider[]; readonly tasks: readonly AiTaskModel[] } | undefined,
): Missing | undefined {
  if (!policy.enabled) {
    return "installation";
  }
  const ready = setup?.providers.filter((p) => p.enabled && p.models.some(isReady));
  if (ready?.length === 0) {
    return "model";
  }
  if (policy.providers !== AiProviders.LOCAL && policy.providers !== AiProviders.ANY) {
    return "policy";
  }
  if (policy.providers === AiProviders.LOCAL && ready?.some((p) => p.local) === false) {
    return "local";
  }
  return setup?.tasks.length === 0 ? "choice" : undefined;
}

/** A model that can be chosen for a task. */
export interface ModelOption {
  readonly id: string;
  readonly name: string;
  readonly provider: string;
  /** Whether a request can go to it: its test passed and its provider is switched on. */
  readonly ready: boolean;
}

export function modelOptions(providers: readonly AiProvider[]): readonly ModelOption[] {
  return providers.flatMap((p) =>
    p.models.map((m) => ({ id: m.id, name: m.name, provider: p.name, ready: p.enabled && isReady(m) })),
  );
}

/**
 * The choice of a scope for a task, and the one that holds without it: the scope's for every task, then the
 * installation's two, as the server resolves them.
 */
export function choiceFor(
  tasks: readonly AiTaskModel[],
  task: AiTask,
  installation: boolean,
): { readonly own: AiTaskModel | undefined; readonly otherwise: AiTaskModel | undefined } {
  const of = (t: AiTask, i: boolean) => tasks.find((c) => c.task === t && c.installation === i);
  const rest = [
    ...(task === AiTask.UNSPECIFIED ? [] : [of(AiTask.UNSPECIFIED, installation)]),
    ...(installation ? [] : [of(task, true), of(AiTask.UNSPECIFIED, true)]),
  ];
  return { own: of(task, installation), otherwise: rest.find((c) => c !== undefined) };
}

/** The host of an address, or empty for a text that is none. */
export function hostOf(url: string): string {
  return URL.canParse(url) ? new URL(url).host : "";
}

/** The tokens typed for a context window: 0 when it is left out, undefined when the text is no such number. */
export function tokensOf(text: string): number | undefined {
  const digits = text.replace(/[\s.,_]/g, "");
  return /^\d{0,9}$/.test(digits) ? Number(digits) : undefined;
}

/** The time a report of use covers, as days in UTC, in which the server counts. */
export type UsagePeriod = "month" | "last" | "quarter";

const day = (year: number, month: number, date: number) =>
  new Date(Date.UTC(year, month, date)).toISOString().slice(0, 10);

export function periodDays(period: UsagePeriod, now: Date): { readonly from: string; readonly to: string } {
  const [year, month, date] = [now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate()];
  switch (period) {
    case "month":
      return { from: day(year, month, 1), to: day(year, month, date) };
    case "last":
      return { from: day(year, month - 1, 1), to: day(year, month, 0) };
    case "quarter":
      return { from: day(year, month, date - 89), to: day(year, month, date) };
  }
}

export type UsageGroup = "person" | "model" | "task";

export interface Counts {
  readonly requests: bigint;
  readonly calls: bigint;
  readonly input: bigint;
  readonly output: bigint;
}

export interface UsageLine extends Counts {
  readonly key: string;
  /** The first use of the group, which names it. */
  readonly row: AiUsageRow;
}

const none: Counts = { requests: 0n, calls: 0n, input: 0n, output: 0n };

function plus(a: Counts, b: Counts): Counts {
  return {
    requests: a.requests + b.requests,
    calls: a.calls + b.calls,
    input: a.input + b.input,
    output: a.output + b.output,
  };
}

export function countsOf(usage: AiUsage | undefined): Counts {
  return usage === undefined
    ? none
    : { requests: usage.requests, calls: usage.calls, input: usage.inputTokens, output: usage.outputTokens };
}

const keys: Readonly<Record<UsageGroup, (row: AiUsageRow) => string>> = {
  person: (r) => r.actor?.id ?? "",
  model: (r) => `${r.provider}/${r.model}`,
  task: (r) => String(r.task),
};

/**
 * The use in one line per person, model or task, the most tokens first, and what the total counts beyond the rows:
 * the server names the largest uses only.
 */
export function usageBy(
  rows: readonly AiUsageRow[],
  total: Counts,
  group: UsageGroup,
): { readonly lines: readonly UsageLine[]; readonly rest: Counts | undefined } {
  const lines = new Map<string, UsageLine>();
  let named = none;
  for (const row of rows) {
    const key = keys[group](row);
    const [line, counts] = [lines.get(key), countsOf(row.usage)];
    lines.set(key, { key, row: line?.row ?? row, ...plus(line ?? none, counts) });
    named = plus(named, counts);
  }
  const tokens = (l: UsageLine) => l.input + l.output;
  const sorted = [...lines.values()].sort((a, b) => (tokens(a) === tokens(b) ? 0 : tokens(a) < tokens(b) ? 1 : -1));
  const rest = {
    requests: total.requests - named.requests,
    calls: total.calls - named.calls,
    input: total.input - named.input,
    output: total.output - named.output,
  };
  return { lines: sorted, rest: rest.calls > 0n || rest.requests > 0n ? rest : undefined };
}
