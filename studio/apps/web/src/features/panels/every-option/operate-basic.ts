// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** The editors of one primitive value: number, switch, text, insets, choices, alignment and curve. */

import { expect } from "bun:test";
import { enums, type PropDescriptor, valueTypes } from "@plux/schema";
import { motionMessages } from "../motion-panel.messages.ts";
import { segmentable } from "../prop-row.tsx";
import { styleMessages } from "../style.messages.ts";
import { numberField, obj, text } from "./controls.ts";
import {
  all,
  blur,
  click,
  i18n,
  labelled,
  type Mounted,
  m,
  menu,
  openSelect,
  pickOpen,
  select,
  settle,
  type,
} from "./harness.tsx";

const style = styleMessages(i18n);
const motion = motionMessages(i18n);
export type Constraints = PropDescriptor["constraints"];

/** A normal, zero and negative number, each only where the descriptor's constraints allow it. */
export function numbers(integer: boolean, constraints: Constraints): number[] {
  const { min, max } = obj(constraints) as { min?: number; max?: number };
  const low = min ?? Number.NEGATIVE_INFINITY;
  const high = max ?? Number.POSITIVE_INFINITY;
  const normal = Math.min(high, Math.max(low, integer ? 3 : 1.5));
  return [...new Set([normal, 0, integer ? -3 : -1.5])].filter((n) => n >= low && n <= high);
}

export async function number(ed: Mounted, name: string, integer: boolean, constraints: Constraints) {
  await numberField(ed, name, numbers(integer, constraints), (v) => v);
  // A dimension token is offered only where a length may be bound: never on a count, a duration or a ratio.
  const { min, max } = obj(constraints) as { min?: number; max?: number };
  if (integer || max !== undefined || (min ?? 0) > 12) {
    expect(all(`[aria-label="${style.bindToken(name)}"]`)).toEqual([]);
    return;
  }
  await menu(style.bindToken(name), "space.md · 12");
  expect(ed.value()).toEqual({ $token: "space.md" });
  click(labelled(style.unbindToken("space.md")));
  expect(ed.value()).toBe(12);
}

export async function toggle(ed: Mounted, label: string, read: (v: unknown) => unknown) {
  for (const on of [true, false]) {
    click(labelled(label, "[role=switch]"));
    await settle();
    expect(read(ed.value()) === true).toBe(on);
    expect(labelled(label, "[role=switch]").getAttribute("aria-checked")).toBe(String(on));
  }
}

export async function string(ed: Mounted, label: string, value: string, cleared?: string) {
  type(labelled(label, "input"), value);
  expect(ed.value()).toBe(value);
  expect(text(labelled(label, "input"))).toBe(value);
  type(labelled(label, "input"), "");
  expect(ed.value()).toBe(cleared);
  type(labelled(label, "input"), value);
}

export async function insets(ed: Mounted, name: string) {
  const sides = [
    ["left", m.left],
    ["top", m.top],
    ["right", m.right],
    ["bottom", m.bottom],
  ] as const;
  for (const [side, label] of sides) {
    const input = () => labelled(`${name} ${label}`, "input");
    for (const n of [8, 0, -4]) {
      type(input(), String(n));
      expect(text(input())).toBe(String(n));
      expect(JSON.stringify(ed.value())).toContain(String(n));
    }
    type(input(), "");
    expect(text(input())).toBe("");
    expect(obj(ed.value())[side]).toBeUndefined();
  }
  for (const [, label] of sides) {
    type(labelled(`${name} ${label}`, "input"), "8");
  }
  for (const [, label] of sides) {
    expect(text(labelled(`${name} ${label}`, "input"))).toBe("8");
  }
}

/** A segmented control's options one by one; the chosen one again clears it. */
export async function segments(ed: Mounted, label: string, names: readonly string[]) {
  const group = () => labelled(label);
  for (const n of names) {
    const item = () => group().querySelector(`[aria-label="${n}"]`) as HTMLElement;
    click(item());
    await settle();
    expect(ed.value()).toBe(n);
    expect(item().getAttribute("aria-pressed")).toBe("true");
  }
  click(group().querySelector(`[aria-label="${names.at(-1)}"]`) as HTMLElement);
  await settle();
  expect(ed.value()).toBeUndefined();
}

/** A select of named values: it offers exactly `names`; picks the first and the last, the rest are collected. */
export async function choices(ed: Mounted, label: string, names: readonly string[]) {
  expect(await openSelect(label)).toEqual([...names]);
  const first = names[0] as string;
  const last = names.at(-1) as string;
  await pickOpen(last);
  expect(ed.value()).toBe(last);
  expect(labelled(label, "[role=combobox]").textContent).toContain(last);
  await select(label, first);
  expect(ed.value()).toBe(first);
  // The others write their own name, as the two picked did.
  for (const n of names.slice(1, -1)) {
    ed.log.push(n);
  }
}

export async function alignment(ed: Mounted, name: string) {
  const label = `${name}: ${m.alignment}`;
  const names = valueTypes.find((v) => v.name === "Alignment")?.constants?.map((c) => c.name) ?? [];
  const points = all(`[aria-label="${label}"] [role=radio]`).map((p) => p.getAttribute("aria-label") ?? "");
  expect(points.length).toBe(9);
  for (const point of points) {
    const radio = () => all(`[aria-label="${label}"] [role=radio][aria-label="${point}"]`)[0] as HTMLElement;
    click(radio());
    expect(ed.value()).toBe(point);
    expect(radio().getAttribute("aria-checked")).toBe("true");
    click(radio());
    expect(ed.value()).toBeUndefined();
  }
  await choices(ed, label, names);
}

export async function curve(ed: Mounted, name: string, names: readonly string[]) {
  const offered = await openSelect(name);
  expect(offered.length).toBeGreaterThan(1);
  await pickOpen(motion.curve("cubic"));
  expect(Array.isArray(ed.value())).toBe(true);
  for (const [i, point] of ["x1", "y1", "x2", "y2"].entries()) {
    const input = () => labelled(motion.cubicPoint(point), "input");
    type(input(), "0.3");
    blur(input());
    expect((ed.value() as number[])[i]).toBe(0.3);
  }
  await select(name, offered[0] as string);
  expect(typeof ed.value()).toBe("string");
  for (const n of names) {
    ed.log.push(n);
  }
  click(labelled(style.bindToken(name)));
  await settle();
  click(all("[role=menuitem]")[0] as HTMLElement);
  await settle();
  expect(ed.value()).toEqual({ $token: "motion.soft" });
  click(labelled(style.unbindToken("motion.soft")));
  await settle();
}

export async function enumeration(ed: Mounted, name: string, bare: string) {
  const names = enums.find((e) => e.name === bare)?.values.map((v) => v.name) ?? [];
  if (bare === "Curve") {
    await curve(ed, name, names);
  } else {
    await enumerationOf(ed, name, names);
  }
}

export async function enumerationOf(ed: Mounted, name: string, names: readonly string[]) {
  if (segmentable(names)) {
    await segments(ed, name, names);
    click(labelled(name).querySelector(`[aria-label="${names[0]}"]`) as HTMLElement);
  } else {
    await choices(ed, name, names);
  }
}
