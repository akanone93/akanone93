// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Problem } from "@plux/validator";
import { useMemo } from "react";
import { declaredVariables, environmentsOf } from "../app-canvas/app-variables.tsx";
import type { PxlLanguage } from "../problems/use-validation.ts";
import type { SourceMessages } from "./source.messages.ts";
import { type BaseUrl, type SourceEditor, sourcePxl } from "./source-context.tsx";
import { type Path, setAt } from "./source-model.ts";
import { typeDecls } from "./source-types.ts";
import { isObject, type Json } from "./use-document.ts";

/** The addresses a draft gives app variables, by environment key and then by variable. */
export type Addresses = Readonly<Record<string, Readonly<Record<string, string>>>>;

/** The draft's addresses with those of one variable; an environment whose address is left empty gets none. */
export function addAddresses(all: Addresses, name: string, urls: Readonly<Record<string, string>>): Addresses {
  const next: Record<string, Readonly<Record<string, string>>> = { ...all };
  for (const [key, url] of Object.entries(urls)) {
    if (url.trim() !== "") {
      next[key] = { ...next[key], [name]: url.trim() };
    }
  }
  return next;
}

/** The app document with the draft's addresses in its environments (DAT-003). */
export function withAddresses(app: Json, addresses: Addresses): Json {
  if (Object.keys(addresses).length === 0 || !Array.isArray(app["environments"])) {
    return app;
  }
  const environments = (app["environments"] as readonly unknown[]).map((env) => {
    const own = isObject(env) ? addresses[String(env["key"])] : undefined;
    return isObject(env) && own !== undefined
      ? { ...env, values: { ...(isObject(env["values"]) ? env["values"] : {}), ...own } }
      : env;
  });
  return { ...app, environments };
}

/** The plugin document with more domains it may reach (SEC-080). */
export function withDomains(plugin: Json, domains: readonly string[]): Json {
  if (domains.length === 0) {
    return plugin;
  }
  const capabilities = isObject(plugin["capabilities"]) ? plugin["capabilities"] : {};
  return {
    ...plugin,
    capabilities: { ...capabilities, networkDomains: [...new Set([...domainsOf(plugin), ...domains])] },
  };
}

export function domainsOf(plugin: Json | undefined): readonly string[] {
  const capabilities = plugin?.["capabilities"];
  const list = isObject(capabilities) ? capabilities["networkDomains"] : undefined;
  return Array.isArray(list) ? list.filter((d): d is string => typeof d === "string") : [];
}

/** The app variables that can hold a base URL — text, and not a secret — with the address each environment gives them. */
export function baseUrlsOf(app: Json | undefined): BaseUrl[] {
  const environments = environmentsOf(app);
  return [...declaredVariables(app)]
    .filter(([, v]) => v.type === "string" && !v.sensitive)
    .map(([name]) => ({
      name,
      urls: environments.map((e) => {
        const url = e.values[name];
        return { key: e.key, environment: e.name, url: typeof url === "string" && url !== "" ? url : undefined };
      }),
    }));
}

const objects = (v: unknown): readonly Json[] => (Array.isArray(v) ? v.filter(isObject) : []);

export interface SourceEditorInput {
  readonly source: Json | undefined;
  readonly index: number;
  readonly canEdit: boolean;
  readonly m: SourceMessages;
  readonly problems: readonly Problem[];
  /** The drafts of the two documents, with everything the designer has not applied yet. */
  readonly plugin: Json | undefined;
  readonly app: Json | undefined;
  readonly path: string | undefined;
  readonly language: PxlLanguage | undefined;
  readonly replace: (source: Json) => void;
  readonly addBaseUrl: SourceEditor["addBaseUrl"];
  readonly allowDomain: (host: string) => void;
}

/** The form's context for the selected source of the draft. */
export function useSourceEditor(input: SourceEditorInput): SourceEditor | undefined {
  const { source, index, plugin, app, path, language } = input;
  const types = useMemo(() => typeDecls(plugin, app), [plugin, app]);
  const baseUrls = useMemo(() => baseUrlsOf(app), [app]);
  if (source === undefined) {
    return undefined;
  }
  const at: Path = ["dataSources", index];
  return {
    source,
    at,
    canEdit: input.canEdit,
    m: input.m,
    problems: input.problems,
    replace: input.replace,
    set: (to, value) => {
      const next = setAt(source, to, value);
      input.replace(isObject(next) ? next : {});
    },
    types,
    collections: [...objects(plugin?.["collections"]), ...objects(app?.["collections"])],
    baseUrls,
    environments: environmentsOf(app),
    addBaseUrl: input.addBaseUrl,
    domains: domainsOf(plugin),
    allowDomain: input.allowDomain,
    pxl: (to) => sourcePxl(language, path, plugin, [...at, ...to]),
  };
}
