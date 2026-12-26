// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Input, Select } from "@plux/ui";
import type { ReactElement } from "react";
import { FieldGrid } from "../../components/editor-sheet.tsx";
import { jsonEqual } from "../editor/json-patch.ts";
import { FoldList } from "../panels/fold.tsx";
import type { DesignerMessages } from "./designers.messages.ts";
import { type SourceEditor, SourceProvider, useProblem, useSource } from "./source-context.tsx";
import { DatabaseEssentials, DatabaseParams } from "./source-database.tsx";
import { EventsSection } from "./source-events.tsx";
import { TypeField } from "./source-fields.tsx";
import { CacheSection, MocksSection, PaginationSection } from "./source-loading.tsx";
import {
  CONFIG_KEYS,
  changeKind,
  configOf,
  getAt,
  KINDS,
  kindOf,
  type Path,
  type SourceKind,
  setAt,
} from "./source-model.ts";
import { OperationsSection } from "./source-operations.tsx";
import { HeadersSection, ParamsSection, RequestEssentials, ResponseSection } from "./source-request.tsx";
import { ConnectMessageSection, QueryField, SubscriptionSection } from "./source-stream.tsx";
import { emptyOf } from "./source-types.ts";
import { ValueField } from "./source-value.tsx";
import type { Json } from "./use-document.ts";
import "./source-form.css";

/** What a new or untouched source holds for its type: its mock, and a static source's data, follow a change of the type. */
const FOLLOW: readonly Path[] = [["mock"], ["config", "value"]];

function Identity({ d }: { readonly d: DesignerMessages }): ReactElement {
  const { source, set, replace, canEdit, types, m } = useSource();
  const kind = kindOf(source);
  const labels: Readonly<Record<SourceKind, string>> = {
    rest: m.kindRest,
    graphql: m.kindGraphql,
    websocket: m.kindWebsocket,
    sse: m.kindSse,
    function: m.kindFunction,
    database: m.kindDatabase,
    static: m.kindStatic,
  };
  const retype = (type: string) => {
    const was = emptyOf(String(source["type"] ?? ""), types);
    const next = FOLLOW.reduce<unknown>((s, path) => {
      const value = getAt(source, path);
      return value !== undefined && jsonEqual(value, was) ? setAt(s, path, emptyOf(type, types)) : s;
    }, source);
    replace({ ...(next as Json), type });
  };
  return (
    <FieldGrid>
      <Field label={d.name} error={useProblem(["name"])}>
        <Input
          dir="ltr"
          value={String(source["name"] ?? "")}
          disabled={!canEdit}
          onChange={(e) => set(["name"], e.target.value)}
        />
      </Field>
      <Field label={d.dataKind} error={useProblem(["kind"])}>
        <Select
          label={d.dataKind}
          options={KINDS.map((k) => ({ value: k, label: labels[k] }))}
          value={kind}
          disabled={!canEdit}
          onValueChange={(k) => replace(changeKind(source, k as SourceKind))}
        />
      </Field>
      <TypeField path={["type"]} label={d.dataType} help={m.typeHelp} onType={retype} />
    </FieldGrid>
  );
}

function Essentials({ kind }: { readonly kind: SourceKind }): ReactElement {
  const { source, m } = useSource();
  switch (kind) {
    case "static":
      return (
        <ValueField path={["config", "value"]} type={String(source["type"] ?? "")} label={m.value} help={m.valueHelp} />
      );
    case "database":
      return <DatabaseEssentials />;
    case "function":
      return (
        <p role="note" className="text-sm text-muted-foreground">
          {m.functionNote}
        </p>
      );
    case "graphql":
      return (
        <>
          <RequestEssentials method={false} />
          <QueryField />
        </>
      );
    default:
      return <RequestEssentials method={kind === "rest"} />;
  }
}

function Sections({ kind }: { readonly kind: SourceKind }): ReactElement | null {
  switch (kind) {
    case "static":
    case "function":
      return <EventsSection />;
    case "database":
      return (
        <>
          <DatabaseParams />
          <EventsSection />
        </>
      );
    case "rest":
    case "graphql":
      return (
        <>
          <ParamsSection />
          <HeadersSection />
          <ResponseSection />
          <OperationsSection graphql={kind === "graphql"} />
          {kind === "graphql" && <SubscriptionSection />}
          <CacheSection />
          <PaginationSection />
          <EventsSection />
          <MocksSection />
        </>
      );
    default:
      return (
        <>
          <ParamsSection />
          {kind === "websocket" && <ConnectMessageSection />}
          <HeadersSection />
          <ResponseSection />
          <EventsSection />
          <MocksSection />
        </>
      );
  }
}

/** The configuration no field edits: an import or a person wrote it, and it stays as it is until someone removes it. */
function UnknownKeys({ kind }: { readonly kind: SourceKind }): ReactElement | null {
  const { source, set, canEdit, m } = useSource();
  const config = configOf(source);
  const unknown = Object.keys(config).filter((key) => !CONFIG_KEYS[kind].includes(key));
  if (unknown.length === 0) {
    return null;
  }
  return (
    <section aria-label={m.extra} className="flex flex-col gap-2">
      <h4 className="text-sm font-medium">{m.extra}</h4>
      <p className="text-caption text-muted-foreground">{m.extraHelp}</p>
      <ul className="flex flex-col gap-1">
        {unknown.map((key) => (
          <li key={key} className="flex items-center gap-2">
            <code className="min-w-0 flex-1 truncate text-tag">{`${key}: ${JSON.stringify(config[key])}`}</code>
            <Button
              size="sm"
              variant="ghost"
              aria-label={m.rowRemove(key)}
              disabled={!canEdit}
              onClick={() => set(["config", key], undefined)}
            >
              <Icon name="trash" />
            </Button>
          </li>
        ))}
      </ul>
    </section>
  );
}

/**
 * The form of one data source (STU-063, DAT-001): what it is and where its data comes from first, then the settings of
 * its kind in folding sections. It edits a draft; the overlay checks and applies it.
 */
export function SourceForm({
  editor,
  d,
}: {
  readonly editor: SourceEditor;
  readonly d: DesignerMessages;
}): ReactElement {
  const { source, m } = editor;
  const kind = kindOf(source);
  return (
    <SourceProvider value={editor}>
      <Identity d={d} />
      <section aria-label={m.essentials} className="flex flex-col gap-4">
        <Essentials kind={kind} />
      </section>
      <ValueField
        path={["mock"]}
        type={String(source["type"] ?? "")}
        label={m.mock}
        jsonLabel={d.dataMock}
        help={d.dataMockHelp}
        invalid={d.dataMockInvalid}
        json
      />
      <FoldList scope="source" first={undefined}>
        <Sections kind={kind} />
      </FoldList>
      <UnknownKeys kind={kind} />
    </SourceProvider>
  );
}
