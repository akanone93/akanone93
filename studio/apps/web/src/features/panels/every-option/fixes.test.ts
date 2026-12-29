// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** What the sweep found, each in one quick case. */

import { describe, expect, test } from "bun:test";
import { addStepRecipe, buildCatalogue } from "../../action-graph/graph-model.ts";
import { baseTypes, emptyDefault } from "../../state-designer/state-model.ts";
import { bindFieldRecipe } from "../forms-model.ts";
import { styleMessages } from "../style.messages.ts";
import { emptyValue } from "../value-defaults.ts";
import { all, click, i18n, labelled, mount, settle, type } from "./harness.tsx";
import { KEY, page, validator } from "./validator.ts";

const style = styleMessages(i18n);
const offersToken = () => all(`[aria-label="${style.bindToken("v")}"]`).length > 0;

describe("[STU-062] what an editor offers, the compiler accepts", () => {
  test("a dimension token is offered for a length only, within the descriptor's bounds (E-A-p2-01, 02)", async () => {
    for (const [type, limits, offered] of [
      ["double", undefined, true],
      ["double", { min: 0 }, true],
      ["int", undefined, false],
      ["duration", undefined, false],
      ["double", { min: 0, max: 1 }, false],
      ["double", { min: 80 }, false],
    ] as const) {
      await mount(type, "v", undefined, false, limits);
      expect([type, limits, offersToken()]).toEqual([type, limits, offered]);
    }
  });

  test("a negative duration is written as none (E-A-p2-03)", async () => {
    const ed = await mount("duration", "v");
    type(labelled("v", "input"), "-3");
    expect(ed.value()).toBe(0);
  });

  test("a new list entry starts as a value of its type (E-A-p2-06)", async () => {
    for (const [type, entry] of [
      ["list<BarcodeFormat>", emptyValue("BarcodeFormat")],
      ["list<list<string>>", []],
    ] as const) {
      const ed = await mount(type, "v");
      click(all("button.prop-add")[0] as HTMLElement);
      expect([type, ed.value()]).toEqual([type, [entry]]);
      expect(entry).not.toBe("");
    }
  });

  test("a value type is written with every field it needs (E-A-p2-04)", async () => {
    for (const [type_, field, text, written] of [
      ["money", "v.amount", "12.50", { amount: "12.50", currency: "EUR" }],
      ["LatLng", "v.lat", "1.5", { lat: 1.5, lng: 0 }],
    ] as const) {
      const ed = await mount(type_, "v");
      type(labelled(field, "input"), text);
      expect([type_, ed.value()]).toEqual([type_, written]);
    }
    const list = await mount("list<MapPolyline>", "v");
    click(all("button.prop-add")[0] as HTMLElement);
    expect(list.value()).toEqual([{ points: [] }]);
  });

  test("clearing a gradient's colour leaves no hole in it (E-A-p2-05)", async () => {
    const ed = await mount("BoxDecoration", "v", { gradient: { kind: "radial", colors: ["#000000", "#FFFFFF"] } });
    click(
      all("button.color-field").find((b) =>
        b.getAttribute("aria-label")?.startsWith(style.pick(style.from)),
      ) as HTMLElement,
    );
    await settle();
    click(all("button.color-clear")[0] as HTMLElement);
    expect(ed.value()).toEqual({ gradient: { kind: "radial", colors: [{ $token: "color.primary" }, "#FFFFFF"] } });
  });

  test("a text whose pattern lists its words is chosen, not typed (E-A-p2-08)", async () => {
    const ed = await mount("string", "v", undefined, false, { pattern: "^(svg|png)$" });
    click(labelled("v").querySelector('[aria-label="png"]') as HTMLElement);
    await settle();
    expect(ed.value()).toBe("png");
  });

  test("a map is edited as names and values, not typed as text (E-A-p2-07)", async () => {
    const ed = await mount("map<string,bool>?", "v");
    click(all("button.prop-add")[0] as HTMLElement);
    await settle();
    expect(ed.value()).toEqual({ key1: false });
    click(labelled("v.key1", "[role=switch]"));
    await settle();
    expect(ed.value()).toEqual({ key1: true });
  });

  test("a new destination has an icon the set holds (E-A-p2-09)", async () => {
    const ed = await mount("list<Destination>", "v");
    click(all("button.prop-add")[0] as HTMLElement);
    expect(ed.value()).toEqual([{ label: "", icon: { name: "circle", set: "material" } }]);
  });

  test("a text field bound to a form field has no findings (E-A-d1-07, E-A-L15) [STA-020]", async () => {
    const id = "01e0c450-6c00-7000-8000-0000000000aa";
    const label = { $t: KEY };
    for (const [type_, props] of [
      ["TextField", { decoration: { labelText: label } }],
      ["SecureTextField", { label }],
    ] as const) {
      const fields = [{ name: "name", type: "string", initial: "" }];
      const doc = { ...page([{ id, type: type_, props }]), forms: [{ id: KEY, name: "signup", fields }] };
      bindFieldRecipe(id, "signup", "name")(doc);
      expect(doc.root.children[0]).toHaveProperty(["props", "value"], { $expr: "page.signup.values.name" });
      const found = (await validator()).validate(doc).filter((p) => p.path !== "/root");
      expect(found.map((p) => `${p.code} ${p.path} ${p.message}`)).toEqual([]);
    }
  });

  test("a step just added reports each required input it still needs (E-A-L12) [STU-065]", async () => {
    const id = "01e0c450-6c00-7000-8000-0000000000ab";
    const doc = page([{ id, type: "TextButton", children: [] }]);
    const catalogue = buildCatalogue();
    const at = { kind: "inline", path: "", nodeId: id, event: "onPressed" } as const;
    const added = ["dbUpsert", "dbUpdate", "dbDelete", "kvSet", "kvGet"].flatMap((key) =>
      catalogue.filter((c) => c.key === key),
    );
    expect(added).toHaveLength(5);
    for (const [i, entry] of added.entries()) {
      addStepRecipe(at, entry, `s${i}`, catalogue)(doc);
    }
    const found = (await validator()).validate(doc).filter((p) => p.message.includes("needs input"));
    for (const [i, entry] of added.entries()) {
      expect(found.filter((p) => p.path.endsWith(`/steps/${i}`)).map((p) => p.message)).toContain(
        `action ${entry.action} needs input "key"`,
      );
    }
  });

  test("the default a new or retyped value starts with is one of its type (E-A-f4-01, E-A-w1-08) [SCH-010]", async () => {
    // An asset and a route are always ones the app holds: they have no empty value.
    const types = baseTypes.filter((t) => t !== "asset" && t !== "route");
    const fields = types.map((type) => ({ name: type, type, initial: emptyDefault(type) }));
    const doc = { ...page([]), forms: [{ id: KEY, name: "all", fields }] };
    const found = (await validator()).validate(doc).filter((p) => p.path.startsWith("/forms"));
    expect(found.map((p) => `${p.path} ${p.message}`)).toEqual([]);
  });
});
