// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * `app.json` › `navigation` as the App navigation form reads and writes it (ADR-0040): the not-found page (NAV-011),
 * the links the app answers (NAV-008) and its tabbed shells (NAV-005, NAV-006). The forms a value may have are those
 * of `app.schema.json`, checked before a value is written because the server refuses a document that breaks them; what
 * the compiler finds in a document that has them is shown beside its field.
 */

import type { Problem } from "@plux/validator";
import { isObject, type Json } from "../designers/use-document.ts";
import { readKeys, readMessages } from "../localisation/l10n-model.ts";
import { uniqueName } from "../plugin-canvas/screens.ts";
import type { LoadedDoc } from "../safety/index.ts";

/** An entry of a list, with its place in the document, which findings and edits name. */
interface Placed {
  readonly at: number;
}

export interface LinkRoute extends Placed {
  readonly path: string;
  readonly route: string;
}

export interface ShellTab extends Placed {
  readonly key: string;
  readonly label: unknown;
  readonly icon: unknown;
  readonly route: string;
}

export interface Shell extends Placed {
  readonly key: string;
  readonly tabs: readonly ShellTab[];
}

export interface Navigation {
  readonly notFound: string;
  readonly hosts: readonly string[];
  readonly schemes: readonly string[];
  readonly routes: readonly LinkRoute[];
  readonly shells: readonly Shell[];
}

const text = (v: unknown): string => (typeof v === "string" ? v : "");
const strings = (v: unknown): string[] => (Array.isArray(v) ? v.filter((x) => typeof x === "string") : []);
const objects = (v: unknown): (Json & Placed)[] =>
  Array.isArray(v) ? v.flatMap((x, at) => (isObject(x) ? [{ ...x, at }] : [])) : [];

/** The navigation of the app document, empty where it says nothing. */
export function readNavigation(app: Json | undefined): Navigation {
  const nav = isObject(app?.["navigation"]) ? app["navigation"] : {};
  const links = isObject(nav["deepLinks"]) ? nav["deepLinks"] : {};
  return {
    notFound: text(nav["notFound"]),
    hosts: strings(links["hosts"]),
    schemes: strings(links["schemes"]),
    routes: objects(links["routes"]).map((r) => ({ at: r.at, path: text(r["path"]), route: text(r["route"]) })),
    shells: objects(nav["shells"]).map((s) => ({
      at: s.at,
      key: text(s["key"]),
      tabs: objects(s["tabs"]).map((t) => ({
        at: t.at,
        key: text(t["key"]),
        label: t["label"],
        icon: t["icon"],
        route: text(t["initialRoute"]),
      })),
    })),
  };
}

/** A page or a native screen the navigation can open, by its route name. */
export interface Target {
  readonly route: string;
  /** The page's plugin and title; undefined for a native screen. */
  readonly page?: { readonly plugin: string; readonly title: string } | undefined;
  /** The label of a tab that opens it: the page's title, or its text where an expression over the page makes it. */
  readonly label: unknown;
  readonly params: readonly string[];
}

/** The app's translation keys with their text in its default language, for labels. */
export interface Translation {
  readonly id: string;
  readonly key: string;
  readonly text: string;
}

export function translationsOf(docs: readonly LoadedDoc[], locale: string): Translation[] {
  const messages = docs.find((d) => d.kind === "translations" && isObject(d.json) && d.json["locale"] === locale);
  const texts = readMessages(messages?.json);
  return docs
    .filter((d) => d.kind === "translationKeys")
    .flatMap((d) => readKeys(d.json))
    .map((k) => ({ id: k.id, key: k.key, text: texts[k.id] ?? "" }))
    .sort((a, b) => a.key.localeCompare(b.key, "en"));
}

/** The text a literal or translated value shows; the key of a translation without a text. */
export function shownText(value: unknown, translations: readonly Translation[]): string {
  const id = isObject(value) ? value["$t"] : undefined;
  const found = translations.find((t) => t.id === id);
  return typeof value === "string" ? value : found === undefined ? "" : found.text === "" ? found.key : found.text;
}

/** Every page of the app by plugin and title, then its native screens. */
export function targetsOf(
  docs: readonly LoadedDoc[],
  nativeRoutes: readonly string[],
  translations: readonly Translation[],
): Target[] {
  const plugins = new Map(
    docs.flatMap((d) =>
      d.kind === "plugin" && isObject(d.json) ? [[d.pluginId, text(d.json["name"]) || text(d.json["key"])]] : [],
    ),
  );
  const pages = docs.flatMap((d) => {
    const json = d.kind === "page" && isObject(d.json) ? d.json : undefined;
    const route = text(json?.["route"]);
    if (json === undefined || route === "") {
      return [];
    }
    const title = shownText(json["title"], translations) || route;
    return [
      {
        route,
        page: { plugin: plugins.get(d.pluginId) ?? "", title },
        label: labelKind(json["title"]) === "translation" ? json["title"] : title,
        params: objects(json["params"]).map((p) => text(p["name"])),
      },
    ];
  });
  const named = new Set(pages.map((p) => p.route));
  return [
    ...pages.sort(
      (a, b) => a.page.plugin.localeCompare(b.page.plugin) || a.page.title.localeCompare(b.page.title) || 0,
    ),
    ...nativeRoutes.filter((r) => !named.has(r)).map((r) => ({ route: r, label: r, params: [] })),
  ];
}

