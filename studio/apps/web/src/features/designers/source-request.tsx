// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { ReactElement } from "react";
import { FieldGrid } from "../../components/editor-sheet.tsx";
import { BaseUrlField } from "./source-base-url.tsx";
import { useSource } from "./source-context.tsx";
import { ChoiceField, ExpressionField, FlagField, PairList, TextField, TypeField } from "./source-fields.tsx";
import { configOf } from "./source-model.ts";
import { SourceFold } from "./source-section.tsx";
import { isObject } from "./use-document.ts";

/** An example of a path with a parameter in it, for the help under a path. */
const EXAMPLE_PATH = "/tasks/{id}";

const countOf = (v: unknown): number => (isObject(v) ? Object.keys(v).length : 0);

/** What an API request needs first: where the API is, the path and, for REST, the method. */
export function RequestEssentials({ method }: { readonly method: boolean }): ReactElement {
  const { m } = useSource();
  return (
    <>
      <BaseUrlField />
      <FieldGrid>
        <TextField path={["config", "path"]} label={m.path} help={m.pathHelp(EXAMPLE_PATH)} />
        {method && (
          <ChoiceField
            path={["config", "method"]}
            label={m.method}
            fallback="GET"
            options={["GET", "POST"].map((v) => ({ value: v, label: v }))}
          />
        )}
      </FieldGrid>
    </>
  );
}

/** The values a request sends, by name: path placeholders, then the query or the body (DAT-001). */
export function ParamsSection(): ReactElement {
  const { source, m } = useSource();
  const config = configOf(source);
  return (
    <SourceFold id="params" icon="list" title={m.params} under={[["config", "params"]]} set={countOf(config["params"])}>
      <PairList
        path={["config", "params"]}
        label={m.params}
        help={config["method"] === "POST" || source["kind"] === "graphql" ? m.paramsHelpPost : m.paramsHelpGet}
        add={m.paramAdd}
        base="param"
        bound
      />
    </SourceFold>
  );
}

/** Headers, which never carry a credential, and whether the signed-in user's token goes along (DAT-003, HST-010). */
export function HeadersSection(): ReactElement {
  const { source, m } = useSource();
  const config = configOf(source);
  return (
    <SourceFold
      id="headers"
      icon="key"
      title={m.headers}
      under={[
        ["config", "headers"],
        ["config", "auth"],
      ]}
      set={countOf(config["headers"]) + (config["auth"] === true ? 1 : 0)}
    >
      <FlagField path={["config", "auth"]} label={m.auth} help={m.authHelp} />
      <PairList
        path={["config", "headers"]}
        label={m.headers}
        help={m.headersHelp}
        add={m.headerAdd}
        base="Header"
        bound={false}
      />
    </SourceFold>
  );
}

const RESPONSE = ["select", "responseType", "transform"] as const;

/** How the answer becomes the source's value: a selector, and a transform over the answer's own type (DAT-004). */
export function ResponseSection(): ReactElement {
  const { source, m } = useSource();
  const config = configOf(source);
  return (
    <SourceFold
      id="response"
      icon="braces"
      title={m.response}
      under={RESPONSE.map((key) => ["config", key])}
      set={RESPONSE.filter((key) => config[key] !== undefined).length}
    >
      <TextField path={["config", "select"]} label={m.select} help={m.selectHelp} />
      <TypeField path={["config", "responseType"]} label={m.responseType} help={m.responseTypeHelp} optional />
      <ExpressionField path={["config", "transform"]} label={m.transform} help={m.transformHelp} />
    </SourceFold>
  );
}
