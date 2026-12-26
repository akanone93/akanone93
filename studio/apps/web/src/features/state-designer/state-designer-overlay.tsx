// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Dialog, Field, Icon, Input, Select } from "@plux/ui";
import type { Problem } from "@plux/validator";
import { useEffect, useMemo, useState } from "react";
import { useStore } from "zustand";
import { FieldGrid, SheetEmpty, SheetLayout, SheetNavHead, SheetSection } from "../../components/editor-sheet.tsx";
import { whileOpen } from "../../lib/steady.ts";
import { sourceMessages } from "../designers/source.messages.ts";
import { emptyOf, type TypeDecl, typeDecls } from "../designers/source-types.ts";
import { LiteralField } from "../designers/source-value.tsx";
import { isObject } from "../designers/use-document.ts";
import { type EditSession, useSessionContents } from "../editor/index.ts";
import {
  BlockedDeletePanel,
  buildWhereUsed,
  checkStateDelete,
  isBlocked,
  type LoadedDoc,
  type Use,
} from "../safety/index.ts";
import { type StateMessages, stateMessages } from "./state.messages.ts";
import {
  addEntryRecipe,
  baseTypes,
  type Container,
  composeType,
  emptyDefault,
  freshName,
  nameProblem,
  type Persistence,
  parseDefault,
  parseType,
  persistences,
  readState,
  removeEntryRecipe,
  type StateEntry,
  setFieldRecipe,
} from "./state-model.ts";

/** Milliseconds after the last change before the validator checks the entry (the same as the JSON editor). */
export const STATE_DEBOUNCE_MS = 300;

export interface StateDesignerOverlayProps {
  readonly open: boolean;
  readonly onClose: () => void;
  /** The plugin's edit session and whether it may change documents (the draft lock). */
  readonly session: EditSession;
  readonly editable: boolean;
  /** The plugin's document: its path and id, where the entries live. */
  readonly pluginPath: string | undefined;
  readonly pluginId: string;
  /** Every loaded document of the app as the server holds it; the session's unsaved content is laid over it. */
  readonly documents: readonly LoadedDoc[];
  readonly validatePage: ((file: string, data: string) => Promise<readonly Problem[]>) | undefined;
  readonly newId: () => string;
}

type Verdict =
  | { readonly state: "checking" }
  | { readonly state: "unavailable" }
  | { readonly state: "done"; readonly problems: readonly Problem[] };

/** The declared type an expression is of, alone or in a list or a map. */
const declaredIn = (type: string, types: readonly TypeDecl[]): TypeDecl | undefined =>
  types.find((t) => t.name === parseType(type)?.base);

const persistenceLabel = (m: StateMessages, p: Persistence): string => m[p];

