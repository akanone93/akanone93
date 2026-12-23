// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** The editors of the style value types: shape, constraints, decoration, text style, icon and image. */

import { expect } from "bun:test";
import { layoutMessages } from "../layout-panel.messages.ts";
import { styleMessages } from "../style.messages.ts";
import { color, numberField, obj } from "./controls.ts";
import {
  all,
  blur,
  click,
  i18n,
  labelled,
  type Mounted,
  menu,
  named,
  openSelect,
  pickOpen,
  select,
  settle,
  type,
} from "./harness.tsx";
import { ASSET } from "./validator.ts";

const style = styleMessages(i18n);
const lay = layoutMessages(i18n);

export async function shape(ed: Mounted, name: string, read: (v: unknown) => unknown) {
  const kinds = ["roundedRectangle", "stadium", "circle", "beveledRectangle", "continuousRectangle"];
  const at = () => obj(read(ed.value()));
  for (const kind of kinds) {
    await menu(style.shapeOf(name), style.shapeKind(kind));
    expect(at()["kind"]).toBe(kind);
    expect(labelled(style.shapeOf(name)).textContent).toContain(style.shapeKind(kind));
    if (all(`input[aria-label="${style.radius}"]`).length > 0) {
      for (const n of [8, 0]) {
        type(labelled(style.radius, "input"), String(n));
        expect(at()["borderRadius"]).toEqual({ all: n });
      }
      type(labelled(style.radius, "input"), "");
      expect(at()["borderRadius"]).toBeUndefined();
    }
    if (kind === "circle") {
      for (const n of [0.5, 0, 1]) {
        type(labelled(style.eccentricity, "input"), String(n));
        expect(at()["eccentricity"]).toBe(n);
      }
    }
  }
  await color(ed, `${name}.side.color`, (v) => obj(obj(read(v))["side"])["color"]);
  for (const n of [2, 0]) {
    type(labelled(style.outlineWidth, "input"), String(n));
    expect(obj(at()["side"])["width"]).toBe(n);
  }
}

export async function constraints(ed: Mounted, read: (v: unknown) => unknown) {
  for (const [key, label] of [
    ["minWidth", lay.minOf(lay.width)],
    ["maxWidth", lay.maxOf(lay.width)],
    ["minHeight", lay.minOf(lay.height)],
    ["maxHeight", lay.maxOf(lay.height)],
  ] as const) {
    await numberField(ed, label, [40, 0], (v) => obj(read(v))[key]);
  }
}

export async function decoration(ed: Mounted, name: string, read: (v: unknown) => unknown) {
  const at = () => obj(read(ed.value()));
  await color(ed, `${name} ${style.fill}`, (v) => obj(read(v))["color"]);
  for (const kind of ["linear", "radial", "sweep", "none"]) {
    await select(style.gradient, style.gradientKind(kind));
    expect(obj(at()["gradient"])["kind"]).toBe(kind === "none" ? undefined : kind);
  }
  await select(style.gradient, style.gradientKind("linear"));
  for (const direction of ["across", "diagonal", "rising", "down"]) {
    await select(style.direction, style.directionName(direction));
    expect(labelled(style.direction, "[role=combobox]").textContent).toContain(style.directionName(direction));
  }
  await color(ed, style.from, (v) => (obj(obj(read(v))["gradient"])["colors"] as unknown[] | undefined)?.[0], {
    $token: "color.primary",
  });
  await color(ed, style.to, (v) => (obj(obj(read(v))["gradient"])["colors"] as unknown[] | undefined)?.[1], {
    $token: "color.tertiary",
  });
  await select(style.gradient, style.gradientKind("none"));
  const flip = async (row: string) => {
    const found = all(".deco-row").find((r) => r.querySelector(".deco-label")?.textContent === row);
    click(found?.querySelector("[role=switch]") as HTMLElement);
    await settle();
  };
  await flip(style.circle);
  expect(at()["shape"]).toBe("circle");
  await flip(style.circle);
  expect(at()["shape"]).toBeUndefined();
  for (const n of [8, 0]) {
    type(labelled(style.radius, "input"), String(n));
    expect(at()["borderRadius"]).toEqual({ all: n });
  }
  await flip(style.eachCorner);
  for (const corner of ["topLeft", "topRight", "bottomRight", "bottomLeft"]) {
    await numberField(
      ed,
      style.corner(corner),
      [6, 0],
      (v) => obj(obj(obj(read(v))["borderRadius"])[corner])["circular"],
    );
  }
  await flip(style.eachCorner);
  const width = `${style.border} ${style.width}`;
  type(labelled(width, "input"), "2");
  expect(obj(obj(at()["border"])["all"])["width"]).toBe(2);
  await color(ed, `${style.border} ${style.fill}`, (v) => obj(obj(obj(read(v))["border"])["all"])["color"]);
  type(labelled(width, "input"), "0");
  expect(at()["border"]).toBeUndefined();
  for (const level of ["1", "2", "3", "4", "6", "8", "12", "none"]) {
    await select(style.shadow, style.elevation(level));
    expect(labelled(style.shadow, "[role=combobox]").textContent).toContain(style.elevation(level));
    expect(at()["boxShadow"] === undefined).toBe(level === "none");
  }
}

