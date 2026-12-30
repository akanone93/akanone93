// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, mock, test } from "bun:test";
import type { Problem } from "@plux/validator";
import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { CHANNEL_CHECK_DELAY_MS, type ChannelCheck, channelCheckOf, type PageDoc } from "./use-channel-check.ts";
import { usePageChecks } from "./use-page-checks.ts";
import type { Validation } from "./use-validation.ts";

afterEach(cleanup);

const HOME = "plugins/shop/pages/home.page.json";
const OTHER = "plugins/shop/pages/other.page.json";
const GRAPH = "plugins/shop/actions/pay.graph.json";

const problem = (file: string, path: string, code = "PLX-2400"): Problem => ({
  code,
  severity: "error",
  file,
  path,
  message: code,
});
const page = (path: string, ...children: object[]): PageDoc => ({ path, kind: "page", parsed: { root: { children } } });
const file = (path: string, value: unknown) => ({ path, data: JSON.stringify(value) });
const scanner = { type: "BarcodeScanner" };
const hidden = { type: "BarcodeScanner", channels: { ussd: { hide: true } } };

/** The project as loaded: two empty pages, the app and the plugin on USSD. */
const project = (ussd: object | undefined) => [
  file("app.json", ussd === undefined ? {} : { channels: { ussd: {} } }),
  file("plugins/shop/plugin.json", ussd === undefined ? {} : { channels: { ussd } }),
  file(HOME, page(HOME).parsed),
  file(OTHER, page(OTHER).parsed),
];

/** What the compiler answers: each scanner of the given pages that is not hidden. */
const blockedIn = (pages: Readonly<Record<string, string>>): Problem[] =>
  Object.entries(pages).flatMap(([path, text]) =>
    (JSON.parse(text).root.children as { type?: string; channels?: object }[]).flatMap((c, i) =>
      c.type === "BarcodeScanner" && c.channels === undefined ? [problem(path, `/root/children/${i}`)] : [],
    ),
  );

/** The page checks of the loaded project, whose own checks find nothing, with `validate` as the channel check. */
function checks(validate: ChannelCheck["validate"], problems: readonly Problem[] = [], ussd?: object) {
  const channels = channelCheckOf(project(ussd ?? { enabled: true }), validate);
  const validation: Validation = {
    state: "done",
    problems,
    validatePage: async () => [],
    channels,
    language: undefined,
    tool: undefined,
  };
  const { result, rerender } = renderHook(({ d }) => usePageChecks(validation, d), {
    initialProps: { d: [page(HOME), page(OTHER)] },
  });
  const list = () => (result.current.state === "done" ? result.current.problems : []);
  return {
    list,
    found: () => list().map((p) => `${p.code} ${p.file}${p.path}`),
    edit: (d: PageDoc[]) => rerender({ d }),
  };
}

const pause = (ms: number) => act(() => new Promise<void>((r) => setTimeout(r, ms)));
const answered = { timeout: 4 * CHANNEL_CHECK_DELAY_MS };

describe("the check of a text channel's flows while pages are edited [STU-136] [CHN-005]", () => {
  test("a blocked element added after loading appears, and hidden it goes", async () => {
    const validate = mock(async (pages: Readonly<Record<string, string>>) => blockedIn(pages));
    const { found, edit } = checks(validate);
    edit([page(HOME, scanner), page(OTHER)]);
    await waitFor(() => expect(found()).toEqual([`PLX-2400 ${HOME}/root/children/0`]), answered);
    expect(validate.mock.calls).toEqual([[{ [HOME]: JSON.stringify(page(HOME, scanner).parsed) }]]);
    edit([page(HOME, hidden), page(OTHER, scanner)]);
    // Hidden, it leaves the list at once; the other page's arrives with the answer.
    expect(found()).toEqual([]);
    await waitFor(() => expect(found()).toEqual([`PLX-2400 ${OTHER}/root/children/0`]), answered);
    expect(validate).toHaveBeenCalledTimes(2);
  });

  test("an answer about pages edited again meanwhile is ignored", async () => {
    const answers: ((problems: Problem[]) => void)[] = [];
    const validate = mock(() => new Promise<Problem[]>((resolve) => answers.push(resolve)));
    const { found, edit } = checks(validate);
    edit([page(HOME, scanner), page(OTHER)]);
    await waitFor(() => expect(answers.length).toBe(1), answered);
    edit([page(HOME, {}, scanner), page(OTHER)]);
    await act(async () => answers[0]?.([problem(HOME, "/root/children/0")]));
    expect(found()).toEqual([]);
    await waitFor(() => expect(answers.length).toBe(2), answered);
    await act(async () => answers[1]?.([problem(HOME, "/root/children/1")]));
    expect(found()).toEqual([`PLX-2400 ${HOME}/root/children/1`]);
  });

  test("an answer replaces every earlier finding of the check, and no other", async () => {
    const loaded = [
      problem("app.json", "/channels/ussd/controls/more", "PLX-2402"),
      problem(GRAPH, "/steps/0/channels/ussd/alternative", "PLX-2401"),
      problem(GRAPH, "/steps/0/action"),
      problem(HOME, "/root", "PLX-2404"),
      problem(OTHER, "/root", "PLX-2404"),
    ];
    const validate = mock(async () => [problem(OTHER, "/root", "PLX-2404")]);
    const { list, found, edit } = checks(validate, loaded);
    // Nothing is edited: the load's findings stay, and nothing is asked.
    await pause(CHANNEL_CHECK_DELAY_MS + 300);
    const before = list();
    expect(before).toHaveLength(5);
    expect(validate).not.toHaveBeenCalled();
    edit([page(HOME, {}), page(OTHER)]);
    await waitFor(() => expect(validate).toHaveBeenCalledTimes(1), answered);
    const left = [
      "PLX-2402 app.json/channels/ussd/controls/more",
      `PLX-2401 ${GRAPH}/steps/0/channels/ussd/alternative`,
      `PLX-2404 ${OTHER}/root`,
    ];
    await waitFor(() => expect(found()).toEqual(left));
    // The same answer again: the list is the same one (STU-121).
    const same = list();
    edit([page(HOME, {}, {}), page(OTHER)]);
    await waitFor(() => expect(validate).toHaveBeenCalledTimes(2), answered);
    await pause(0);
    expect(list()).toBe(same);
    // Every page as it was loaded: the load's findings are the answer again.
    edit([page(HOME), page(OTHER)]);
    expect(found()).toHaveLength(5);
    await pause(CHANNEL_CHECK_DELAY_MS + 300);
    expect(validate).toHaveBeenCalledTimes(2);
  });

  test("a project that is not on USSD is never asked about", async () => {
    const validate = mock(async () => [problem(HOME, "/root/children/0")]);
    expect(channelCheckOf(project(undefined), validate)).toBeUndefined();
    expect(
      channelCheckOf([file("plugins/shop/plugin.json", { channels: { ussd: { enabled: false } } })], validate),
    ).toBe(undefined);
    expect(channelCheckOf([{ path: "app.json", data: "{" }], validate)).toBeUndefined();
    const validation: Validation = {
      state: "done",
      problems: [],
      validatePage: async () => [],
      channels: channelCheckOf(project(undefined), validate),
      language: undefined,
      tool: undefined,
    };
    const { rerender } = renderHook(({ d }) => usePageChecks(validation, d), { initialProps: { d: [page(HOME)] } });
    rerender({ d: [page(HOME, scanner)] });
    await pause(CHANNEL_CHECK_DELAY_MS + 300);
    expect(validate).not.toHaveBeenCalled();
  });
});
