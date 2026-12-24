// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { applyConditions, evaluateCondition } from "./conditions.ts";
import type { DesignScope } from "./mock-bindings.ts";
import type { Node } from "./plugin-model.ts";

type Tree = Record<string, unknown> & {
  children?: Tree[];
  slots?: Record<string, Tree>;
  props?: Record<string, unknown>;
};
const scope: DesignScope = {
  params: { tab: "paid" },
  page: { count: 3, items: [], name: "Ada", vip: true },
  plugin: {},
  app: {},
};
const ev = (e: string) => evaluateCondition(e, new Map(), {}, scope);
const text = (id: string) => ({ id, type: "Text", props: { data: id } });
const draw = (root: object, picks = new Map<string, string>()) =>
  applyConditions(root as Node, new Map(), {}, scope, picks) as unknown as Tree;

describe("PC-25 conditions on the canvas [SCH-023]", () => {
  test("comparisons, negation, emptiness and && / || work out at design time; anything else is unknown", () => {
    expect(ev("page.count > 0")).toBe(true);
    expect(ev("page.count >= 4")).toBe(false);
    expect(ev('params.tab == "paid"')).toBe(true);
    expect(ev("!page.vip")).toBe(false);
    expect(ev("isEmpty(page.items)")).toBe(true);
    expect(ev("!isEmpty(page.items) || page.vip")).toBe(true);
    expect(ev("!isEmpty(page.name) && page.count > 0")).toBe(true);
    expect(ev("page.vip && page.count < 2")).toBe(false);
    expect(ev("flags.beta")).toBeUndefined();
    expect(ev("(page.count > 1)")).toBeUndefined();
    expect(ev("flags.beta || page.vip")).toBe(true);
  });

  test("a form PXL does not have is not worked out: a list has no isEmpty field (E-A-w2-05) [PXL-007]", () => {
    expect(ev("page.items.isEmpty")).toBeUndefined();
    expect(ev("page.items.isNotEmpty")).toBeUndefined();
  });

  test("an If draws the branch its condition takes, or the one picked", () => {
    const root = {
      id: "if",
      type: "If",
      props: { condition: { $expr: "page.count == 0" } },
      // biome-ignore lint/suspicious/noThenProperty: an If's slot is named `then` in the widget registry
      slots: { then: text("a"), else: text("b") },
    };
    expect(draw(root).props).toEqual({ condition: false });
    expect(draw(root, new Map([["if", "then"]])).props).toEqual({ condition: true });
    const unknown = { ...root, props: { condition: { $expr: "flags.x" } } };
    expect(draw(unknown).props).toEqual({ condition: true });
  });

  test("a Match takes its value's case or the one picked; otherwise picks the otherwise slot", () => {
    const root = {
      id: "m",
      type: "Match",
      props: { value: { $expr: "params.tab" }, cases: ["open", "paid"] },
      children: [text("o"), text("p")],
      slots: { otherwise: text("x") },
    };
    expect(draw(root).props?.["value"]).toBe("paid");
    expect(draw(root, new Map([["m", "case:0"]])).props?.["value"]).toBe("open");
    expect(draw(root, new Map([["m", "otherwise"]])).props?.["value"]).toBe("~otherwise");
  });

  test("visible false leaves a widget out unless it is picked shown; a ForEach repeats its template", () => {
    const col = {
      id: "col",
      type: "Column",
      props: { spacing: 8 },
      children: [
        { ...text("hidden"), visible: { $expr: "page.count > 5" } },
        { ...text("shown"), visible: true },
        {
          id: "fe",
          type: "ForEach",
          props: { items: [{ n: "a" }, { n: "b" }] },
          slots: { item: { id: "t", type: "Text", props: { data: { $expr: "item.n" } } } },
        },
      ],
    };
    const drawn = draw(col);
    expect(drawn.children?.map((c) => c["id"])).toEqual(["shown", "fe"]);
    expect(drawn.children?.[1]).toMatchObject({ type: "Flex", props: { direction: "vertical", spacing: 8 } });
    expect(drawn.children?.[1]?.children?.map((c) => c.props?.["data"])).toEqual(["a", "b"]);
    expect(draw(col, new Map([["hidden", "shown"]])).children).toHaveLength(3);
    const plain = { id: "c", type: "Column", children: [text("a")] };
    expect(draw(plain)).toBe(plain as unknown as Tree);
  });

  test("a ForEach whose items are a constant list expression repeats its template with them (#83)", () => {
    const row = {
      id: "row",
      type: "Row",
      children: [
        {
          id: "fe",
          type: "ForEach",
          props: { items: { $expr: '[{"name": "Nordvia Bank"}, {"name": "Aster University"}]' } },
          slots: { item: { id: "t", type: "Text", props: { data: { $expr: "item.name" } } } },
        },
      ],
    };
    const drawn = draw(row);
    expect(drawn.children?.[0]).toMatchObject({ id: "fe", type: "Flex", props: { direction: "horizontal" } });
    expect(drawn.children?.[0]?.children?.map((c) => c.props?.["data"])).toEqual(["Nordvia Bank", "Aster University"]);
    // Anything but a list or a map literal is not read as one: a path, a number, broken JSON.
    for (const items of ["state.rows", "[1, 2", "42"]) {
      const other = { ...row, children: [{ ...row.children[0], props: { items: { $expr: items } } }] };
      expect(draw(other).children?.[0]?.["type"]).toBe("ForEach");
    }
  });

  test.each(["Wrap", "Carousel", "Stack"])(
    "in a %s, a ForEach's copies stand among its children, as the device splices them in (build log row 488)",
    (type) => {
      const fe = {
        id: "fe",
        type: "ForEach",
        props: { items: ["5", "10", "21.1"] },
        slots: { item: { id: "t", type: "Text", props: { data: { $expr: "item" } } } },
      };
      // The device's NodeContext.expand puts one widget per item in the parent's list: a Wrap wraps them, a pager
      // pages them. A flex of them in their place ran past a Wrap's width or stacked every page into one.
      const drawn = draw({ id: "p", type, props: { spacing: 8 }, children: [text("before"), fe] });
      expect(drawn.children?.map((c) => c["type"])).toEqual(["Text", "Text", "Text", "Text"]);
      expect(drawn.children?.map((c) => c.props?.["data"])).toEqual(["before", "5", "10", "21.1"]);
      expect(drawn.children?.map((c) => c["id"])).toEqual(["before", "t", "t~item1", "t~item2"]);
    },
  );
});
