// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The other forms a value takes, once per property type: a PXL expression and a translation key as the editor writes
 * them, and a value of a medium or expanded window, each accepted for every property of the type.
 */

import { describe, expect, test } from "bun:test";
import { newEntry } from "../value-defaults.ts";
import { words } from "./controls.ts";
import { type Editor, editors } from "./editors.ts";
import { labelled, m, menu, mount, select, type } from "./harness.tsx";
import { copyWith, place } from "./nodes.ts";
import { errorsByChild, type Obj } from "./validator.ts";
import { isReference } from "./values.ts";

/** An expression of each primitive type, as a person would type it. */
const EXPRESSIONS: Readonly<Record<string, string>> = { bool: "true", int: "1", double: "1.5", string: '"a"' };

const bare = (e: Editor) => e.type.replace(/\?$/, "");

/** A text the property takes: the first of the words its pattern lists, else one that fits it. */
function textSample(e: Editor): string {
  const { pattern } = (e.constraints ?? {}) as { pattern?: string };
  return /^\^\((\w+)\|/.exec(pattern ?? "")?.[1] ?? words(e.constraints, bare(e));
}

/** Samples of the types whose empty value is not one the compiler takes, or says nothing. */
const SAMPLES: Readonly<Record<string, unknown>> = {
  bool: true,
  color: "#336699",
  EdgeInsets: { all: 8 },
  Alignment: "center",
  IconData: { name: "circle", set: "material" },
};

/** A value of the type, within its constraints. */
function sample(e: Editor): unknown {
  const type = bare(e);
  if (type === "int" || type === "double" || type === "duration") {
    const { min, max } = (e.constraints ?? {}) as { min?: number; max?: number };
    return Math.min(max ?? Number.MAX_SAFE_INTEGER, Math.max(min ?? 0, 1));
  }
  if (["string", "date", "dateTime", "T"].includes(type)) {
    return textSample(e);
  }
  return SAMPLES[type] ?? (type.startsWith("map<") ? {} : newEntry(type));
}

type Write = (node: Obj, prop: string) => void;

/** The errors writing each form adds to each property of each editor, one property per node. */
async function refused(cases: readonly (readonly [Editor, Write])[]): Promise<string[]> {
  const samples = cases.flatMap(([editor, write]) =>
    editor.uses
      .filter((u) => !isReference(u.widget.type, u.prop.name))
      .map((u) => ({ placed: place(u.widget), at: `${u.widget.type}.${u.prop.name}`, prop: u.prop.name, write })),
  );
  const before = await errorsByChild(samples.map((s) => copyWith(s.placed, () => undefined)));
  const after = await errorsByChild(samples.map((s) => copyWith(s.placed, (node) => s.write(node, s.prop))));
  return samples.flatMap((s, i) => (after[i] ?? []).filter((e) => !before[i]?.includes(e)).map((e) => `${s.at}: ${e}`));
}

const inProps =
  (value: unknown): Write =>
  (node, prop) => {
    node["props"] = { ...((node["props"] ?? {}) as Obj), [prop]: value };
  };

const inWindows =
  (value: unknown): Write =>
  (node, prop) => {
    node["responsive"] = { medium: { [prop]: value }, expanded: { [prop]: value } };
  };

describe("[STU-062] [WGT-010] the forms of a value", () => {
  test("an expression the editor writes is accepted wherever it is offered", async () => {
    const cases: (readonly [Editor, Write])[] = [];
    for (const e of editors()) {
      const text = EXPRESSIONS[bare(e)];
      if (text === undefined) {
        continue;
      }
      const ed = await mount(e.type, "v", undefined, false, e.constraints);
      const trigger = document.querySelector("button.prop-mode") as HTMLElement;
      const label = trigger.getAttribute("aria-label") as string;
      await menu(label, m.pxl);
      type(labelled(`v: ${m.pxl}`, "input"), text);
      expect(ed.value()).toEqual({ $expr: text });
      // A property that takes literals only is offered no expression (E-A-p2-10).
      cases.push([{ ...e, uses: e.uses.filter((u) => u.prop.bindable !== false) }, inProps({ $expr: text })]);
    }
    expect(cases.length).toBeGreaterThan(8);
    expect(await refused(cases)).toEqual([]);
  }, 600_000);

  test("a translation key is offered for a text and written as one", async () => {
    const e = editors().find((x) => x.key === "string") as Editor;
    const ed = await mount("string", "v");
    const trigger = () => document.querySelector("button.prop-mode") as HTMLElement;
    await menu(trigger().getAttribute("aria-label") as string, m.useKey);
    await select(`v: ${m.useKey}`, "every.title");
    expect(ed.value()).toEqual({ $t: expect.any(String) });
    const text = e.uses.filter((u) => u.prop.translatable === true);
    expect(text.length).toBeGreaterThan(50);
    expect(await refused([[{ ...e, uses: text }, inProps(ed.value())]])).toEqual([]);
  }, 600_000);

  test("a value of a medium and an expanded window is accepted for every property", async () => {
    const cases = editors().map((e) => [e, inWindows(sample(e))] as const);
    expect(await refused(cases)).toEqual([]);
  }, 600_000);

  test("a property that takes literals only is offered no expression or key (E-A-p2-10)", async () => {
    await mount("bool", "v", undefined, false, undefined, true);
    expect(document.querySelector("button.prop-mode")).toBeNull();
    await mount("string", "v", undefined, false, undefined, true);
    expect(document.querySelector("button.prop-mode")).toBeNull();
  });
});
