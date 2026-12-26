// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import type { Validation } from "../problems/use-validation.ts";
import {
  cutEdgesOf,
  flexOverflowKeyOf,
  flexOverflowProblems,
  unbuiltKeyOf,
  unbuiltProblems,
  withProblems,
} from "./canvas-problems.ts";

const page = {
  path: "plugins/main/pages/home.page.json",
  kind: "page",
  parsed: {
    id: "home",
    root: { id: "r", type: "Scaffold", slots: { body: { id: "col", type: "Column", children: [{ id: "chip" }] } } },
  },
};
const message = (type: string, reason: string) => `${type}: ${reason}`;

describe("what the canvas could not draw, in Problems (#80)", () => {
  test("each widget the layout could not build is a warning at its node, in its page", () => {
    const key = unbuiltKeyOf([
      { id: "home", contentHeight: 800, unbuilt: [{ id: "chip", type: "Chip", reason: "no label" }] },
      { id: "other", contentHeight: 800 },
    ]);
    expect(unbuiltProblems(key, [page], message)).toEqual([
      {
        code: "PLX-4001",
        severity: "warning",
        file: "plugins/main/pages/home.page.json",
        path: "/root/slots/body/children/0",
        message: "Chip: no label",
      },
    ]);
  });

  test("an unchanged layout keeps its key; nothing found is no problem", () => {
    const at = (reason: string) => [
      {
        id: "home",
        contentHeight: 1,
        unbuilt: [
          { id: "b", type: "Chip", reason },
          { id: "a", type: "Chip", reason },
        ],
      },
    ];
    expect(unbuiltKeyOf(at("x"))).toBe(unbuiltKeyOf(at("x")));
    expect(unbuiltKeyOf([{ id: "home", contentHeight: 1 }])).toBe("");
    expect(unbuiltProblems("", [page], message)).toEqual([]);
  });

  test("flexible children a debug device cannot lay out get their own message (build log row 391)", () => {
    const key = unbuiltKeyOf([
      {
        id: "home",
        contentHeight: 1,
        unbuilt: [
          { id: "col", type: "Column", reason: "unbounded", failsInDebug: true },
          { id: "stack", type: "Stack", reason: "unbounded", unsized: true },
        ],
      },
    ]);
    const words = {
      failsInDebug: (type: string) => `${type} fails in debug`,
      unsized: (type: string) => `${type} leaves the page blank`,
    };
    const problems = unbuiltProblems(key, [page], message, words);
    expect(problems.map((p) => p.message)).toEqual(["Column fails in debug", "Stack leaves the page blank"]);
    expect(problems.slice(0, 1)).toEqual([
      {
        code: "PLX-4001",
        severity: "warning",
        file: "plugins/main/pages/home.page.json",
        path: "/root/slots/body",
        message: "Column fails in debug",
      },
    ]);
  });

  test("a node inside a component instance points at the page's root", () => {
    const key = unbuiltKeyOf([{ id: "home", contentHeight: 1, unbuilt: [{ id: "inst/x", type: "Row", reason: "r" }] }]);
    expect(unbuiltProblems(key, [page], message)[0]?.path).toBe("/root");
  });

  test("the problems join a finished validation, and leave one still running as it is", () => {
    const extra = unbuiltProblems(
      unbuiltKeyOf([{ id: "home", contentHeight: 1, unbuilt: [{ id: "chip", type: "Chip", reason: "r" }] }]),
      [page],
      message,
    );
    const running: Validation = { state: "running" };
    expect(withProblems(running, extra)).toBe(running);
    const done = { state: "done", problems: [], validatePage: async () => [], language: undefined, tool: undefined };
    const merged = withProblems(done as unknown as Validation, extra);
    expect(merged.state === "done" ? merged.problems : []).toEqual(extra);
    expect(withProblems(done as unknown as Validation, [])).toBe(done as unknown as Validation);
  });
});

describe("Rows and Columns cut at their box's edge, in Problems and on the canvas (build log row 423)", () => {
  const cut = (pixels: number) => ({ id: "col", type: "Column", side: "bottom" as const, pixels });
  const words = (widget: string, side: string, pixels: number) => `${widget} overflows by ${pixels} px at the ${side}`;

  test("each is a PLX-4001 warning at its node in its page, with its side and whole pixels", () => {
    const key = flexOverflowKeyOf([
      { id: "home", contentHeight: 844, flexOverflows: [cut(732)] },
      { id: "other", contentHeight: 844, flexOverflows: [cut(5)] },
    ]);
    expect(flexOverflowProblems(key, [page], words)).toEqual([
      {
        code: "PLX-4001",
        severity: "warning",
        file: "plugins/main/pages/home.page.json",
        path: "/root/slots/body",
        message: "Column overflows by 732 px at the bottom",
      },
    ]);
  });

  test("the overlay gets each cut node's side; an unchanged layout keeps its key; none is no problem", () => {
    const laid = [
      {
        id: "home",
        contentHeight: 844,
        flexOverflows: [cut(10), { id: "row", type: "Row", side: "right" as const, pixels: 3 }],
      },
    ];
    expect(flexOverflowKeyOf(laid)).toBe(flexOverflowKeyOf(structuredClone(laid)));
    expect([...cutEdgesOf(flexOverflowKeyOf(laid))]).toEqual([
      ["col", { side: "bottom", pixels: 10 }],
      ["row", { side: "right", pixels: 3 }],
    ]);
    expect(flexOverflowKeyOf([{ id: "home", contentHeight: 844 }])).toBe("");
    expect(flexOverflowProblems("", [page], words)).toEqual([]);
    expect(cutEdgesOf("").size).toBe(0);
  });

  test("a node inside a component instance points at the page's root, named by its id when it has no type", () => {
    const key = flexOverflowKeyOf([
      { id: "home", contentHeight: 1, flexOverflows: [{ id: "inst/x", type: "", side: "right", pixels: 4 }] },
    ]);
    expect(flexOverflowProblems(key, [page], words)).toMatchObject([
      { path: "/root", message: "inst/x overflows by 4 px at the right" },
    ]);
  });
});
