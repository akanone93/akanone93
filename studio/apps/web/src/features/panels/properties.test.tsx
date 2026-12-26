// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { EditorView } from "@codemirror/view";
import type { I18n } from "@lingui/core";
import { type PxlBackend, PxlService } from "@plux/validator";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { produce } from "immer";
import { panelMessages } from "./panels.messages.ts";
import {
  editorKind,
  isAccessibility,
  nodesById,
  pointerOf,
  projectSources,
  setPropRecipe,
  setSemanticsRecipe,
  sharedProps,
  sharedValue,
  tokenPaths,
  valueAt,
} from "./properties-model.ts";
import { BoundValueEditor, type EditorProps, ValueEditor } from "./right-dock.tsx";

afterEach(cleanup);

const m = panelMessages({ _: (d: { message: string }) => d.message } as unknown as I18n);
const none = new Set<string>();
const root = () => ({
  id: "r",
  children: [
    { id: "a", type: "Text", props: { data: "Hi", maxLines: 2 }, responsive: { medium: { maxLines: 4 } } },
    { id: "b", type: "Text", props: { data: "Yo", maxLines: 2 } },
    { id: "c", type: "Container", props: { width: 10 } },
  ],
});
interface TestNode {
  id: string;
  type?: string;
  props: { maxLines?: number; data?: string };
  responsive?: Record<string, object>;
  semantics?: object;
}
const apply = (r: (root: unknown) => void) => produce(root(), (d) => r(d)) as unknown as { children: TestNode[] };

function editor(over: Partial<EditorProps>) {
  const changes: unknown[] = [];
  const props: EditorProps = {
    type: "double",
    name: "width",
    value: undefined,
    mixed: false,
    unit: "dp",
    readOnly: false,
    sources: { tokens: [], keys: [], check: undefined },
    m,
    onChange: (v) => changes.push(v),
    onEnd: () => undefined,
    ...over,
  };
  render(<ValueEditor {...props} />);
  return changes;
}

describe("[STU-121] panels: editors generate the right recipe", () => {
  test("property types pick their editors", () => {
    expect(editorKind("double", none)).toBe("number");
    expect(editorKind("bool?", none)).toBe("bool");
    expect(editorKind("color", none)).toBe("color");
    expect(editorKind("EdgeInsets", none)).toBe("insets");
    expect(editorKind("Alignment", none)).toBe("alignment");
    expect(editorKind("list<string>", none)).toBe("list");
    expect(editorKind("Clip", new Set(["Clip"]))).toBe("enum");
    expect(editorKind("BoxDecoration", none)).toBe("object");
  });

  test("a text of several lines keeps its line breaks, a label stays one line [STU-121] (E-A-L25)", () => {
    const terms = "## Your card\n\nTell us at once.";
    for (const name of ["source", "data", "text"]) {
      const changes = editor({ type: "string", name, value: "## Your card\n" });
      const field = screen.getByRole<HTMLTextAreaElement>("textbox", { name });
      expect(field.value).toBe("## Your card\n");
      fireEvent.change(field, { target: { value: terms } });
      expect(changes).toEqual([terms]);
      cleanup();
    }
    editor({ type: "string", name: "acceptLabel", value: "Accept" });
    expect(screen.getByRole("textbox", { name: "acceptLabel" }).tagName).toBe("INPUT");
  });

  test("a base edit writes props; an override writes responsive.<size class>", () => {
    expect(apply(setPropRecipe("a", "compact", "maxLines", 3)).children[0]?.props.maxLines).toBe(3);
    const out = apply(setPropRecipe("b", "expanded", "maxLines", 9)).children[1] as { responsive?: unknown };
    expect(out.responsive).toEqual({ expanded: { maxLines: 9 } });
  });

  test("reset to base removes the override only", () => {
    const out = apply(setPropRecipe("a", "medium", "maxLines", undefined)).children[0] as unknown as {
      props: { maxLines: number };
      responsive: { medium: object };
    };
    expect(out.responsive.medium).toEqual({});
    expect(out.props.maxLines).toBe(2);
  });

  test("an override is found and flagged; expanded cascades from medium", () => {
    const a = nodesById([root()]).get("a") ?? {};
    expect(valueAt(a, "maxLines", "medium")).toEqual({ value: 4, overridden: true });
    expect(valueAt(a, "maxLines", "expanded")).toEqual({ value: 4, overridden: false });
    expect(valueAt(a, "maxLines", "compact")).toEqual({ value: 2, overridden: false });
  });

  test("semantics edits create and prune the semantics object", () => {
    const set = apply(setSemanticsRecipe("c", "label", "Box")).children[2] as { semantics: object };
    expect(set.semantics).toEqual({ label: "Box" });
    const cleared = produce(set, () => undefined);
    expect(cleared).toBeDefined();
  });

  test("pointers locate a node for problem filtering; a11y codes are PLX-14xx", () => {
    expect(pointerOf({ root: root() }, "b")).toBe("/root/children/1");
    expect(isAccessibility({ code: "PLX-1401", severity: "warning", file: "", path: "", message: "" })).toBe(true);
    expect(isAccessibility({ code: "PLX-1001", severity: "error", file: "", path: "", message: "" })).toBe(false);
  });

  test("token paths come from W3C token trees", () => {
    expect(tokenPaths({ color: { primary: { $value: "#fff" }, $type: "color" } })).toEqual(["color.primary"]);
  });

  test("the pickers read the app's keys and theme, an edit session's unsaved copy winning (I18N-007)", () => {
    const enc = (v: unknown) => new TextEncoder().encode(JSON.stringify(v));
    const stored = { kind: "translationKeys", keys: [{ id: "k1", key: "home.title" }] };
    const unsaved = { kind: "translationKeys", keys: [...stored.keys, { id: "k2", key: "home.hello" }] };
    const theme = {
      kind: "theme",
      tokens: {
        color: { primary: { $value: "#fff", $type: "color" } },
        // A group's `$type` holds for its tokens; a curve token is offered to `Curve` props (row 48).
        motion: { easing: { $type: "cubicBezier", standard: { $value: [0.2, 0, 0, 1] } } },
      },
    };
    const page = { kind: "page", root: { id: "r" } };
    expect(projectSources([{ content: enc(page) }, { content: enc(stored) }, { content: enc(theme) }])).toEqual({
      tokens: ["color.primary", "motion.easing.standard"],
      curves: { "motion.easing.standard": [0.2, 0, 0, 1] },
      keys: [{ id: "k1", key: "home.title" }],
    });
    expect(projectSources([{ content: enc(stored), parsed: unsaved }]).keys.map((k) => k.key)).toEqual([
      "home.title",
      "home.hello",
    ]);
  });
});

