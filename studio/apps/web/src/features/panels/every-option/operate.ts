// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Operates the editor of one property type through every option it offers, checking after each that the editor shows
 * what it wrote. The values written are collected by the mounted editor.
 */

import { expect } from "bun:test";
import { enums, type PropDescriptor, valueTypes } from "@plux/schema";
import { layoutMessages } from "../layout-panel.messages.ts";
import { mapTypes } from "../map-editor.tsx";
import { motionMessages } from "../motion-panel.messages.ts";
import { propLabel, segmentable } from "../prop-row.tsx";
import { editorKind } from "../properties-model.ts";
import { EDITED_STATES, stateInnerOf } from "../state-editors.tsx";
import { styleMessages } from "../style.messages.ts";
import { fieldsOf } from "../value-defaults.ts";
import {
  all,
  blur,
  click,
  enter,
  i18n,
  labelled,
  type Mounted,
  m,
  menu,
  named,
  openSelect,
  pickOpen,
  select,
  settle,
  type,
} from "./harness.tsx";
import { constraints, decoration, icon, image, shape, textStyle } from "./operate-style.ts";

/**
 * A type edited inside another (a state's colour, a list item's icon) is exercised once per kind of write: each type
 * has its own editor among the properties, which presses every option of it.
 */
const enumNames: ReadonlySet<string> = new Set(enums.map((e) => e.name));
const style = styleMessages(i18n);
const lay = layoutMessages(i18n);
const motion = motionMessages(i18n);

export type Constraints = PropDescriptor["constraints"];

import { color, numberField, obj, swatch, text, words } from "./controls.ts";

/** A normal, zero and negative number, each only where the descriptor's constraints allow it. */
export function numbers(integer: boolean, constraints: Constraints): number[] {
  const { min, max } = obj(constraints) as { min?: number; max?: number };
  const low = min ?? Number.NEGATIVE_INFINITY;
  const high = max ?? Number.POSITIVE_INFINITY;
  const normal = Math.min(high, Math.max(low, integer ? 3 : 1.5));
  return [...new Set([normal, 0, integer ? -3 : -1.5])].filter((n) => n >= low && n <= high);
}

