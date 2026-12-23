// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Problem } from "@plux/validator";
import { useEffect, useMemo, useState } from "react";
import { jsonEqual } from "../editor/json-patch.ts";
import { graphsOf } from "../panels/page-settings-model.ts";
import type { DataSourceOverlayProps } from "./data-source-overlay.tsx";
import type { DesignerMessages } from "./designers.messages.ts";
import type { SourceMessages } from "./source.messages.ts";
import { SECRET_HEADER } from "./source-context.tsx";
import {
  type DesignerDocument,
  findDocument,
  hasErrors,
  isObject,
  type Json,
  useApply,
  useCheck,
  useDocumentValue,
} from "./use-document.ts";
import { useSourceCheck } from "./use-source-check.ts";
import {
  type Addresses,
  addAddresses,
  type Handlers,
  handlersOf,
  useSourceEditor,
  withAddresses,
  withDomains,
  withHandlers,
} from "./use-source-editor.ts";
import { uuid7 } from "./uuid7.ts";

/** The app document with the variables it does not have yet added; a variable it has is kept as it is. */
export function withVariables(base: Json, variables: readonly Json[]): Json {
  const have = Array.isArray(base["variables"]) ? (base["variables"] as unknown[]) : [];
  const names = new Set(have.filter(isObject).map((v) => v["name"]));
  return { ...base, variables: [...have, ...variables.filter((v) => !names.has(v["name"]))] };
}

/** The draft of the plugin document: its data sources, and the types an import added, over the document. */
export function draftDocument(base: Json, sources: readonly Json[], types: readonly Json[]): Json {
  const next: Json = { ...base };
  if (sources.length > 0 || "dataSources" in base) {
    next["dataSources"] = sources;
  }
  if (types.length > 0) {
    const have = Array.isArray(base["types"]) ? (base["types"] as unknown[]) : [];
    const names = new Set(have.filter(isObject).map((t) => t["name"]));
    next["types"] = [...have, ...types.filter((t) => !names.has(t["name"]))];
  }
  return next;
}

/** What the designer has not applied yet: the plugin's sources, and what goes to the plugin and the app with them. */
function useStaged(open: boolean, value: Json | undefined) {
  const [sources, setSources] = useState<Json[]>([]);
  const [types, setTypes] = useState<Json[]>([]);
  const [variables, setVariables] = useState<Json[]>([]);
  const [addresses, setAddresses] = useState<Addresses>({});
  const [domains, setDomains] = useState<readonly string[]>([]);
  const [handlers, setHandlers] = useState<Handlers>({});
  const [selected, setSelected] = useState(0);
  const seed = Array.isArray(value?.["dataSources"]) ? (value["dataSources"] as unknown[]).filter(isObject) : [];
  // biome-ignore lint/correctness/useExhaustiveDependencies: the draft is seeded when the overlay opens
  useEffect(() => {
    if (open) {
      setSources(structuredClone(seed));
      setTypes([]);
      setVariables([]);
      setAddresses({});
      setDomains([]);
      setHandlers(handlersOf(value));
      setSelected(0);
    }
  }, [open]);
  return {
    sources,
    setSources,
    types,
    setTypes,
    variables,
    setVariables,
    addresses,
    setAddresses,
    domains,
    setDomains,
    handlers,
    setHandlers,
    selected,
    setSelected,
  };
}

/** The plugin's action graphs, which a source's events can run. */
function graphsIn(documents: readonly DesignerDocument[] | undefined): ReturnType<typeof graphsOf> {
  const texts = (documents ?? []).filter((doc) => doc.path.endsWith(".graph.json"));
  return graphsOf(
    texts.map((doc): { readonly path: string; readonly json: unknown } => {
      try {
        return { path: doc.path, json: JSON.parse(new TextDecoder().decode(doc.content)) };
      } catch {
        return { path: doc.path, json: undefined }; // the validator reports the document
      }
    }),
  );
}

/** What only the compiler finds, for the draft's sources: the rest of the plugin has its own editors. */
const aboutSources = (p: Problem): boolean =>
  p.path.startsWith("/dataSources") || p.path.startsWith("/triggers/dataSources");

const sameProblem = (a: Problem, b: Problem): boolean =>
  a.code === b.code && a.path === b.path && a.message === b.message;

/** The first free lowerCamelCase name: the compiler refuses any other shape (PLX-1005). */
function freshName(sources: readonly Json[]): string {
  const taken = new Set(sources.map((s) => s["name"]));
  let n = sources.length + 1;
  while (taken.has(`source${n}`)) {
    n += 1;
  }
  return `source${n}`;
}

