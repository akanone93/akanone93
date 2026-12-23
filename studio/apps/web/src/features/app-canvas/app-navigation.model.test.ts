// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { describe, expect, test } from "bun:test";
import type { LoadedDoc } from "../safety/index.ts";
import {
  editNavigation,
  hostFault,
  keyFault,
  labelAs,
  labelKind,
  listOf,
  newShell,
  newTab,
  pathFault,
  readNavigation,
  schemeFault,
  targetsOf,
  translationsOf,
} from "./app-navigation.model.ts";

const doc = (kind: string, json: object, pluginId = ""): LoadedDoc => ({
  pluginId,
  path: `${kind}.json`,
  kind,
  revision: 1,
  json,
});
const docs = [
  doc("translationKeys", { kind: "translationKeys", keys: [{ id: "k1", key: "tabs.home" }] }),
  doc("translations", { kind: "translations", locale: "en", messages: { k1: "Start" } }),
  doc("translations", { kind: "translations", locale: "de", messages: { k1: "Anfang" } }),
  doc("plugin", { key: "travel", name: "Travel" }, "T"),
  doc("page", { route: "place", title: "Place", params: [{ name: "name", type: "string" }] }, "T"),
  doc("page", { route: "home", title: { $t: "k1" } }, "T"),
];

describe("[NAV-008] the forms of a deep link's values, as app.schema.json has them", () => {
  test("a path starts with a slash, names parameters in braces and leaves /p/ alone", () => {
    expect(pathFault("/places/{name}", [])).toBeUndefined();
    expect(pathFault("places", [])).toBe("form");
    expect(pathFault("/places/{Name}", [])).toBe("form");
    expect(pathFault("/places/", [])).toBe("form");
    expect(pathFault("/p/home", [])).toBe("reserved");
    expect(pathFault("/p", [])).toBe("reserved");
    expect(pathFault("/pay", [])).toBeUndefined();
    expect(pathFault("/pay", ["/pay"])).toBe("taken");
  });

  test("a host is a lower-case domain, a scheme is not http or https, a key is a slug", () => {
    expect(hostFault("app.example.com", [])).toBeUndefined();
    expect(hostFault("https://example.com", [])).toBe("form");
    expect(hostFault("localhost", [])).toBe("form");
    expect(hostFault("a.example", ["a.example"])).toBe("taken");
    expect(schemeFault("plux-travel", [])).toBeUndefined();
    expect(schemeFault("https", [])).toBe("reserved");
    expect(schemeFault("1x", [])).toBe("form");
    expect(keyFault("main", ["main"])).toBe("taken");
    expect(keyFault("Main tab", [])).toBe("form");
  });
});

describe("[NAV-005] [NAV-006] [NAV-011] the app's navigation as the form reads and writes it", () => {
  test("reads what is there, with each entry's place in the document", () => {
    expect(readNavigation(undefined)).toEqual({ notFound: "", hosts: [], schemes: [], routes: [], shells: [] });
    const nav = readNavigation({
      navigation: {
        notFound: "lost",
        deepLinks: { hosts: ["a.example"], routes: ["broken", { path: "/x", route: "home" }] },
        shells: [{ key: "main", tabs: [{ key: "a", label: "A", icon: { name: "home" }, initialRoute: "home" }] }],
      },
    });
    expect(nav.routes).toEqual([{ at: 1, path: "/x", route: "home" }]);
    expect(nav.shells[0]?.tabs[0]).toEqual({ at: 0, key: "a", label: "A", icon: { name: "home" }, route: "home" });
  });

  test("an edit leaves no empty list or object, and nothing else changes", () => {
    const app: Record<string, unknown> = { key: "travel", navigation: { "x-note": 1 } };
    editNavigation(app, (nav) => void listOf(nav, "hosts").push("a.example"));
    expect(app["navigation"]).toEqual({ "x-note": 1, deepLinks: { hosts: ["a.example"] } });
    editNavigation(app, (nav) => void listOf(nav, "hosts").pop());
    expect(app["navigation"]).toEqual({ "x-note": 1 });
    const empty: Record<string, unknown> = {};
    editNavigation(empty, (nav) => void listOf(nav, "shells"));
    expect(empty).toEqual({});
  });

  test("pages come by title in the default language, then native screens; tabs take the page's title and route", () => {
    const words = translationsOf(docs, "en");
    const targets = targetsOf(docs, ["native-profile", "home"], words);
    expect(targets.map((t) => [t.route, t.page?.title, t.params])).toEqual([
      ["place", "Place", ["name"]],
      ["home", "Start", []],
      ["native-profile", undefined, []],
    ]);
    const shell = newShell(["main"], targets);
    expect(shell).toMatchObject({
      key: "main-2",
      tabs: [
        { key: "home", label: { $t: "k1" }, initialRoute: "home" },
        { key: "native-profile", label: "native-profile", initialRoute: "native-profile" },
      ],
    });
    expect(newShell([], targets.slice(0, 1))).toBeUndefined();
    // An expression reads the page's own parameters, which a tab has not: the tab shows the route name.
    const bound = doc("page", { route: "detail", title: { $expr: "params.name" } }, "T");
    expect(targetsOf([bound], [], words)[0]?.label).toBe("detail");
    const read = readNavigation({ navigation: { shells: [shell] } }).shells[0];
    expect(read === undefined ? undefined : newTab(read, targets)).toMatchObject({ key: "place", label: "Place" });
    expect(read === undefined ? undefined : newTab(read, targets.slice(1, 2))).toMatchObject({ key: "home-2" });
  });

  test("a label changes kind and keeps the text it shows", () => {
    const words = translationsOf(docs, "en");
    expect(["Start", { $t: "k1" }, { $expr: "flags.x" }].map(labelKind)).toEqual(["text", "translation", "expression"]);
    expect(labelAs("translation", "Start", words)).toEqual({ $t: "k1" });
    expect(labelAs("text", { $t: "k1" }, words)).toBe("Start");
    expect(labelAs("expression", { $t: "k1" }, words)).toEqual({ $expr: '"Start"' });
  });
});
