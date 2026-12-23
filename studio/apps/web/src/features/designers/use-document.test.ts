// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import type { Problem } from "@plux/validator";
import { cleanup, renderHook, waitFor } from "@testing-library/react";
import { type Json, useCheck } from "./use-document.ts";

afterEach(cleanup);

const problem: Problem = { code: "PLX-1", severity: "error", file: "plugin.json", path: "", message: "found" };

/** A page check that answers when the test says so, and counts what it was asked. */
function heldCheck() {
  const asked: string[] = [];
  let answer: (found: readonly Problem[]) => void = () => undefined;
  return {
    asked,
    answer: (found: readonly Problem[]) => answer(found),
    validatePage: (_file: string, data: string) => {
      asked.push(data);
      return new Promise<readonly Problem[]>((resolve) => {
        answer = resolve;
      });
    },
  };
}

describe("the check of a designer's draft [STU-063]", () => {
  test("a project loaded again, as after a save, checks the draft again and keeps its answer meanwhile", async () => {
    const before = heldCheck();
    const after = heldCheck();
    const draft: Json = { key: "a" };
    const { result, rerender } = renderHook(
      ({ next, validatePage }) => useCheck(true, "plugin.json", next, validatePage),
      { initialProps: { next: draft, validatePage: before.validatePage } },
    );
    expect(result.current.state).toBe("checking");
    await waitFor(() => expect(before.asked).toHaveLength(1));
    before.answer([]);
    await waitFor(() => expect(result.current).toEqual({ state: "done", problems: [], of: draft }));

    // The same draft against the project as it is now: Apply stays usable until the new answer is there.
    rerender({ next: { ...draft }, validatePage: after.validatePage });
    expect(result.current).toEqual({ state: "done", problems: [], of: draft });
    await waitFor(() => expect(after.asked).toEqual(['{"key":"a"}']));
    expect(result.current).toEqual({ state: "done", problems: [], of: draft });
    after.answer([problem]);
    await waitFor(() => expect(result.current).toEqual({ state: "done", problems: [problem], of: draft }));

    // Another draft has no answer yet.
    rerender({ next: { key: "b" }, validatePage: after.validatePage });
    expect(result.current.state).toBe("checking");
  });

  test("a designer opened again checks its draft from the start", async () => {
    const check = heldCheck();
    const draft: Json = { key: "a" };
    const { result, rerender } = renderHook(({ open }) => useCheck(open, "plugin.json", draft, check.validatePage), {
      initialProps: { open: true },
    });
    await waitFor(() => expect(check.asked).toHaveLength(1));
    check.answer([]);
    await waitFor(() => expect(result.current.state).toBe("done"));
    rerender({ open: false });
    rerender({ open: true });
    expect(result.current.state).toBe("checking");
  });
});