/** Changes the navigation of the app document's draft, leaving no empty list or object behind. */
export function editNavigation(draft: Json, recipe: (nav: Json) => void): void {
  const nav = isObject(draft["navigation"]) ? draft["navigation"] : {};
  recipe(nav);
  const links = nav["deepLinks"];
  if (isObject(links)) {
    for (const name of ["hosts", "schemes", "routes"]) {
      dropEmpty(links, name);
    }
    dropEmpty(nav, "deepLinks");
  }
  dropEmpty(nav, "shells");
  if (Object.keys(nav).length === 0) {
    delete draft["navigation"];
  } else if (draft["navigation"] !== nav) {
    draft["navigation"] = nav;
  }
}

function dropEmpty(of: Json, name: string): void {
  const v = of[name];
  if ((Array.isArray(v) && v.length === 0) || (isObject(v) && Object.keys(v).length === 0)) {
    delete of[name];
  }
}

/** A list of the navigation's draft, made when there is none: `shells`, or one of the deep links'. */
export function listOf(nav: Json, name: "shells" | "hosts" | "schemes" | "routes"): unknown[] {
  let owner = nav;
  if (name !== "shells") {
    if (!isObject(nav["deepLinks"])) {
      nav["deepLinks"] = {};
    }
    owner = nav["deepLinks"] as Json;
  }
  if (!Array.isArray(owner[name])) {
    owner[name] = [];
  }
  return owner[name] as unknown[];
}

/** The document of a tab for a page: its key the page's route name, its label the page's title. */
function tabFor(target: Target, taken: readonly string[]): Json {
  const key = uniqueName(target.route.slice(0, KEY_LENGTH).replace(/-+$/, ""), new Set(taken));
  return { key, label: target.label, icon: { name: "circle", set: "material" }, initialRoute: target.route };
}

/** The pages a new tab opens, those without parameters first: a tab passes none. */
const tabTargets = (targets: readonly Target[]): readonly Target[] => [
  ...targets.filter((t) => t.params.length === 0),
  ...targets.filter((t) => t.params.length > 0),
];

/** A shell needs two tabs from the start (`minItems`), so a new one opens the first two pages. */
export function newShell(taken: readonly string[], targets: readonly Target[]): Json | undefined {
  const [first, second] = tabTargets(targets);
  if (first === undefined || second === undefined) {
    return undefined;
  }
  const one = tabFor(first, []);
  return { key: uniqueName("main", new Set(taken)), tabs: [one, tabFor(second, [text(one["key"])])] };
}

/** One more tab for a shell: the first page none of its tabs opens, else the first page. */
export function newTab(shell: Shell, targets: readonly Target[]): Json | undefined {
  const opened = new Set(shell.tabs.map((t) => t.route));
  const all = tabTargets(targets);
  const target = all.find((t) => !opened.has(t.route)) ?? all[0];
  return target === undefined
    ? undefined
    : tabFor(
        target,
        shell.tabs.map((t) => t.key),
      );
}

export type Fault = "form" | "reserved" | "taken";

/** `app.schema.json` › `deepLinks` and `common.schema.json` › `key`: the form of each value and its length. */
const PATH = /^(\/([A-Za-z0-9._~-]+|\{[a-z][a-zA-Z0-9]*\}))+$/;
const PATH_LENGTH = 512;
const HOST = /^[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)+$/;
const HOST_LENGTH = 253;
const SCHEME = /^[a-z][a-z0-9+.-]*$/;
const SCHEME_LENGTH = 64;
const KEY = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
const KEY_LENGTH = 64;

const faultOf = (ok: boolean, value: string, others: readonly string[]): Fault | undefined =>
  !ok ? "form" : others.includes(value) ? "taken" : undefined;

/** Why a link's path cannot be written: its form, or `/p/`, under which every page answers by its route name. */
export function pathFault(path: string, others: readonly string[]): Fault | undefined {
  if (path === "/p" || path.startsWith("/p/")) {
    return "reserved";
  }
  return faultOf(PATH.test(path) && path.length <= PATH_LENGTH, path, others);
}

export const hostFault = (host: string, others: readonly string[]): Fault | undefined =>
  faultOf(HOST.test(host) && host.length <= HOST_LENGTH, host, others);

/** Why a custom scheme cannot be written: its form, or `http` and `https`, which the hosts are for. */
export function schemeFault(scheme: string, others: readonly string[]): Fault | undefined {
  return scheme === "http" || scheme === "https"
    ? "reserved"
    : faultOf(SCHEME.test(scheme) && scheme.length <= SCHEME_LENGTH, scheme, others);
}

export const keyFault = (key: string, others: readonly string[]): Fault | undefined =>
  faultOf(KEY.test(key) && key.length <= KEY_LENGTH, key, others);

/** What a tab's label is: its text, a translated one, or the value of an expression. */
export type LabelKind = "text" | "translation" | "expression";

export const labelKind = (label: unknown): LabelKind =>
  isObject(label) && typeof label["$t"] === "string"
    ? "translation"
    : isObject(label) && typeof label["$expr"] === "string"
      ? "expression"
      : "text";

/** The label as another kind, keeping the text it shows where that kind can. */
export function labelAs(kind: LabelKind, label: unknown, translations: readonly Translation[]): unknown {
  const shown = shownText(label, translations);
  if (kind === "text") {
    return shown;
  }
  if (kind === "expression") {
    return { $expr: JSON.stringify(shown) };
  }
  const key = translations.find((t) => t.text === shown) ?? translations[0];
  return key === undefined ? label : { $t: key.id };
}

/** The findings on the value at `pointer` of `app.json`, or on a part of it. */
export const findingsAt = (problems: readonly Problem[], pointer: string): readonly Problem[] =>
  problems.filter((p) => p.path === pointer || p.path.startsWith(`${pointer}/`));
