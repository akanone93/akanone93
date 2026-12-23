// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Dialog, Field, FileDrop, Icon, Select, Textarea, Tooltip, TypeTag } from "@plux/ui";
import type { Problem } from "@plux/validator";
import { useMemo, useState } from "react";
import { FieldGrid, SheetEmpty, SheetLayout, SheetNavHead, SheetSection } from "../../components/editor-sheet.tsx";
import { whileOpen } from "../../lib/steady.ts";
import { LockBanner } from "../editor/lock-ui.tsx";
import type { AppSession } from "../localisation/l10n-sessions.tsx";
import type { PxlLanguage } from "../problems/use-validation.ts";
import type { ValidatorClient } from "../problems/validator-client.ts";
import { type DesignerMessages, designerMessages } from "./designers.messages.ts";
import { ProblemList, Status, useDiscardGuard } from "./parts.tsx";
import { sourceMessages } from "./source.messages.ts";
import { SourceForm } from "./source-form.tsx";
import { type DesignerDocument, hasErrors, isObject, type Json } from "./use-document.ts";
import { useSourceDraft } from "./use-source-draft.ts";

export interface DataSourceOverlayProps {
  readonly open: boolean;
  readonly onClose: () => void;
  /** The plugin's documents. */
  readonly documents: readonly DesignerDocument[] | undefined;
  readonly validatePage: ((file: string, data: string) => Promise<readonly Problem[]>) | undefined;
  /** The app's session, which holds the app lock: the importer's app-level variables go to the app document through it. */
  readonly app: AppSession | null;
  /** The app's documents: `app.json` carries the variables. */
  readonly appDocuments: readonly DesignerDocument[] | undefined;
  /** The Go module's importer (L-12). */
  readonly tool: ValidatorClient["tool"];
  /** Checks the draft as a release build does (DAT-001); undefined without the validator module. */
  readonly checkPlugin?: ValidatorClient["checkPlugin"];
  /** The PXL language service, for the fields that take an expression. */
  readonly language?: PxlLanguage | undefined;
}

/** What the importer answered: a document fragment and its own findings. */
export interface ImportAnswer {
  readonly dataSources: Json[];
  readonly types: Json[];
  /** The app-level variables of the source, which belong to the app document and not to the plugin. */
  readonly variables: Json[];
  readonly diagnostics: readonly string[];
}

/** Reads the importer's JSON answer; anything else is not an answer. */
export function parseImport(raw: unknown): ImportAnswer | undefined {
  if (!isObject(raw) || !isObject(raw["fragment"])) {
    return undefined;
  }
  const list = (v: unknown): Json[] => (Array.isArray(v) ? v.filter(isObject) : []);
  const fragment = raw["fragment"];
  const diagnostics = Array.isArray(raw["diagnostics"])
    ? raw["diagnostics"]
        .filter(isObject)
        .map((d) => `${typeof d["code"] === "string" ? `${d["code"]}: ` : ""}${String(d["message"] ?? "")}`)
    : [];
  return {
    dataSources: list(fragment["dataSources"]),
    types: list(fragment["types"]),
    variables: list(fragment["variables"]),
    diagnostics,
  };
}

export function ImportSection(props: {
  tool: ValidatorClient["tool"];
  canEdit: boolean;
  onAdd: (answer: ImportAnswer) => void;
  m: DesignerMessages;
}) {
  const { tool, canEdit, onAdd, m } = props;
  const [format, setFormat] = useState<"openapi" | "graphql">("openapi");
  const [text, setText] = useState("");
  const [ops, setOps] = useState("");
  const [state, setState] = useState<"idle" | "running" | "failed">("idle");
  const [answer, setAnswer] = useState<ImportAnswer | undefined>(undefined);
  const run = async () => {
    if (tool === undefined) {
      setState("failed");
      return;
    }
    setState("running");
    setAnswer(undefined);
    const files = [{ file: format === "openapi" ? "openapi" : "schema.graphql", data: text }];
    if (format === "graphql" && ops.trim() !== "") {
      files.push({ file: "operations.graphql", data: ops });
    }
    try {
      const parsed = parseImport(await tool("import", [format, JSON.stringify(files)]));
      setAnswer(parsed);
      setState(parsed === undefined ? "failed" : "idle");
    } catch {
      setState("failed");
    }
  };
  const readFile = async (file: File | undefined, set: (t: string) => void) => {
    if (file !== undefined) {
      set(await file.text());
    }
  };
  return (
    <SheetSection title={m.dataImportHeading} icon="download">
      <FieldGrid>
        <Field label={m.dataImportFormat}>
          <Select
            label={m.dataImportFormat}
            options={[
              { value: "openapi", label: m.dataOpenApi },
              { value: "graphql", label: m.dataGraphQl },
            ]}
            value={format}
            disabled={!canEdit}
            onValueChange={(v) => setFormat(v === "graphql" ? "graphql" : "openapi")}
          />
        </Field>
        <FileDrop
          label={m.dataChooseFile}
          disabled={!canEdit}
          icon="file"
          onFiles={(files) => void readFile(files[0], setText)}
        />
      </FieldGrid>
      <Field label={m.dataSourceText}>
        <Textarea rows={6} value={text} dir="ltr" disabled={!canEdit} onChange={(e) => setText(e.target.value)} />
      </Field>
      {format === "graphql" && (
        <Field label={m.dataOperationsText}>
          <Textarea rows={4} value={ops} dir="ltr" disabled={!canEdit} onChange={(e) => setOps(e.target.value)} />
        </Field>
      )}
      <div className="flex flex-wrap items-center gap-3">
        <Button
          variant="secondary"
          disabled={!canEdit || text.trim() === "" || state === "running"}
          onClick={() => void run()}
        >
          {m.dataRunImport}
        </Button>
        {state === "running" && <span className="text-body text-muted-foreground">{m.dataImporting}</span>}
        {state === "failed" && (
          <span role="alert" className="text-body">
            {m.dataImportFailed}
          </span>
        )}
      </div>
      {answer !== undefined && (
        <div className="flex flex-col gap-2">
          <ul aria-label={m.problems} className="flex flex-col gap-1">
            {answer.diagnostics.map((d) => (
              <li key={d} className="text-body">
                {d}
              </li>
            ))}
          </ul>
          {answer.dataSources.length === 0 ? (
            <p className="text-body text-muted-foreground">{m.dataImportNothing}</p>
          ) : (
            <>
              <p role="status" className="text-body text-muted-foreground">
                {m.dataImportReady}
              </p>
              <ul className="flex flex-wrap gap-2">
                {answer.dataSources.map((s) => (
                  <li key={String(s["id"])}>
                    <TypeTag>{String(s["name"])}</TypeTag>
                  </li>
                ))}
              </ul>
              {answer.variables.length > 0 && (
                <p className="text-caption text-muted-foreground">{m.dataVariablesNote}</p>
              )}
              <Button
                disabled={!canEdit}
                onClick={() => {
                  onAdd(answer);
                  setAnswer(undefined);
                }}
              >
                {m.dataAddImported}
              </Button>
            </>
          )}
        </div>
      )}
    </SheetSection>
  );
}

