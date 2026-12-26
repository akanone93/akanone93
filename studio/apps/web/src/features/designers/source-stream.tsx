// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { ReactElement } from "react";
import { useProblem, useSource } from "./source-context.tsx";
import { LongTextField, PairList, Problem } from "./source-fields.tsx";
import { configOf, type Path } from "./source-model.ts";
import { SourceFold } from "./source-section.tsx";
import { JsonText } from "./source-value.tsx";
import { isObject } from "./use-document.ts";

/** The document a GraphQL source sends (DAT-001). */
export function QueryField(): ReactElement {
  const { m } = useSource();
  return <LongTextField path={["config", "query"]} label={m.query} help={m.queryHelp} rows={8} />;
}

/** The document that keeps a GraphQL source up to date while a stream is open (DAT-012). */
export function SubscriptionSection(): ReactElement {
  const { source, m } = useSource();
  const path = ["config", "subscription"];
  return (
    <SourceFold
      id="subscription"
      icon="pulse"
      title={m.subscription}
      under={[path]}
      set={configOf(source)["subscription"] === undefined ? 0 : 1}
    >
      <LongTextField path={path} label={m.subscriptionQuery} help={m.subscriptionHelp} />
    </SourceFold>
  );
}

const MESSAGE: Path = ["config", "subscribeMessage"];

/** What a WebSocket sends after each connection, such as the channel to listen to: names and values, or JSON when it is no object. */
export function ConnectMessageSection(): ReactElement {
  const { source, set, m } = useSource();
  const message = configOf(source)["subscribeMessage"];
  const rows = message === undefined || isObject(message);
  const problem = useProblem(MESSAGE, true);
  return (
    <SourceFold id="message" icon="lightning" title={m.connect} under={[MESSAGE]} set={message === undefined ? 0 : 1}>
      {rows ? (
        <>
          <PairList
            path={MESSAGE}
            label={m.connect}
            help={m.connectHelp}
            add={m.connectAdd}
            base="field"
            bound
            literal
          />
          <Problem text={problem} />
        </>
      ) : (
        <JsonText
          label={m.jsonOf(m.connect)}
          help={m.connectHelp}
          value={message}
          problem={problem}
          onClear={() => set(MESSAGE, undefined)}
          onChange={(v) => set(MESSAGE, v)}
        />
      )}
    </SourceFold>
  );
}
