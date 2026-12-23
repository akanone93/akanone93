// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** Controls several editors share: a number field and a colour field, pressed and read back. */

import { expect } from "bun:test";
import type { PropDescriptor } from "@plux/schema";
import { styleMessages } from "../style.messages.ts";
import { all, click, enter, i18n, labelled, type Mounted, named, settle, type } from "./harness.tsx";

const style = styleMessages(i18n);
export type Obj = Record<string, unknown>;
export const obj = (v: unknown): Obj => (v ?? {}) as Obj;
export const text = (e: Element) => (e as HTMLInputElement).value;

/** Types each number into the field and reads it back; then clears it. */
export async function numberField(
  ed: Mounted,
  label: string,
  values: readonly number[],
  read: (v: unknown) => unknown,
) {
  for (const n of values) {
    type(labelled(label, "input"), String(n));
    expect(read(ed.value())).toBe(n);
    expect(text(labelled(label, "input"))).toBe(String(n));
  }
  type(labelled(label, "input"), "");
  expect(read(ed.value())).toBeUndefined();
  type(labelled(label, "input"), String(values[0]));
}

/** A colour field: a theme role, a theme token, a typed colour with and without opacity, the slider, clear. */
export async function color(ed: Mounted, name: string, read: (v: unknown) => unknown, cleared?: unknown) {
  const trigger = () =>
    all(`button.color-field`).find((b) => b.getAttribute("aria-label")?.startsWith(`${style.pick(name)}:`));
  click(trigger() as HTMLElement);
  await settle();
  for (const [label, token] of [
    ["primary", "color.primary"],
    ["color.brand", "color.brand"],
  ] as const) {
    click(labelled(label, "button.color-chip"));
    expect(read(ed.value())).toEqual({ $token: token });
    expect(labelled(label, "button.color-chip").getAttribute("aria-pressed")).toBe("true");
  }
  for (const hex of ["#336699", "#33669980"]) {
    type(labelled(style.hex, "input"), hex);
    enter(labelled(style.hex, "input"));
    expect(read(ed.value())).toBe(hex);
    expect(text(labelled(style.hex, "input")).replace("#", "")).toMatch(/^336699/);
  }
  type(all("input[type=range]").at(-1) as Element, "0");
  expect(read(ed.value())).toBe("#33669900");
  type(all("input[type=color]").at(-1) as Element, "#ff0000");
  expect(read(ed.value())).toBe("#FF000000");
  click(named("button.color-clear", style.clear));
  expect(read(ed.value())).toEqual(cleared);
  click(trigger() as HTMLElement);
  await settle();
}

/** Picks a theme colour and closes the popover again. */
export async function swatch(ed: Mounted, name: string, read: (v: unknown) => unknown) {
  const trigger = () =>
    all("button.color-field").find((b) => b.getAttribute("aria-label")?.startsWith(`${style.pick(name)}:`));
  click(trigger() as HTMLElement);
  await settle();
  click(labelled("primary", "button.color-chip"));
  expect(read(ed.value())).toEqual({ $token: "color.primary" });
  click(trigger() as HTMLElement);
  await settle();
}

/** A string that a `pattern` constraint admits. */
export function words(constraints: PropDescriptor["constraints"], t = "string"): string {
  const bare = t.replace(/\?$/, "");
  if (bare === "date" || bare === "dateTime") {
    return bare === "date" ? "2026-12-24" : "2026-12-24T10:00:00Z";
  }
  if (bare === "T") {
    return "string";
  }
  const pattern = (obj(constraints) as { pattern?: string }).pattern;
  return pattern?.includes("https://") === true ? "https://example.com/a.mp4" : "Words";
}