export async function textStyle(ed: Mounted, name: string, read: (v: unknown) => unknown) {
  const at = () => obj(read(ed.value()));
  const presets = await openSelect(style.textPreset);
  expect(presets.length).toBeGreaterThan(15);
  await pickOpen(style.typeRole("bodyLarge"));
  expect(at()["$token"]).toBe("typography.bodyLarge");
  await select(style.textPreset, "type.headline");
  expect(at()["$token"]).toBe("type.headline");
  await select(style.textPreset, style.typeRole("custom"));
  expect(at()["$token"]).toBeUndefined();
  for (const [label, key] of [
    [style.size, "fontSize"],
    [style.tracking, "letterSpacing"],
    [style.lineHeight, "height"],
  ] as const) {
    for (const n of key === "letterSpacing" ? [1.5, 0, -0.5] : [18, 1.5]) {
      // The field takes no negative number: the minimum of a size is zero.
      type(labelled(label, "input"), String(n));
      expect(at()[key]).toBe(Math.max(0, n));
    }
  }
  for (const weight of ["100", "900", "400"]) {
    await select(style.weight, weight);
    expect(at()["fontWeight"]).toBe(`w${weight}`);
    expect(labelled(style.weight, "[role=combobox]").textContent).toContain(weight);
  }
  await color(ed, `${name} ${style.color}`, (v) => obj(read(v))["color"]);
  const italic = () =>
    all(".deco-row")
      .find((r) => r.querySelector(".deco-label")?.textContent === style.italic)
      ?.querySelector("[role=switch]") as HTMLElement;
  click(italic());
  await settle();
  expect(at()["fontStyle"]).toBe("italic");
  expect(italic().getAttribute("aria-checked")).toBe("true");
  click(italic());
  await settle();
  expect(at()["fontStyle"]).toBeUndefined();
  for (const line of ["underline", "lineThrough", "overline", "none"]) {
    await select(style.line, style.decoration(line));
    expect(at()["decoration"]).toBe(line === "none" ? undefined : line);
  }
}

export async function icon(ed: Mounted, name: string, read: (v: unknown) => unknown) {
  const trigger = () =>
    all(`button.color-field`).find((b) => b.getAttribute("aria-label")?.startsWith(`${style.pick(name)}:`));
  click(trigger() as HTMLElement);
  await settle(5);
  for (const set of ["cupertino", "material"] as const) {
    click(named("button.icon-set", style.iconSet(set)));
    await settle();
    click(labelled("home", "button.icon-chip"));
    expect(read(ed.value())).toEqual({ name: "home", set });
    expect(trigger()?.textContent).toContain("home");
  }
  type(labelled(style.iconSearch, "input"), "star");
  click(labelled("star", "button.icon-chip"));
  expect(obj(read(ed.value()))["name"]).toBe("star");
  click(named("button.color-clear", style.clear));
  expect(read(ed.value())).toBeUndefined();
  type(labelled(style.iconSearch, "input"), "");
  click(named("button.icon-set", style.iconSet("material")));
  click(labelled("home", "button.icon-chip"));
  click(trigger() as HTMLElement);
  await settle();
}

export async function image(ed: Mounted, name: string, read: (v: unknown) => unknown) {
  const trigger = () =>
    all(`button.color-field`).find((b) => b.getAttribute("aria-label")?.startsWith(`${style.pick(name)}:`));
  click(trigger() as HTMLElement);
  await settle(5);
  click(named("button.icon-set", style.imageSource("url")));
  await settle();
  type(labelled(style.imageSource("url"), "input"), "https://example.com/a.png");
  blur(labelled(style.imageSource("url"), "input"));
  expect(read(ed.value())).toEqual({ url: "https://example.com/a.png" });
  click(named("button.color-clear", style.clear));
  expect(read(ed.value())).toBeUndefined();
  click(named("button.icon-set", style.imageSource("asset")));
  await settle();
  for (let i = 0; i < 100 && all("button.image-chip").length === 0; i += 1) {
    await settle(5);
  }
  click(labelled("images/logo.png", "button.image-chip"));
  expect(read(ed.value())).toEqual({ asset: { $asset: ASSET } });
  click(trigger() as HTMLElement);
  await settle();
}
