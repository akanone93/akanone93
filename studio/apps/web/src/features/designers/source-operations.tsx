// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Input, Select } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { FieldGrid } from "../../components/editor-sheet.tsx";
import { useProblem, useSource } from "./source-context.tsx";
import {
  ChoiceField,
  FlagField,
  LongTextField,
  NONE,
  PairList,
  Problem,
  TextField,
  TypeField,
} from "./source-fields.tsx";
import { configOf, freeName, getAt, type Path, pointerOf, problemsAt, renameKey } from "./source-model.ts";
import {
  fileFields,
  METHODS,
  mutates,
  newOperation,
  withBody,
  withMethod,
  withTransfer,
} from "./source-operations-model.ts";
import { SourceFold } from "./source-section.tsx";
import { isObject, type Json } from "./use-document.ts";

const OPERATIONS: Path = ["config", "operations"];
const NAME = /^[a-z][A-Za-z0-9]*$/;
/** An example of a path with a field of the input in it, for the help under a path. */
const EXAMPLE_PATH = "/tasks/{id}";

/** Yes, no, or as the source has it, which leaves the operation without the setting. */
function InheritField(p: { readonly path: Path; readonly label: string; readonly help?: string }): ReactElement {
  const { source, set, canEdit, m } = useSource();
  const value = getAt(source, p.path);
  return (
    <Field label={p.label} description={p.help} error={useProblem(p.path)}>
      <Select
        label={p.label}
        options={[
          { value: NONE, label: m.asSource },
          { value: "true", label: m.yes },
          { value: "false", label: m.no },
        ]}
        value={typeof value === "boolean" ? String(value) : NONE}
        disabled={!canEdit}
        onValueChange={(v) => set(p.path, v === NONE ? undefined : v === "true")}
      />
    </Field>
  );
}

/** The file an operation uploads or downloads (DAT-031). */
function TransferFields({ op, path }: { readonly op: Json; readonly path: Path }): ReactElement {
  const { set, types, m } = useSource();
  const transfer = isObject(op["transfer"]) ? op["transfer"] : undefined;
  const at = [...path, "transfer"];
  const raw = transfer?.["body"] === "raw";
  return (
    <>
      <ChoiceField
        path={[...at, "kind"]}
        label={m.transfer}
        fallback={NONE}
        options={[
          { value: NONE, label: m.transferNone },
          { value: "upload", label: m.transferUpload },
          { value: "download", label: m.transferDownload },
        ]}
        onChoose={(v) => set(path, withTransfer(op, v, types))}
      />
      {transfer !== undefined && (
        <ChoiceField
          path={[...at, "fileParam"]}
          label={m.fileParam}
          help={m.fileParamHelp}
          options={fileFields(op, types).map((name) => ({ value: name, label: name }))}
        />
      )}
      {transfer?.["kind"] === "upload" && (
        <>
          <ChoiceField
            path={[...at, "body"]}
            label={m.uploadBody}
            fallback="multipart"
            options={[
              { value: "multipart", label: m.uploadForm },
              { value: "raw", label: m.uploadRaw },
            ]}
            onChoose={(v) => set(at, withBody(transfer, v))}
          />
          {raw ? (
            <TextField path={[...at, "contentType"]} label={m.uploadType} />
          ) : (
            <TextField path={[...at, "field"]} label={m.uploadField} />
          )}
        </>
      )}
      <Problem text={useProblem(at)} />
    </>
  );
}