/** The designer's draft: its sources, what the validator and the compiler say about it, and how it is applied. */
export function useSourceDraft(props: DataSourceOverlayProps, m: DesignerMessages, sm: SourceMessages) {
  const { path, value } = useDocumentValue(props.documents, "plugin.json");
  const { canEdit, apply: applyPlugin } = useApply(path, "data-sources");
  const appPath = findDocument(props.appDocuments, "app.json")?.path;
  const applyApp = useApply(appPath, "app-variables", props.app);
  const { value: appValue } = useDocumentValue(props.appDocuments, "app.json", props.app);
  const d = useStaged(props.open, value);
  const next = useMemo(
    () =>
      value === undefined
        ? undefined
        : withHandlers(withDomains(draftDocument(value, d.sources, d.types), d.domains), value, d.handlers),
    [value, d.sources, d.types, d.domains, d.handlers],
  );
  const nextApp = useMemo(
    () => (appValue === undefined ? undefined : withAddresses(withVariables(appValue, d.variables), d.addresses)),
    [appValue, d.variables, d.addresses],
  );
  const check = useCheck(props.open, path, next, props.validatePage);
  const changed = next !== undefined && !jsonEqual(next, value);
  const found = useSourceCheck(props.open, path, next, nextApp, props.checkPlugin).filter(aboutSources);
  const secret = found.some((p) => p.code === SECRET_HEADER);
  const staged =
    nextApp === undefined
      ? d.variables.length > 0 || Object.keys(d.addresses).length > 0
      : !jsonEqual(nextApp, appValue);
  const variablesBlocked = staged && (!applyApp.canEdit || appValue === undefined);
  const canApply = canEdit && (changed || staged) && !variablesBlocked && !hasErrors(check) && !secret;
  const [note, setNote] = useState("");
  // biome-ignore lint/correctness/useExhaustiveDependencies: a note belongs to the draft it was made for
  useEffect(() => setNote(""), [d.sources, d.types]);
  const current = d.sources[d.selected];
  const add = () => {
    d.setSources((all) => [...all, { id: uuid7(), name: freshName(all), kind: "rest", type: "string", mock: "" }]);
    d.setSelected(d.sources.length);
  };
  const remove = () => {
    d.setSources((all) => all.filter((_, i) => i !== d.selected));
    d.setSelected(0);
  };
  const shape = check.state === "done" ? check.problems : [];
  const problems = [...shape, ...found.filter((p) => !shape.some((s) => sameProblem(s, p)))];
  const unready = found.filter((p) => p.severity === "error").length;
  const graphs = useMemo(() => graphsIn(props.documents), [props.documents]);
  const editor = useSourceEditor({
    source: current,
    index: d.selected,
    canEdit,
    m: sm,
    problems,
    plugin: next,
    app: nextApp,
    path,
    language: props.language,
    replace: (source) => d.setSources((all) => all.map((s, i) => (i === d.selected ? source : s))),
    addBaseUrl:
      applyApp.canEdit && appValue !== undefined
        ? (name, urls) => {
            d.setVariables(
              (all) => withVariables({ variables: all }, [{ name, type: "string" }])["variables"] as Json[],
            );
            d.setAddresses((all) => addAddresses(all, name, urls));
            setNote("");
          }
        : undefined,
    allowDomain: (host) => {
      d.setDomains((all) => [...all, host]);
      setNote("");
    },
    handlers: d.handlers,
    setHandlers: (of, handlers) => {
      d.setHandlers((all) => ({ ...all, [of]: handlers }));
      setNote("");
    },
    graphs,
  });
  const apply = () => {
    if (next === undefined) {
      return;
    }
    applyPlugin(next);
    if (staged) {
      if (nextApp !== undefined) {
        applyApp.apply(nextApp);
      }
      d.setVariables([]);
      d.setAddresses({});
    }
    d.setTypes((all) => (all.length === 0 ? all : []));
    d.setDomains((all) => (all.length === 0 ? all : []));
    setNote(m.applied);
  };
  const addImported = (answer: {
    readonly dataSources: readonly Json[];
    readonly types: readonly Json[];
    readonly variables: readonly Json[];
  }) => {
    const known = new Set(d.sources.map((s) => s["id"]));
    d.setSources((all) => [...all, ...answer.dataSources.filter((s) => !known.has(s["id"]))]);
    d.setTypes((all) => [...all, ...answer.types]);
    d.setVariables((all) => withVariables({ variables: all }, answer.variables)["variables"] as Json[]);
  };
  return {
    canEdit,
    sources: d.sources,
    current,
    selected: d.selected,
    select: d.setSelected,
    editor,
    check,
    problems,
    /** A header carries a credential, which is never saved (DAT-003). */
    secret,
    unready,
    changed,
    unapplied: changed || staged,
    variablesBlocked,
    canApply,
    note,
    add,
    remove,
    addImported,
    apply,
  };
}