async function number(ed: Mounted, name: string, integer: boolean, constraints: Constraints) {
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

async function toggle(ed: Mounted, label: string, read: (v: unknown) => unknown) {
  for (const on of [true, false]) {
    click(labelled(label, "[role=switch]"));
    await settle();
    expect(read(ed.value()) === true).toBe(on);
    expect(labelled(label, "[role=switch]").getAttribute("aria-checked")).toBe(String(on));
  }
}

async function string(ed: Mounted, label: string, value: string) {
  type(labelled(label, "input"), value);
  expect(ed.value()).toBe(value);
  expect(text(labelled(label, "input"))).toBe(value);
  type(labelled(label, "input"), "");
  expect(ed.value()).toBeUndefined();
  type(labelled(label, "input"), value);
}

async function insets(ed: Mounted, name: string) {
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
async function segments(ed: Mounted, label: string, names: readonly string[]) {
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
async function choices(ed: Mounted, label: string, names: readonly string[]) {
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

async function alignment(ed: Mounted, name: string) {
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

async function curve(ed: Mounted, name: string, names: readonly string[]) {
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

async function enumeration(ed: Mounted, name: string, bare: string) {
  const names = enums.find((e) => e.name === bare)?.values.map((v) => v.name) ?? [];
  if (bare === "Curve") {
    await curve(ed, name, names);
  } else {
    await enumerationOf(ed, name, names);
  }
}

const itemType = (t: string) => t.replace(/\?$/, "").slice("list<".length, -1);

async function list(ed: Mounted, t: string, name: string, read: (v: unknown) => unknown, scope: () => Element) {
  const item = itemType(t);
  // The list's own Add button is the last one of its place; its items' lists sit above it.
  const add = () => [...scope().querySelectorAll<HTMLElement>("button.prop-add")].at(-1) as HTMLElement;
  const container = () => add().parentElement as HTMLElement;
  const row = (i: number) => container().children[i] as HTMLElement;
  const remove = (i: number) => row(i).querySelector(`:scope > [aria-label="${m.removeItem(i + 1)}"]`) as HTMLElement;
  const items = () => (read(ed.value()) ?? []) as unknown[];
  click(add());
  await settle();
  click(add());
  await settle();
  expect(items().length).toBe(2);
  await operate(
    ed,
    item,
    `${name} 1`,
    undefined,
    (v) => (read(v) as unknown[] | undefined)?.[0],
    1,
    () => row(0),
  );
  click(remove(1));
  await settle();
  expect(items().length).toBe(1);
  click(remove(0));
  await settle();
  expect(items()).toEqual([]);
  click(add());
  await settle();
}

/** Opens the folded row of a composite field and answers it; the whole scope for a field with no row. */
async function unfold(field: string, scope: Element): Promise<Element> {
  // The outermost row of that name is this field's; a list item's row of the same name lies deeper.
  const depthOf = (e: Element): number => (e.parentElement === null ? 0 : 1 + depthOf(e.parentElement));
  const trigger = [...scope.querySelectorAll("button.fold-row-trigger")]
    .filter((t) => t.querySelector(".fold-row-title")?.textContent === propLabel(field))
    .sort((x, y) => depthOf(x) - depthOf(y))[0];
  if (trigger !== undefined) {
    if (trigger.getAttribute("aria-expanded") !== "true") {
      click(trigger);
      await settle();
    }
    return trigger.closest(".fold-row") as Element;
  }
  return scope;
}

/** Words a field of a value type takes, by its name. */
const fieldWords: Readonly<Record<string, string>> = { amount: "12.50", currency: "EUR", url: "https://example.com/a" };

/** A map's entries: added, renamed, their value set, removed. */
async function map(ed: Mounted, t: string, name: string) {
  const { value: inner } = mapTypes(t);
  const add = () => all("button.prop-add")[0] as HTMLElement;
  const entries = () => Object.entries(obj(ed.value()));
  click(add());
  click(add());
  await settle();
  expect(entries().length).toBe(2);
  const field = () => labelled(m.mapKey(1), "input");
  type(field(), "speed");
  enter(field());
  await settle();
  expect(entries().map(([k]) => k)).toEqual(["speed", "key2"]);
  await operate(ed, inner, `${name}.speed`, undefined, (v) => obj(v)["speed"], 1);
  click(labelled(m.removeItem(2)));
  click(labelled(m.removeItem(1)));
  await settle();
  expect(ed.value()).toBeUndefined();
  click(add());
  await settle();
}

/** The value types each mounted editor has walked, by the log it writes to. */
const walked = new WeakMap<unknown[], Set<string>>();

/** A value type met a second time inside one editor (the six borders of a field) has its first field written only. */
function fieldsToWalk(ed: Mounted, bare: string, depth: number) {
  const seen = walked.get(ed.log) ?? new Set<string>();
  walked.set(ed.log, seen);
  const again = depth > 0 && seen.has(bare);
  seen.add(bare);
  return again ? fieldsOf(bare).slice(0, 1) : fieldsOf(bare);
}

async function fields(
  ed: Mounted,
  t: string,
  name: string,
  read: (v: unknown) => unknown,
  depth: number,
  scope: () => Element,
) {
  const bare = t.replace(/\?$/, "");
  for (const f of fieldsToWalk(ed, bare, depth)) {
    const opened = await unfold(f.name, scope());
    const at = (v: unknown) => obj(read(v))[f.name];
    // A value type that holds itself (a span's children) is followed once.
    if (f.type.includes(bare) && depth > 0) {
      continue;
    }
    if (f.type === "string" && fieldWords[f.name] !== undefined) {
      await string({ log: ed.log, value: () => at(ed.value()) }, `${name}.${f.name}`, fieldWords[f.name] as string);
    } else {
      const within = opened === scope() ? scope : () => opened;
      await operate(
        ed,
        f.type,
        `${name}.${f.name}`,
        ("constraints" in f ? f.constraints : undefined) as Constraints,
        at,
        depth + 1,
        within,
      ).catch((e: Error) => {
        e.message = `${name}.${f.name} (${f.type}): ${e.message}`;
        throw e;
      });
    }
  }
}

async function states(
  ed: Mounted,
  name: string,
  inner: string,
  read: (v: unknown) => unknown,
  depth: number,
  scope: () => Element,
) {
  const tab = (s: string) => named(`[aria-label="${style.statesOf(name)}"] [role=tab]`, style.stateName(s));
  // Inside another type, the default and one state; the state editors of their own press all of them.
  for (const state of depth === 0 ? EDITED_STATES : (["pressed"] as const)) {
    click(tab(state));
    await settle();
    expect(tab(state).getAttribute("aria-selected")).toBe("true");
    await operate(ed, inner, `${name}.${state}`, undefined, (v) => obj(read(v))[state], depth + 1, scope);
  }
}

/** The words of a pattern that lists them, which the editor must offer as choices. */
const closed = (limits: Constraints) =>
  /^\^\(([\w|]+)\)\$$/.exec((obj(limits) as { pattern?: string }).pattern ?? "")?.[1]?.split("|");

async function enumerationOf(ed: Mounted, name: string, names: readonly string[]) {
  if (segmentable(names)) {
    await segments(ed, name, names);
    click(labelled(name).querySelector(`[aria-label="${names[0]}"]`) as HTMLElement);
  } else {
    await choices(ed, name, names);
  }
}

/** One write of a nested editor, proving it is wired into the whole value; false when `t` is walked further. */
async function touch(
  ed: Mounted,
  t: string,
  name: string,
  limits: Constraints,
  read: (v: unknown) => unknown,
  scope: () => Element,
): Promise<boolean> {
  const bare = t.replace(/\?$/, "");
  const kind = editorKind(t, enumNames);
  const has = () => expect(read(ed.value())).toBeDefined();
  const within = <T extends Element = HTMLElement>(selector: string) => scope().querySelector(selector) as T;
  const labelledHere = (label: string, role: string) =>
    (scope().querySelector(`${role}[aria-label="${label}"]`) ?? labelled(label, role)) as HTMLElement;
  switch (kind) {
    case "number":
    case "int":
      for (const n of numbers(kind === "int", bare === "duration" ? { min: 0 } : limits)) {
        type(labelledHere(name, "input"), String(n));
        expect(read(ed.value())).toBe(n);
      }
      return true;
    case "bool":
      click(labelledHere(name, "[role=switch]"));
      await settle();
      has();
      return true;
    case "color":
      await swatch(ed, name, read);
      return true;
    case "insets":
      type(labelledHere(`${name} ${m.left}`, "input"), "8");
      has();
      return true;
    case "alignment":
      click(within(`[aria-label="${name}: ${m.alignment}"] [role=radio]`));
      has();
      return true;
    case "enum": {
      const names = enums.find((e) => e.name === bare)?.values.map((v) => v.name) ?? [];
      if (bare === "Curve") {
        await select(name, names[0] as string);
      } else if (segmentable(names)) {
        click(labelledHere(name, "").querySelector(`[aria-label="${names[0]}"]`) as HTMLElement);
        await settle();
      } else {
        await select(name, names[0] as string);
      }
      has();
      return true;
    }
    case "text":
      type(labelledHere(name, "input"), words(limits, t));
      has();
      return true;
    default:
      return kind === "object" && (await touchOwn(ed, name, bare, read, scope));
  }
}

/** One write of a nested value type that has an editor of its own; false for the others, whose fields are walked. */
async function touchOwn(
  ed: Mounted,
  name: string,
  bare: string,
  read: (v: unknown) => unknown,
  scope: () => Element,
): Promise<boolean> {
  const has = () => expect(read(ed.value())).toBeDefined();
  const here = (selector: string) => scope().querySelector(selector) as HTMLElement;
  const field = () =>
    all("button.color-field").find((b) =>
      b.getAttribute("aria-label")?.startsWith(`${style.pick(name)}:`),
    ) as HTMLElement;
  switch (bare) {
    case "TextStyle":
      type(here(`input[aria-label="${style.size}"]`), "18");
      break;
    case "ShapeBorder":
      await menu(style.shapeOf(name), style.shapeKind("stadium"));
      break;
    case "BoxConstraints":
      type(here(`input[aria-label="${lay.minOf(lay.width)}"]`), "40");
      break;
    case "BoxDecoration":
      await swatch(ed, `${name} ${style.fill}`, (v) => obj(read(v))["color"]);
      break;
    case "IconData":
      click(field());
      await settle(5);
      click(labelled("home", "button.icon-chip"));
      click(field());
      await settle();
      break;
    case "ImageSource":
      click(field());
      await settle(5);
      click(named("button.icon-set", style.imageSource("url")));
      await settle();
      type(labelled(style.imageSource("url"), "input"), "https://example.com/a.png");
      blur(labelled(style.imageSource("url"), "input"));
      click(field());
      await settle();
      break;
    default:
      return false;
  }
  has();
  return true;
}

/** Value types with editors of their own, by name. */
const OWN: Readonly<Record<string, (ed: Mounted, name: string, read: (v: unknown) => unknown) => Promise<void>>> = {
  ShapeBorder: shape,
  BoxConstraints: (ed, _, read) => constraints(ed, read),
  BoxDecoration: decoration,
  TextStyle: textStyle,
  IconData: icon,
  ImageSource: image,
};

/**
 * Every option of the editor of a property of type `t` named `name`. `read` takes the part this editor edits from the
 * whole value the mounted editor holds.
 */
export async function operate(
  ed: Mounted,
  t: string,
  name: string,
  limits: Constraints,
  read: (v: unknown) => unknown = (v) => v,
  depth = 0,
  scope: () => Element = () => document.body,
): Promise<void> {
  const bare = t.replace(/\?$/, "");
  const kind = editorKind(t, enumNames);
  if (depth > 0 && (await touch(ed, t, name, limits, read, scope))) {
    return;
  }
  // The part of the value a nested editor edits, as a mounted editor of its own.
  const part: Mounted = { log: ed.log, value: () => read(ed.value()) };
  switch (kind) {
    case "number":
    case "int":
      return number(part, name, kind === "int", bare === "duration" ? { min: 0 } : limits);
    case "bool":
      return toggle(part, name, (v) => v);
    case "color":
      return color(ed, name, read);
    case "insets":
      return insets(part, name);
    case "alignment":
      return alignment(part, name);
    case "enum":
      return enumeration(part, name, bare);
    case "map":
      return map(part, t, name);
    case "list":
      return list(ed, t, name, read, scope);
    case "object": {
      const inner = stateInnerOf(bare);
      if (inner !== undefined) {
        return states(ed, name, inner, read, depth, scope);
      }
      const own = OWN[bare];
      return own === undefined ? fields(ed, t, name, read, depth, scope) : own(ed, name, read);
    }
    default:
      return closed(limits) === undefined
        ? string(part, name, words(limits, t))
        : enumerationOf(part, name, closed(limits) as readonly string[]);
  }
}