/** The validator's findings about entry `index` of the plugin document, `STATE_DEBOUNCE_MS` after the last change. */
function useVerdict(
  open: boolean,
  path: string | undefined,
  content: unknown,
  index: number,
  validate: StateDesignerOverlayProps["validatePage"],
): Verdict {
  const [verdict, setVerdict] = useState<Verdict>({ state: "checking" });
  useEffect(() => {
    if (!open || path === undefined || index < 0 || content === undefined) {
      return undefined;
    }
    if (validate === undefined) {
      setVerdict({ state: "unavailable" });
      return undefined;
    }
    let live = true;
    setVerdict({ state: "checking" });
    const timer = setTimeout(() => {
      validate(path, JSON.stringify(content))
        .then((found) => {
          const at = `/state/${index}`;
          const mine = found.filter((p) => p.file === path && (p.path === at || p.path.startsWith(`${at}/`)));
          return live && setVerdict({ state: "done", problems: mine });
        })
        .catch(() => live && setVerdict({ state: "unavailable" }));
    }, STATE_DEBOUNCE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [open, path, content, index, validate]);
  return verdict;
}

/** The state designer V5 (STU-063): the plugin's state entries, edited through the plugin's edit pipeline. */
export const StateDesignerOverlay = whileOpen(function StateDesignerOverlay(props: StateDesignerOverlayProps) {
  const { i18n } = useLingui();
  const m = useMemo(() => stateMessages(i18n), [i18n]);
  const { session } = props;
  const canEdit = props.editable && props.pluginPath !== undefined;
  const path = props.pluginPath;
  const doc = useStore(session.store, (st) => (path === undefined ? undefined : st.docs[path]?.content));
  const local = useSessionContents(session);
  const entries = useMemo(() => readState(doc), [doc]);
  const [chosen, setChosen] = useState<string | undefined>(undefined);
  const [blocked, setBlocked] = useState<readonly Use[] | null>(null);
  const selected = entries.find((e) => e.id === chosen) ?? entries[0];
  const index = selected === undefined ? -1 : entries.indexOf(selected);

  const index_ = useMemo(
    () =>
      buildWhereUsed(
        props.documents.map((d) => {
          const edited = local[d.path];
          return edited === undefined ? d : { ...d, json: edited };
        }),
      ),
    [props.documents, local],
  );
  const uses = (name: string): readonly Use[] => checkStateDelete(index_, props.pluginId, name).incoming;
  const types = useMemo(
    () => typeDecls(...[doc, props.documents.find((d) => d.kind === "app")?.json].filter(isObject)),
    [doc, props.documents],
  );
  const verdict = useVerdict(props.open, path, doc, index, props.validatePage);

  const edit = (id: string, field: string, value: unknown) => {
    if (canEdit && path !== undefined) {
      // A declared type has an empty value of its own, which the plain defaults do not know.
      const empty = (type: string) =>
        declaredIn(type, types) === undefined ? emptyDefault(type) : emptyOf(type, types);
      session.edit(path, setFieldRecipe(id, field, value, empty), { group: `state:${id}:${field}` });
    }
  };
  const add = () => {
    if (!canEdit || path === undefined) {
      return;
    }
    const id = props.newId();
    session.edit(path, addEntryRecipe({ id, name: freshName(entries.map((e) => e.name)), type: "string" }));
    setChosen(id);
  };
  const remove = (e: StateEntry) => {
    const check = checkStateDelete(index_, props.pluginId, e.name);
    if (isBlocked(check)) {
      setBlocked(check.incoming);
      return;
    }
    if (canEdit && path !== undefined) {
      session.edit(path, removeEntryRecipe(e.id));
      setChosen(undefined);
    }
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
      size="full"
      title={m.title}
      labels={{ close: m.close }}
      icon="variable"
      flush
      headerActions={
        <Button onClick={add} disabled={!canEdit}>
          <Icon name="plus" />
          {m.add}
        </Button>
      }
    >
      <SheetLayout
        nav={
          <nav aria-label={m.entries} className="flex flex-col gap-1">
            <SheetNavHead title={m.entries} count={entries.length} />
            {entries.length === 0 && <p className="px-2 text-xs text-muted-foreground">{m.none}</p>}
            <ul className="flex flex-col gap-0.5">
              {entries.map((e) => (
                <li key={e.id}>
                  <button
                    type="button"
                    className="sheet-item"
                    aria-pressed={e.id === selected?.id}
                    onClick={() => setChosen(e.id)}
                  >
                    <Icon name={e.computed ? "lightning" : "variable"} size="pill" />
                    <span className="min-w-0 truncate font-mono text-xs" dir="ltr">
                      {e.name}
                    </span>
                    <span className="rounded-sm bg-muted px-1.5 font-mono text-tag text-muted-foreground" dir="ltr">
                      {e.type}
                    </span>
                    <span className="sheet-item-meta">{m.uses(uses(e.name).length)}</span>
                  </button>
                </li>
              ))}
            </ul>
          </nav>
        }
      >
        {!canEdit && <p className="text-caption text-muted-foreground">{m.readOnly}</p>}
        {selected === undefined ? (
          <SheetEmpty
            icon="variable"
            title={m.none}
            action={
              canEdit ? (
                <Button variant="secondary" onClick={add}>
                  <Icon name="plus" />
                  {m.add}
                </Button>
              ) : undefined
            }
          />
        ) : (
          <EntryForm
            key={selected.id}
            entry={selected}
            others={entries.filter((e) => e.id !== selected.id).map((e) => e.name)}
            types={types}
            canEdit={canEdit}
            m={m}
            verdict={verdict}
            onEdit={(field, value) => edit(selected.id, field, value)}
            onRemove={() => remove(selected)}
          />
        )}
      </SheetLayout>
      <BlockedDeletePanel
        open={blocked !== null}
        check={{ entry: false, incoming: blocked ?? [], outgoing: [] }}
        onNavigate={() => {
          setBlocked(null);
          props.onClose();
        }}
        onOpenChange={(open) => {
          if (!open) {
            setBlocked(null);
          }
        }}
      />
    </Dialog>
  );
});

interface FormProps {
  readonly entry: StateEntry;
  readonly others: readonly string[];
  readonly types: readonly TypeDecl[];
  readonly canEdit: boolean;
  readonly m: StateMessages;
  readonly verdict: Verdict;
  readonly onEdit: (field: string, value: unknown) => void;
  readonly onRemove: () => void;
}

function EntryForm({ entry, others, types, canEdit, m, verdict, onEdit, onRemove }: FormProps) {
  const { i18n } = useLingui();
  const [name, setName] = useState(entry.name);
  const [text, setText] = useState(entry.defaultText);
  // A change of type can replace the default in the document; typing leaves the text as typed.
  // biome-ignore lint/correctness/useExhaustiveDependencies: re-seeded only when the type changes
  useEffect(() => setText(entry.defaultText), [entry.type]);
  const nameIssue = nameProblem(name, others);
  const parsedDefault = parseDefault(text, entry.type);
  const parts = parseType(entry.type);
  const baseOptions = [...baseTypes, ...types.map((t) => t.name)].map((t) => ({ value: t, label: t }));
  const setType = (next: Partial<NonNullable<typeof parts>>) => {
    if (parts !== undefined) {
      onEdit("type", composeType({ ...parts, ...next }));
    }
  };
  return (
    <>
      <SheetSection
        title={m.sectionEntry}
        icon="variable"
        actions={
          <Button variant="ghost" size="sm" onClick={onRemove} disabled={!canEdit}>
            <Icon name="trash" />
            {m.remove}
          </Button>
        }
      >
        <FieldGrid>
          <Field label={m.name} error={nameIssue === undefined ? undefined : m.problem(nameIssue)}>
            <Input
              value={name}
              dir="ltr"
              readOnly={!canEdit}
              onChange={(e) => {
                setName(e.target.value);
                if (nameProblem(e.target.value, others) === undefined) {
                  onEdit("name", e.target.value);
                }
              }}
            />
          </Field>
          <Field label={m.persistence}>
            <Select
              label={m.persistence}
              options={persistences.map((p) => ({ value: p, label: persistenceLabel(m, p) }))}
              value={entry.persistence ?? "memory"}
              disabled={!canEdit}
              onValueChange={(v) => onEdit("persistence", v)}
            />
          </Field>
        </FieldGrid>
      </SheetSection>
      <SheetSection title={m.sectionType} icon="braces">
        {parts === undefined ? (
          <Field label={m.rawType}>
            <Input value={entry.type} dir="ltr" readOnly={!canEdit} onChange={(e) => onEdit("type", e.target.value)} />
          </Field>
        ) : (
          <FieldGrid>
            <Field label={m.container}>
              <Select
                label={m.container}
                options={[
                  { value: "single", label: m.single },
                  { value: "list", label: m.list },
                  { value: "map", label: m.map },
                ]}
                value={parts.container}
                disabled={!canEdit}
                onValueChange={(v) => setType({ container: v as Container })}
              />
            </Field>
            <Field label={m.base}>
              <Select
                label={m.base}
                options={
                  baseOptions.some((o) => o.value === parts.base)
                    ? baseOptions
                    : [...baseOptions, { value: parts.base, label: parts.base }]
                }
                value={parts.base}
                disabled={!canEdit}
                onValueChange={(v) => setType({ base: v })}
              />
            </Field>
            <label className="sheet-wide flex items-center gap-2 text-body">
              <input
                type="checkbox"
                checked={parts.nullable}
                disabled={!canEdit}
                onChange={(e) => setType({ nullable: e.target.checked })}
              />
              {m.nullable}
            </label>
          </FieldGrid>
        )}
      </SheetSection>
      <SheetSection title={m.sectionValue} icon="sliders">
        {entry.computed ? (
          <p className="text-caption text-muted-foreground">{m.computedNote}</p>
        ) : declaredIn(entry.type, types) !== undefined ? (
          <LiteralField
            form={{ canEdit, types, m: sourceMessages(i18n) }}
            type={entry.type}
            label={m.defaultForm}
            jsonLabel={m.defaultValue}
            invalid={m.notJson}
            value={parseDefault(entry.defaultText, entry.type)?.value}
            onChange={(value) => onEdit("default", value)}
          />
        ) : (
          <Field label={m.defaultValue} error={parsedDefault === undefined ? m.notJson : undefined}>
            <Input
              value={text}
              dir="ltr"
              readOnly={!canEdit}
              onChange={(e) => {
                setText(e.target.value);
                const next = parseDefault(e.target.value, entry.type);
                if (next === null) {
                  onEdit("default", undefined);
                } else if (next !== undefined) {
                  onEdit("default", next.value);
                }
              }}
            />
          </Field>
        )}
        <label className="flex items-center gap-2 text-body">
          <input
            type="checkbox"
            checked={entry.sensitive}
            disabled={!canEdit}
            onChange={(e) => onEdit("sensitive", e.target.checked ? true : undefined)}
          />
          {m.sensitive}
        </label>
      </SheetSection>
      <SheetSection title={m.problems} icon="check-circle">
        <Findings verdict={verdict} m={m} />
      </SheetSection>
    </>
  );
}

function Findings({ verdict, m }: { readonly verdict: Verdict; readonly m: StateMessages }) {
  if (verdict.state === "checking") {
    return <p className="text-body text-muted-foreground">{m.checking}</p>;
  }
  if (verdict.state === "unavailable") {
    return <p className="text-body text-muted-foreground">{m.unavailable}</p>;
  }
  const shown = verdict.problems.filter((p) => p.severity !== "info");
  return shown.length === 0 ? (
    <p className="text-body text-muted-foreground">{m.valid}</p>
  ) : (
    <ul className="flex flex-col gap-1">
      {shown.map((p) => (
        <li key={`${p.code}${p.path}${p.message}`} className="text-body">
          {p.code === "" ? p.message : `${p.code}: ${p.message}`}
        </li>
      ))}
    </ul>
  );
}
