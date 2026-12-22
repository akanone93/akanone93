// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, render, renderHook, screen } from "@testing-library/react";
import { useHandler, useKept, useKeptList, whileOpen } from "./steady.ts";

afterEach(cleanup);

describe("[STU-121] what keeps its identity while it says the same", () => {
  test("a value stays the one held while the next is equal, and gives way to a different one", () => {
    const first = new Map([["a", 1]]);
    const { result, rerender } = renderHook(({ v }) => useKept(v), { initialProps: { v: first } });
    rerender({ v: new Map([["a", 1]]) });
    expect(result.current).toBe(first);
    const other = new Map([["a", 2]]);
    rerender({ v: other });
    expect(result.current).toBe(other);
  });

  test("a list keeps each item that is the same, and changes when an item changes, comes or goes", () => {
    const first = [{ id: "a" }, { id: "b" }];
    const { result, rerender } = renderHook(({ v }) => useKeptList(v), { initialProps: { v: first } });
    rerender({ v: [{ id: "a" }, { id: "b" }] });
    expect(result.current).toBe(first);
    rerender({ v: [{ id: "a" }, { id: "c" }] });
    expect(result.current).toEqual([{ id: "a" }, { id: "c" }]);
    expect(result.current[0]).toBe(first[0]);
    rerender({ v: [{ id: "a" }] });
    expect(result.current).toEqual([{ id: "a" }]);
  });

  test("a handler has one identity and runs the latest render's", () => {
    const { result, rerender } = renderHook(({ n }) => useHandler((by: number) => n * by), { initialProps: { n: 2 } });
    const first = result.current;
    rerender({ n: 5 });
    expect(result.current).toBe(first);
    expect(first(3)).toBe(15);
  });

  test("a closed overlay waits, opens with the latest props, follows them while open, and closes", () => {
    let renders = 0;
    const Overlay = whileOpen(function Overlay(props: { readonly open: boolean; readonly text: string }) {
      renders += 1;
      return props.open ? <p>{props.text}</p> : null;
    });
    const { rerender } = render(<Overlay open={false} text="one" />);
    rerender(<Overlay open={false} text="two" />);
    expect(renders).toBe(1);
    rerender(<Overlay open text="two" />);
    expect(screen.getByText("two")).toBeDefined();
    rerender(<Overlay open text="three" />);
    expect(screen.getByText("three")).toBeDefined();
    rerender(<Overlay open={false} text="three" />);
    expect(screen.queryByText("three")).toBeNull();
  });
});
