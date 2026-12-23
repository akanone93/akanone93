// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import { stateTypes, stateValue } from "./state-values.ts";

const plugin = {
  state: [
    { id: "1", name: "lightsOn", type: "bool" },
    { id: "2", name: "mood", type: "Mood" },
  ],
  types: [
    { name: "Mood", enum: ["calm", "loud"] },
    { name: "Room", fields: [{ name: "title", type: "string" }] },
  ],
};
const page = {
  state: [{ id: "3", name: "count", type: "int" }],
  forms: [{ id: "f", name: "signUp", fields: [{ name: "age", type: "int" }] }],
};
const app = { state: [{ id: "4", name: "name", type: "string" }] };

describe("[STU-065] [ACT-001] the value a Set state action writes (E-A-x1-01)", () => {
  test("a path's type comes from the state its scope declares, a form's fields included", () => {
    const types = stateTypes({ plugin, page, app });
    expect(types.get("plugin.lightsOn")).toEqual({ type: "bool" });
    expect(types.get("plugin.mood")).toEqual({ type: "Mood", members: ["calm", "loud"] });
    expect(types.get("page.count")).toEqual({ type: "int" });
    expect(types.get("page.signUp.values.age")).toEqual({ type: "int" });
    expect(types.get("page.signUp.touched.age")).toEqual({ type: "bool" });
    expect(types.get("app.name")).toEqual({ type: "string" });
    expect(types.get("plugin.count")).toBeUndefined();
    expect(stateTypes({}).size).toBe(0);
  });

  test.each([
    ["bool", "true", true],
    ["bool?", "false", false],
    ["int", "12", 12],
    ["int", "-3", -3],
    ["double", "1.5", 1.5],
    ["duration", "300", 300],
    // Text stays text, whatever it looks like; an amount written exactly is a string (SCH-010).
    ["string", "12", "12"],
    ["string", "true", "true"],
    ["string", "event ?? false", "event ?? false"],
    ["route", "home", "home"],
    ["decimal", "12.50", "12.50"],
    ["date", "2026-12-23", "2026-12-23"],
    ["dateTime", "2026-12-23T10:00:00Z", "2026-12-23T10:00:00Z"],
    ["color", "#FF0000", "#FF0000"],
    ["money", '{"amount": "1.50", "currency": "EUR"}', { amount: "1.50", currency: "EUR" }],
    ["list<int>", "[1, 2]", [1, 2]],
    ["map<string, int>", '{"a": 1}', { a: 1 }],
    ["Room", '{"title": "Hall"}', { title: "Hall" }],
    ["int?", "null", null],
  ])("a %s entry takes %s as a literal", (type, text, value) => {
    expect(stateValue({ type }, text)).toEqual(value);
  });

  test.each([
    ["bool", "event ?? false"],
    ["bool", "!plugin.lightsOn"],
    ["bool", "1"],
    ["int", "plugin.count + 1"],
    ["int", "1.5"],
    ["int", "99999999999999999999"],
    ["int", "null"],
    ["double", "event"],
    ["duration", "-1"],
    ["decimal", "event"],
    ["date", "now()"],
    ["color", "event"],
    ["money", 'money(plugin.price, "EUR")'],
    ["money", "12"],
    ["list<int>", "event"],
    ["list<int>", '{"a": 1}'],
    ["Room", "item"],
    ["asset", "event"],
  ])("what is not a literal of a %s entry, %s, is an expression", (type, text) => {
    expect(stateValue({ type }, text)).toEqual({ $expr: text });
  });

  test("an enum entry takes one of its values as a literal, anything else as an expression", () => {
    const mood = { type: "Mood", members: ["calm", "loud"] };
    expect(stateValue(mood, "calm")).toBe("calm");
    expect(stateValue(mood, "Mood.calm")).toEqual({ $expr: "Mood.calm" });
  });

  test("an entry nobody declares keeps JSON as its value and any other text as text", () => {
    expect(stateValue(undefined, "3")).toBe(3);
    expect(stateValue(undefined, "hello")).toBe("hello");
  });
});