function OperationFields(p: {
  readonly name: string;
  readonly op: Json;
  readonly graphql: boolean;
  readonly taken: readonly string[];
}): ReactElement {
  const { source, set, canEdit, types, m } = useSource();
  const [typed, setTyped] = useState(p.name);
  const path = [...OPERATIONS, p.name];
  const fault = !NAME.test(typed) ? m.operationNameBad : p.taken.includes(typed) ? m.operationNameTaken : undefined;
  const rename = (next: string) => {
    setTyped(next);
    const all = getAt(source, OPERATIONS);
    if (NAME.test(next) && !p.taken.includes(next) && isObject(all)) {
      set(OPERATIONS, renameKey(all, p.name, next));
    }
  };
  const objects = types.filter((t) => t.fields !== undefined).map((t) => ({ value: t.name, label: t.name }));
  return (
    <fieldset className="flex min-w-0 flex-col gap-4" aria-label={p.name}>
      <FieldGrid>
        <Field label={m.operationName} error={fault}>
          <Input dir="ltr" value={typed} disabled={!canEdit} onChange={(e) => rename(e.target.value)} />
        </Field>
        {!p.graphql && (
          <>
            <ChoiceField
              path={[...path, "method"]}
              label={m.method}
              options={METHODS.map((v) => ({ value: v, label: v }))}
              onChoose={(v) => set(path, withMethod(p.op, v))}
            />
            <TextField path={[...path, "path"]} label={m.path} help={m.operationPathHelp(EXAMPLE_PATH)} keep />
          </>
        )}
      </FieldGrid>
      {p.graphql && (
        <LongTextField path={[...path, "query"]} label={m.operationQuery} help={m.operationQueryHelp} keep />
      )}
      <FieldGrid>
        <ChoiceField
          path={[...path, "input"]}
          label={m.operationInput}
          help={m.operationInputHelp}
          fallback={NONE}
          options={[{ value: NONE, label: m.operationNothing }, ...objects]}
        />
        <TypeField path={[...path, "output"]} label={m.operationOutput} optional />
        <TextField path={[...path, "select"]} label={m.select} help={m.selectHelp} />
        <InheritField path={[...path, "auth"]} label={m.auth} />
        {mutates(p.op, p.graphql) && p.op["transfer"] === undefined && (
          <InheritField path={[...path, "offlineCapable"]} label={m.offline} help={m.offlineHelp} />
        )}
        {!p.graphql && <TransferFields op={p.op} path={path} />}
      </FieldGrid>
      <PairList path={[...path, "headers"]} label={m.operationHeaders} add={m.headerAdd} base="Header" bound={false} />
      <Problem text={useProblem(path)} />
    </fieldset>
  );
}

/** The operations of an API that the `apiCall` action runs: each a request of its own (DAT-001, DAT-002). One is open at a time. */
export function OperationsSection({ graphql }: { readonly graphql: boolean }): ReactElement {
  const { source, at, problems, set, canEdit, m } = useSource();
  const [open, setOpen] = useState<number | undefined>(undefined);
  const all = configOf(source)["operations"];
  const operations = Object.entries(isObject(all) ? all : {});
  const names = operations.map(([name]) => name);
  return (
    <SourceFold
      id="operations"
      icon="lightning"
      title={m.operations}
      under={[OPERATIONS, ["config", "offlineCapable"]]}
      set={operations.length}
    >
      <p className="text-caption text-muted-foreground">{m.operationsHelp}</p>
      {operations.length > 0 && (
        <FlagField path={["config", "offlineCapable"]} label={m.offlineAll} help={m.offlineAllHelp} />
      )}
      <ul aria-label={m.operations} className="flex flex-col gap-2">
        {operations.map(([name, value], i) => {
          const op = isObject(value) ? value : {};
          const found = problemsAt(problems, pointerOf([...at, ...OPERATIONS, name]), true).length;
          return (
            // An operation is where it is in the list: its name is what is typed into it.
            // biome-ignore lint/suspicious/noArrayIndexKey: renaming must not remount the operation being edited
            <li key={`${i}:${operations.length}`} className="sheet-card-row">
              <div className="flex items-center gap-2">
                <button
                  type="button"
                  className="flex min-w-0 flex-1 items-center gap-2 text-start text-sm"
                  aria-expanded={open === i}
                  onClick={() => setOpen(open === i ? undefined : i)}
                >
                  <Icon name={open === i ? "caret-down" : "caret-right"} size="pill" />
                  <span className="font-medium">{name}</span>
                  <code className="min-w-0 flex-1 truncate text-tag text-muted-foreground">
                    {graphql ? "" : `${String(op["method"] ?? "")} ${String(op["path"] ?? "")}`}
                  </code>
                  {found > 0 && <span className="text-caption text-destructive">{m.sectionProblems(found)}</span>}
                </button>
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label={m.rowRemove(name)}
                  disabled={!canEdit}
                  onClick={() => {
                    set([...OPERATIONS, name], undefined);
                    setOpen(undefined);
                  }}
                >
                  <Icon name="trash" />
                </Button>
              </div>
              {open === i && (
                <OperationFields name={name} op={op} graphql={graphql} taken={names.filter((n) => n !== name)} />
              )}
            </li>
          );
        })}
      </ul>
      <div>
        <Button
          size="sm"
          variant="secondary"
          disabled={!canEdit}
          onClick={() => {
            set([...OPERATIONS, freeName("operation", names)], newOperation(graphql));
            setOpen(operations.length);
          }}
        >
          <Icon name="plus" />
          {m.operationAdd}
        </Button>
      </div>
    </SourceFold>
  );
}
