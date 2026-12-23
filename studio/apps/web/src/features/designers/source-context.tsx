// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { type Problem, scopeAt } from "@plux/validator";
import { createContext, useContext } from "react";
import type { PxlEditorSource } from "../panels/pxl-editor.tsx";
import type { PxlLanguage } from "../problems/use-validation.ts";
import type { SourceMessages } from "./source.messages.ts";
import { type Path, pointerOf, problemsAt, setAt } from "./source-model.ts";
import type { TypeDecl } from "./source-types.ts";
import type { Json } from "./use-document.ts";

/** An app variable that can hold a base URL, with the address each environment gives it (DAT-003). */
export interface BaseUrl {
  readonly name: string;
  readonly urls: readonly { readonly key: string; readonly environment: string; readonly url: string | undefined }[];
}

/** What the form's fields read and write: one data source of the draft, and the things of the app they offer. */
export interface SourceEditor {
  readonly source: Json;
  /** Where the source is in the plugin document, `["dataSources", index]`. */
  readonly at: Path;
  readonly canEdit: boolean;
  readonly m: SourceMessages;
  /** The compiler's and the validator's findings for the draft. */
  readonly problems: readonly Problem[];
  /** Writes a value at a path of the source; undefined removes it. */
  readonly set: (path: Path, value: unknown) => void;
  readonly replace: (source: Json) => void;
  readonly types: readonly TypeDecl[];
  readonly collections: readonly Json[];
  readonly baseUrls: readonly BaseUrl[];
  /** The environments of the app, to give a new base URL an address in each. */
  readonly environments: readonly { readonly key: string; readonly name: string }[];
  /** Gives an app variable, a new one too, an address in each environment, or takes it away; undefined while the app cannot be edited. */
  readonly addBaseUrl: ((name: string, urls: Readonly<Record<string, string | undefined>>) => void) | undefined;
  /** The domains the plugin may reach, and the way to add one (SEC-080). */
  readonly domains: readonly string[];
  readonly allowDomain: (host: string) => void;
  /** What the source's events run (ACT-002), by event; each is an action graph of the plugin or steps of its own. */
  readonly handlers: Json;
  /** Makes an event run an action graph, or nothing. */
  readonly setHandler: (event: string, graph: string | undefined) => void;
  /** The action graphs of the plugin. */
  readonly graphs: readonly { readonly id: string; readonly key: string }[];
  /** The language service for an expression at a path of the source; undefined without the validator module. */
  readonly pxl: (path: Path) => PxlEditorSource | undefined;
}

const SourceContext = createContext<SourceEditor | null>(null);
export const SourceProvider = SourceContext.Provider;

export function useSource(): SourceEditor {
  const v = useContext(SourceContext);
  if (v === null) {
    throw new Error("useSource outside the data source form");
  }
  return v;
}

/** What to say under a field: the first finding at its value, in Studio's words where the reason needs more than the compiler's. */
export function problemText(problems: readonly Problem[], m: SourceMessages): string | undefined {
  const first = problems.find((p) => p.severity === "error") ?? problems[0];
  return first?.code === SECRET_HEADER ? m.headerSecret : first?.message;
}

/** The compiler's code for a header that carries a credential (DAT-003). */
export const SECRET_HEADER = "PLX-1174";

/** The message for the value at a path of the source; `below` also takes the findings inside it. */
export function useProblem(path: Path, below = false): string | undefined {
  const { problems, at, m } = useSource();
  return problemText(problemsAt(problems, pointerOf([...at, ...path]), below), m);
}

/**
 * Where the language service gets the scope of an expression of a plugin's data source: the draft with an expression
 * at the path, whose site the validator reports with what it can read (PXL-007).
 */
export function sourcePxl(
  language: PxlLanguage | undefined,
  file: string | undefined,
  draft: Json | undefined,
  at: Path,
): PxlEditorSource | undefined {
  if (language === undefined || file === undefined || draft === undefined) {
    return undefined;
  }
  return {
    service: language.service,
    scope: async () => {
      const doc = setAt(draft, at, { $expr: "null" });
      return scopeAt(await language.sites(file, JSON.stringify(doc)), pointerOf(at));
    },
  };
}