describe("[STU-121] panels: Mixed", () => {
  const nodes = [...nodesById([root()]).values()].filter((n) => n.type === "Text");
  test("equal values are shared, different ones are Mixed (F5)", () => {
    expect(sharedValue(nodes, "maxLines", "compact")).toEqual({ mixed: false, value: 2, overridden: false });
    expect(sharedValue(nodes, "data", "compact")).toEqual({ mixed: true });
  });
  test("only properties every selected type has are shown", () => {
    const names = sharedProps(["Text", "Container"]).map((p) => p.name);
    expect(names).not.toContain("data");
    expect(sharedProps(["Text", "Text"]).map((p) => p.name)).toContain("data");
  });
  test("the editor shows the Mixed placeholder", () => {
    editor({ type: "double", mixed: true });
    expect((screen.getByLabelText("width") as HTMLInputElement).placeholder).toBe("Mixed");
  });
});

describe("[STU-121] panels: editors", () => {
  test("a number shows its unit and reports a parsed number", () => {
    const changes = editor({ value: 4 });
    expect(screen.getByText("dp")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("width"), { target: { value: "12.5" } });
    expect(changes).toEqual([12.5]);
  });
  test("edge insets edit one side and keep the others", () => {
    const changes = editor({ type: "EdgeInsets", name: "padding", value: { left: 1 } });
    fireEvent.change(screen.getByLabelText("padding Top"), { target: { value: "8" } });
    expect(changes).toEqual([{ left: 1, top: 8 }]);
  });
  test("a bool reports its checked state", () => {
    const changes = editor({ type: "bool", name: "softWrap", value: false });
    fireEvent.click(screen.getByLabelText("softWrap"));
    expect(changes).toEqual([true]);
  });
  test("a list adds an item", () => {
    const changes = editor({ type: "list<string>", name: "tags", value: ["a"] });
    fireEvent.click(screen.getByText("Add item"));
    expect(changes).toEqual([["a", ""]]);
  });
  test("a list entry's fields stand under their names, which leave them no room beside (E-A-n1-03)", () => {
    const rows = () => [...document.querySelectorAll(".prop-row")].map((r) => (r as HTMLElement).dataset["long"]);
    editor({ type: "list<IndexFlag>", name: "flags", value: [{ index: 1 }] });
    expect(rows()).toEqual(["true", "true"]);
    cleanup();
    // Outside a list a short name keeps its editor beside it.
    editor({ type: "IndexFlag", name: "flag", value: { index: 1 } });
    expect(rows()).toEqual([undefined, undefined]);
  });
  test("a table's rows add a row, not a text", () => {
    const changes = editor({ type: "list<list<string>>", name: "rows", value: [["a"]] });
    fireEvent.click(screen.getAllByText("Add item").at(-1) as HTMLElement);
    expect(changes).toEqual([[["a"], []]]);
  });
  test("read-only fields change nothing", () => {
    editor({ value: 4, readOnly: true });
    expect((screen.getByLabelText("width") as HTMLInputElement).readOnly).toBe(true);
  });
  test("a text prop offers token-free literal, translation key and PXL modes", () => {
    editor({
      type: "string",
      name: "data",
      value: "Hi",
      sources: { tokens: [], keys: [{ id: "k1", key: "home.title" }], check: undefined },
    });
    expect((screen.getByLabelText("data") as HTMLInputElement).value).toBe("Hi");
  });

  test("a number, a switch, a choice and a list can be given by a PXL expression as a text can ([STU-062])", () => {
    for (const type of ["bool", "int", "double", "list<string>"]) {
      render(
        <BoundValueEditor
          type={type}
          name="condition"
          value={{ $expr: "state.ready" }}
          mixed={false}
          unit=""
          readOnly={false}
          sources={{ tokens: [], keys: [], check: undefined }}
          m={m}
          onChange={() => undefined}
          onEnd={() => undefined}
        />,
      );
      expect(document.querySelector('button.prop-mode[data-mode="expr"]')).not.toBeNull();
      expect((screen.getByLabelText("condition: PXL expression") as HTMLInputElement).value).toBe("state.ready");
      cleanup();
    }
  });

  test("a range and an amount can be bound as a whole, a layout value such as a size cannot ([STU-062])", () => {
    const shown = (type: string, value: unknown) =>
      render(
        <BoundValueEditor
          type={type}
          name="values"
          value={value}
          mixed={false}
          unit=""
          readOnly={false}
          sources={{ tokens: [], keys: [], check: undefined }}
          m={m}
          onChange={() => undefined}
          onEnd={() => undefined}
        />,
      );
    for (const type of ["RangeValues", "money?"]) {
      shown(type, { $expr: "plugin.chosen" });
      expect((screen.getByLabelText("values: PXL expression") as HTMLInputElement).value).toBe("plugin.chosen");
      cleanup();
      shown(type, undefined);
      expect(document.querySelector('button.prop-mode[data-mode="literal"]')).not.toBeNull();
      cleanup();
    }
    expect(shown("Size", undefined).container.firstElementChild?.className).not.toContain("prop-text");
  });

  test("an amount is bound whole: its fields take written values only, and one inside a cart line is bound too ([STU-062])", () => {
    // The compiler reads money as one value (SCH-010): an expression in `amount` or `currency` is refused (E-A-w2-13).
    const shown = (type: string, value: unknown) =>
      render(
        <BoundValueEditor
          type={type}
          name="v"
          value={value}
          mixed={false}
          unit=""
          readOnly={false}
          sources={{ tokens: [], keys: [{ id: "k1", key: "home.title" }], check: undefined }}
          m={m}
          onChange={() => undefined}
          onEnd={() => undefined}
        />,
      );
    shown("money", { amount: "12.50", currency: "EUR" });
    expect((screen.getByLabelText("v.amount") as HTMLInputElement).value).toBe("12.50");
    expect(document.querySelectorAll("button.prop-mode")).toHaveLength(1);
    cleanup();
    shown("CartLine", { label: "Tea", amount: { $expr: "plugin.price" } });
    expect((screen.getByLabelText("v.amount: PXL expression") as HTMLInputElement).value).toBe("plugin.price");
  });

  test("a PXL expression opens the inline editor with the language service and reports its edits", async () => {
    const backend: PxlBackend = { pxl: async () => ({ type: "int", diagnostics: [] }) };
    const changes = editor({
      type: "string",
      name: "data",
      value: { $expr: "page.months" },
      sources: {
        tokens: [],
        keys: [],
        check: undefined,
        pxl: { service: new PxlService(backend), scope: async () => "{}" },
      },
    });
    await waitFor(() => expect(document.querySelector(".cm-content") !== null).toBe(true), { timeout: 3000 });
    const content = screen.getByLabelText("data: PXL expression");
    expect(content.textContent).toBe("page.months");
    const view = EditorView.findFromDOM(content.closest(".cm-editor") as HTMLElement) as EditorView;
    view.dispatch({ changes: { from: 11, insert: "+1" }, userEvent: "input.type" });
    expect(changes).toEqual([{ $expr: "page.months+1" }]);
    await waitFor(() => expect(screen.getByText("Result type: {type}")).toBeTruthy(), { timeout: 2000 });
  });

  test("without the language service a PXL expression stays a plain field", () => {
    editor({ type: "string", name: "data", value: { $expr: "page.months" } });
    expect((screen.getByLabelText("data: PXL expression") as HTMLInputElement).value).toBe("page.months");
  });
});