/** The data source designer V6 (STU-063): edit a plugin's data sources and mocks (DAT-080), or import them from OpenAPI or GraphQL (DAT-002); applied through the edit pipeline once the validator accepts them. */
export const DataSourceOverlay = whileOpen(function DataSourceOverlay(props: DataSourceOverlayProps) {
  const { i18n } = useLingui();
  const m = useMemo(() => designerMessages(i18n), [i18n]);
  const sm = useMemo(() => sourceMessages(i18n), [i18n]);
  const draft = useSourceDraft(props, m, sm);
  const { canEdit, check, current, editor, secret, sources, unready } = draft;
  const guard = useDiscardGuard(draft.unapplied && canEdit, props.onClose, m);
  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => {
        if (!open) {
          guard.requestClose();
        }
      }}
      size="full"
      title={m.dataTitle}
      labels={{ close: m.dataClose }}
      icon="database"
      flush
      headerActions={
        <>
          <Status
            check={check}
            valid={!hasErrors(check) && !secret}
            changed={draft.changed}
            note={draft.note}
            warning={unready > 0 ? sm.unready(unready) : undefined}
            m={m}
          />
          <Button disabled={!draft.canApply} onClick={draft.apply}>
            {m.apply}
          </Button>
        </>
      }
    >
      <SheetLayout
        nav={
          <nav aria-label={m.dataList} className="flex flex-col gap-1">
            <SheetNavHead
              title={m.dataList}
              count={sources.length}
              action={
                <Tooltip content={m.dataAdd} disabledTrigger={!canEdit}>
                  <Button size="sm" variant="ghost" aria-label={m.dataAdd} disabled={!canEdit} onClick={draft.add}>
                    <Icon name="plus" />
                  </Button>
                </Tooltip>
              }
            />
            {sources.length === 0 && <p className="px-2 text-xs text-muted-foreground">{m.dataNone}</p>}
            {sources.map((s, i) => (
              <button
                key={String(s["id"])}
                type="button"
                className="sheet-item"
                aria-pressed={i === draft.selected}
                onClick={() => draft.select(i)}
              >
                <Icon name="database" size="pill" />
                <span className="min-w-0 flex-1 truncate">{String(s["name"] ?? "")}</span>
                <TypeTag>{String(s["kind"] ?? "")}</TypeTag>
              </button>
            ))}
          </nav>
        }
        foot={<ProblemList problems={draft.problems} m={m} />}
      >
        {props.app !== null && <LockBanner lock={props.app.lock} />}
        {!canEdit && <p className="text-caption text-muted-foreground">{m.readOnly}</p>}
        {draft.variablesBlocked && <p className="text-caption text-muted-foreground">{m.dataVariablesLocked}</p>}
        {current === undefined || editor === undefined ? (
          <SheetEmpty icon="database" title={m.dataSelect} />
        ) : (
          <SheetSection
            title={String(current["name"] ?? "")}
            icon="database"
            actions={
              <Button size="sm" variant="ghost" disabled={!canEdit} onClick={draft.remove}>
                <Icon name="trash" />
                {m.dataRemove}
              </Button>
            }
          >
            <SourceForm key={String(current["id"])} editor={editor} d={m} />
          </SheetSection>
        )}
        <ImportSection tool={props.tool} canEdit={canEdit} m={m} onAdd={draft.addImported} />
      </SheetLayout>
      {guard.confirm}
    </Dialog>
  );
});
