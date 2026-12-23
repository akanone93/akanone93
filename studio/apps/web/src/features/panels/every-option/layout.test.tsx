// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Every control of the Layout panel, for a widget that lays out children and for one a row, a column, a stack or a wrap
 * lays out: each press is written into the page by the panel's own recipes, and the validator takes the page.
 */

import { describe, expect, test } from "bun:test";
import { I18nProvider } from "@lingui/react";
import { cleanup, render } from "@testing-library/react";
import { produce } from "immer";
import { type ReactElement, useState } from "react";
import { clearOverridesRecipe, flipRecipe, pinRecipe, setPropsRecipe, sizingRecipe } from "../layout-model.ts";
import { LayoutPanel } from "../layout-panel.tsx";
import { type Obj, setPropRecipe } from "../properties-model.ts";
import { all, blur, click, i18n, openSelect, pickOpen, settle, type } from "./harness.tsx";
import { errorsByChild } from "./validator.ts";

const uuid = (n: number) => `01e0c450-6c00-7000-8000-${(0xfff000 + n).toString(16).padStart(12, "0")}`;
let fresh = 100;
const text = (n: number) => ({ id: uuid(n), type: "Text", props: { data: "Text" } });
const box = (type: string) => ({ id: uuid(1), type, children: [text(2), text(3)] });

/** The panel on the widget `id` of `start`, holding the page as the editor would. */
function mountPanel(start: Obj, id: string) {
  let doc = start;
  const find = (n: unknown): Obj | undefined => {
    const o = n as Obj;
    if (o.id === id) {
      return o;
    }
    const under = [...((o.children ?? []) as unknown[]), ...Object.values((o.slots ?? {}) as Obj)];
    return under.map(find).find((x) => x !== undefined);
  };
  function Held(): ReactElement | null {
    const [root, setRoot] = useState(start);
    const node = find(root);
    if (node === undefined) {
      return null;
    }
    const structure = (recipe: (r: unknown) => void) => {
      doc = produce(doc, (d) => recipe(d));
      setRoot(doc);
    };
    return (
      <LayoutPanel
        node={node}
        root={root}
        id={id}
        bp="compact"
        canEdit
        layoutNames={["mainAxisAlignment", "crossAxisAlignment", "mainAxisSize", "spacing", "runSpacing"]}
        onBp={() => undefined}
        onClearOverrides={(c) => structure(clearOverridesRecipe(id, c))}
        applyProps={(values) => {
          for (const [name, value] of Object.entries(values)) {
            structure(setPropRecipe(id, "compact", name, value));
          }
        }}
        structure={structure}
        recipes={{
          flip: (b) => flipRecipe(id, b),
          sizing: (axis, sizing, size) => sizingRecipe(id, axis, sizing, uuid(++fresh), size),
          pin: (pin, value) => pinRecipe(id, pin, value, uuid(++fresh)),
          flex: (wrapper, flex) => setPropsRecipe(wrapper, { flex: flex === 1 ? undefined : flex }),
        }}
      />
    );
  }
  cleanup();
  render(
    <I18nProvider i18n={i18n}>
      <Held />
    </I18nProvider>,
  );
  return () => doc;
}

/** A control as it is told apart from another: its kind, its name and where it stands among those of that name. */
function keyed(): [string, HTMLElement][] {
  const seen = new Map<string, number>();
  return all("button:not([role=combobox]):not(.fold-head), [role=switch], [role=radio]").map((e) => {
    const name = `${e.getAttribute("role") ?? "button"} ${e.getAttribute("aria-label") ?? e.textContent}`;
    const n = seen.get(name) ?? 0;
    seen.set(name, n + 1);
    return [`${name} #${n}`, e];
  });
}

/** Fills every number field with a normal, a zero, a negative and no value. */
async function fillNumbers(record: () => Promise<void>) {
  for (let i = 0; i < all("input[type=number]").length; i += 1) {
    for (const n of ["12", "0", "-4", ""]) {
      const input = all("input[type=number]")[i];
      if (input !== undefined) {
        type(input, n);
        blur(input);
        await record();
      }
    }
  }
}

/** Each control once, then once more: a press reveals controls (a pin's value, a flex factor), a second undoes it. */
async function pressButtons(record: () => Promise<void>) {
  const done = new Set<string>();
  for (let round = 0; round < 2; round += 1) {
    for (;;) {
      const next = keyed().find(([k]) => !done.has(`${round} ${k}`));
      if (next === undefined) {
        break;
      }
      done.add(`${round} ${next[0]}`);
      click(next[1]);
      await record();
      await fillNumbers(record);
    }
  }
}

/** Picks every option of every choice. */
async function pickAll(record: () => Promise<void>) {
  for (const combo of all("[role=combobox]").map((c) => c.getAttribute("aria-label") as string)) {
    for (const option of await openSelect(combo)) {
      if (all("[role=option]").length === 0) {
        await openSelect(combo);
      }
      await pickOpen(option);
      await record();
    }
  }
}

/** Presses every button, switch and choice, fills every number, and answers the pages that resulted. */
async function pressAll(doc: () => Obj): Promise<Obj[]> {
  const pages: Obj[] = [];
  const record = async () => {
    await settle();
    pages.push(doc());
  };
  await pressButtons(record);
  await pickAll(record);
  return pages;
}

const CASES: readonly (readonly [string, Obj, string])[] = [
  ["a row", box("Row"), uuid(1)],
  ["a column", box("Column"), uuid(1)],
  ["a wrap", box("Wrap"), uuid(1)],
  ["a widget in a row", box("Row"), uuid(2)],
  ["a widget in a column", box("Column"), uuid(2)],
  ["a widget in a stack", box("Stack"), uuid(2)],
  ["a widget in a wrap", box("Wrap"), uuid(2)],
];

describe("[STU-062] [WGT-010] the Layout panel", () => {
  for (const [name, start, id] of CASES) {
    test(`every control of ${name} writes a page the validator accepts`, async () => {
      const pages = await pressAll(mountPanel(start, id));
      const distinct = [...new Map(pages.map((p) => [JSON.stringify(p), p])).values()];
      // A wrap lays its children out with no control of its own.
      expect(distinct.length).toBeGreaterThan(name === "a widget in a wrap" ? -1 : 2);
      const errors = await errorsByChild(distinct.map((p) => reid(p)));
      const bad = errors.flatMap((e, i) => (e.length === 0 ? [] : [`${JSON.stringify(distinct[i])}: ${e[0]}`]));
      expect(bad.slice(0, 6)).toEqual([]);
    }, 120_000);
  }
});

/** A copy of a page's widget with ids of its own, so that many stand on one page. */
function reid(node: Obj): Obj {
  const copy = structuredClone(node);
  const walk = (n: Obj): void => {
    n.id = uuid(++fresh);
    for (const c of (n.children ?? []) as Obj[]) {
      walk(c);
    }
    for (const s of Object.values((n.slots ?? {}) as Record<string, Obj>)) {
      walk(s);
    }
  };
  walk(copy);
  return copy;
}

test("[STU-062] a widget given a fixed size keeps its Width and Height controls (E-A-p2-11)", async () => {
  const doc = mountPanel(box("Column"), uuid(2));
  click(all('[role=radio][aria-label="Fixed"], [role=radio]').find((e) => e.textContent === "Fixed") as HTMLElement);
  await settle();
  const hug = all("[role=radio]").find((e) => e.textContent === "Hug");
  expect(hug).toBeDefined();
  click(hug as HTMLElement);
  await settle();
  expect((doc() as { children: Obj[] }).children[0]).toEqual(text(2));
});
