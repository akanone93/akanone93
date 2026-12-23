// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Operates the editor of one property type through every option it offers, checking after each that the editor shows
 * what it wrote. The values written are collected by the mounted editor.
 */

import { expect } from "bun:test";
import { enums, type PropDescriptor } from "@plux/schema";
import { layoutMessages } from "../layout-panel.messages.ts";
import { mapTypes } from "../map-editor.tsx";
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
  select,
  settle,
  type,
} from "./harness.tsx";
import { alignment, enumeration, enumerationOf, insets, number, numbers, string, toggle } from "./operate-basic.ts";
import { constraints, decoration, icon, image, shape, textStyle } from "./operate-style.ts";

/**
 * A type edited inside another (a state's colour, a list item's icon) is exercised once per kind of write: each type
 * has its own editor among the properties, which presses every option of it.
 */
const enumNames: ReadonlySet<string> = new Set(enums.map((e) => e.name));
const style = styleMessages(i18n);
const lay = layoutMessages(i18n);

export type Constraints = PropDescriptor["constraints"];

import { color, obj, swatch, words } from "./controls.ts";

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

/** What a cleared field of money shows: a currency is given again, and so is the amount a required money needs. */
function refilled(name: string, depth: number): string | undefined {
  if (name === "currency") {
    return "EUR";
  }
  return name === "amount" && depth > 0 ? "0" : undefined;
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
      const part = { log: ed.log, value: () => at(ed.value()) };
      await string(part, `${name}.${f.name}`, fieldWords[f.name] as string, refilled(f.name, depth));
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
