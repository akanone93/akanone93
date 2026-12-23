// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** Gives every value an editor wrote to every property that uses the editor, and asks the validator. */

import type { WidgetDescriptor } from "@plux/schema";
import type { Editor } from "./editors.ts";
import { copyWith, type Placed, place } from "./nodes.ts";
import { errorsByChild, type Obj } from "./validator.ts";
import { ASKS, isReference } from "./values.ts";

export interface Refusal {
  readonly widget: string;
  readonly prop: string;
  readonly value: unknown;
  readonly errors: readonly string[];
}

/** The distinct values among `log`, a clear (`undefined`) left out. */
export function distinct(log: readonly unknown[]): unknown[] {
  return [...new Map(log.filter((v) => v !== undefined).map((v) => [JSON.stringify(v), v])).values()];
}

interface Sample {
  readonly placed: Placed;
  readonly widget: string;
  readonly set: readonly (readonly [string, unknown])[];
}

const write = (p: Placed, set: Sample["set"]) =>
  copyWith(p, (node) => {
    const props = { ...((node["props"] ?? {}) as Obj) };
    for (const [name, value] of set) {
      props[name] = value;
    }
    node["props"] = props;
  });

/** The errors each sample has that the same widget without the sample does not. */
async function fresh(samples: readonly Sample[]): Promise<string[][]> {
  const plain = new Map<Placed, number>();
  for (const s of samples) {
    if (!plain.has(s.placed)) {
      plain.set(s.placed, plain.size);
    }
  }
  const before = await errorsByChild([...plain.keys()].map((p) => write(p, [])));
  const after = await errorsByChild(samples.map((s) => write(s.placed, s.set)));
  return after.map((errors, i) => {
    const had = new Set(before[plain.get((samples[i] as Sample).placed) as number]);
    return errors.filter((e) => !had.has(e));
  });
}

/**
 * Writes `values[editor]` into every use of each editor. Many properties of one widget are set on one node; a node
 * with an error is checked again one property at a time, so an error is pinned to the value that caused it.
 */
export async function refusals(editors: readonly (readonly [Editor, readonly unknown[]])[]): Promise<Refusal[]> {
  const byWidget = new Map<WidgetDescriptor, (readonly [string, readonly unknown[]])[]>();
  for (const [editor, values] of editors) {
    for (const { widget, prop } of editor.uses) {
      if (isReference(widget.type, prop.name)) {
        continue;
      }
      byWidget.set(widget, [...(byWidget.get(widget) ?? []), [prop.name, values]]);
    }
  }
  const together: Sample[] = [];
  for (const [widget, props] of byWidget) {
    const placed = place(widget);
    const copies = Math.max(...props.map(([, values]) => values.length));
    for (let k = 0; k < copies; k += 1) {
      const set = props.flatMap(([name, values]) => (k < values.length ? [[name, values[k]] as const] : []));
      together.push({ placed, widget: widget.type, set });
    }
  }
  const errors = await fresh(together);
  const alone = together.flatMap((s, i) => (errors[i]?.length === 0 ? [] : s.set.map((one) => ({ ...s, set: [one] }))));
  const pinned = await fresh(alone);
  return alone.flatMap((s, i) => {
    const found = (pinned[i] ?? []).some((e) => ASKS.some((a) => e.includes(a))) ? [] : (pinned[i] ?? []);
    const [prop, value] = s.set[0] as readonly [string, unknown];
    return found.length === 0 ? [] : [{ widget: s.widget, prop, value, errors: found }];
  });
}

/**
 * Refusals that are known and not yet fixed, each with the finding that records it. The test fails on any other, and
 * on an entry that no longer refuses anything.
 */
export interface Known {
  readonly finding: string;
  readonly matches: (r: Refusal) => boolean;
}

/** One line per kind of refusal: the property type's error, how often, and one example. */
export function summary(found: readonly Refusal[]): string[] {
  const by = new Map<string, { n: number; example: string }>();
  for (const r of found) {
    const key = r.errors.map((e) => e.replace(r.widget, "<widget>")).join(" | ");
    const at = by.get(key) ?? { n: 0, example: `${r.widget}.${r.prop} = ${JSON.stringify(r.value)}` };
    by.set(key, { n: at.n + 1, example: at.example });
  }
  return [...by].map(([key, { n, example }]) => `${n}× ${example}: ${key}`);
}
