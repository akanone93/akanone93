// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Dialog, Field, Icon, Input, Select } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { FieldGrid } from "../../components/editor-sheet.tsx";
import { designerMessages } from "../designers/designers.messages.ts";
import { useDiscardGuard } from "../designers/parts.tsx";
import { sourceMessages } from "../designers/source.messages.ts";
import { TypePicker } from "../designers/source-fields.tsx";
import { baseTypes } from "../state-designer/state-model.ts";
import {
  declarationOf,
  draftOf,
  type FieldDraft,
  isComplete,
  type MemberDraft,
  newField,
  partProblem,
  type TypeDraft,
  type TypeInfo,
  typeNameProblem,
} from "./type-model.ts";
import { type TypesMessages, typesMessages } from "./types.messages.ts";

const newKey = (): string => crypto.randomUUID();

/** What is wrong with a type's name, or undefined; an empty one is not finished, not wrong. */
function nameError(name: string, taken: readonly string[], m: TypesMessages): string | undefined {
  const problem = name === "" ? undefined : typeNameProblem(name, taken);
  return problem === undefined
    ? undefined
    : { form: m.nameForm, taken: m.nameTaken(name), reserved: m.nameReserved(name) }[problem];
}

function FieldRow(p: {
  readonly field: FieldDraft;
  readonly index: number;
  readonly all: readonly FieldDraft[];
  readonly names: readonly string[];
  readonly m: TypesMessages;
  readonly onChange: (next: FieldDraft) => void;
  readonly onRemove: () => void;
}): ReactElement {
  const { field, m } = p;
  const sm = sourceMessages(useLingui().i18n);
  const label = field.name === "" ? m.field(String(p.index + 1)) : field.name;
  const problem = field.name === "" ? undefined : partProblem(p.all, field, "object");
  const change = (values: Partial<FieldDraft>) => p.onChange({ ...field, ...values });
  return (
    <li>
      <fieldset className="sheet-card-row">
        <legend className="px-1 text-sm font-medium">{label}</legend>
        <FieldGrid>
          <Field
            label={m.name}
            error={problem === undefined ? undefined : { form: m.fieldForm, taken: m.partTaken }[problem]}
          >
            <Input
              dir="ltr"
              autoComplete="off"
              spellCheck={false}
              value={field.name}
              onChange={(e) => change({ name: e.target.value })}
            />
          </Field>
          <TypePicker
            label={m.fieldType}
            value={field.type}
            names={p.names}
            disabled={false}
            m={sm}
            onChange={(type) => change({ type: type ?? "" })}
          />
          <Field label={m.description}>
            <Input dir="auto" value={field.description} onChange={(e) => change({ description: e.target.value })} />
          </Field>
        </FieldGrid>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <label className="flex items-center gap-2 text-body">
            <input
              type="checkbox"
              checked={field.sensitive}
              onChange={(e) => change({ sensitive: e.target.checked })}
            />
            {m.sensitive}
          </label>
          <Button type="button" size="sm" variant="ghost" aria-label={m.removeField(label)} onClick={p.onRemove}>
            <Icon name="trash" />
          </Button>
        </div>
      </fieldset>
    </li>
  );
}

function MemberRow(p: {
  readonly member: MemberDraft;
  readonly index: number;
  readonly all: readonly MemberDraft[];
  readonly m: TypesMessages;
  readonly onChange: (name: string) => void;
  readonly onRemove: () => void;
}): ReactElement {
  const { member, m } = p;
  const problem = member.name === "" ? undefined : partProblem(p.all, member, "enum");
  const place = String(p.index + 1);
  return (
    <li className="flex items-end gap-2">
      <div className="min-w-0 flex-1">
        <Field
          label={m.value(place)}
          error={problem === undefined ? undefined : { form: m.valueForm, taken: m.partTaken }[problem]}
        >
          <Input
            dir="ltr"
            autoComplete="off"
            spellCheck={false}
            value={member.name}
            onChange={(e) => p.onChange(e.target.value)}
          />
        </Field>
      </div>
      <Button
        type="button"
        size="sm"
        variant="ghost"
        aria-label={m.removeValue(member.name === "" ? place : member.name)}
        onClick={p.onRemove}
      >
        <Icon name="trash" />
      </Button>
    </li>
  );
}

const replaced = <T extends { readonly key: string }>(all: readonly T[], next: T): T[] =>
  all.map((x) => (x.key === next.key ? next : x));

/** The fields of an object or the values of an enum. */
function Parts(p: {
  readonly draft: TypeDraft;
  readonly names: readonly string[];
  readonly m: TypesMessages;
  readonly onChange: (values: Partial<TypeDraft>) => void;
}): ReactElement {
  const { draft, m, onChange } = p;
  const { fields, members } = draft;
  const isEnum = draft.kind === "enum";
  return (
    <section aria-label={isEnum ? m.values : m.fields} className="flex flex-col gap-2">
      <h3 className="text-sm font-medium">{isEnum ? m.values : m.fields}</h3>
      <ul className="flex flex-col gap-2">
        {isEnum
          ? members.map((v, i) => (
              <MemberRow
                key={v.key}
                member={v}
                index={i}
                all={members}
                m={m}
                onChange={(name) => onChange({ members: replaced(members, { ...v, name }) })}
                onRemove={() => onChange({ members: members.filter((o) => o.key !== v.key) })}
              />
            ))
          : fields.map((f, i) => (
              <FieldRow
                key={f.key}
                field={f}
                index={i}
                all={fields}
                names={p.names}
                m={m}
                onChange={(next) => onChange({ fields: replaced(fields, next) })}
                onRemove={() => onChange({ fields: fields.filter((o) => o.key !== f.key) })}
              />
            ))}
      </ul>
      <div>
        <Button
          type="button"
          size="sm"
          variant="secondary"
          onClick={() =>
            onChange(
              isEnum
                ? { members: [...members, { key: newKey(), name: "" }] }
                : { fields: [...fields, newField(newKey())] },
            )
          }
        >
          <Icon name="plus" />
          {isEnum ? m.addValue : m.addField}
        </Button>
      </div>
    </section>
  );
}

/**
 * Declares a type, or edits one: an object's fields, each with a name, a type and whether it is sensitive, or an
 * enum's values (SCH-010). It edits a draft and writes it whole; closing it with changes asks first.
 */
export function TypeDialog(props: {
  /** The type to edit; undefined for a new one. */
  readonly type?: TypeInfo | undefined;
  /** The names a new type cannot take, and the declared types a field can have. */
  readonly taken: readonly string[];
  readonly declared: readonly string[];
  readonly onSave: (declaration: Record<string, unknown>) => void;
  readonly onClose: () => void;
}): ReactElement {
  const { i18n } = useLingui();
  const m = typesMessages(i18n);
  const { type } = props;
  const [first] = useState(() => draftOf(type?.json, newKey));
  const [draft, setDraft] = useState(first);
  const guard = useDiscardGuard(draft !== first, props.onClose, designerMessages(i18n));
  const change = (values: Partial<TypeDraft>) => setDraft((d) => ({ ...d, ...values }));
  const wrong = type === undefined ? nameError(draft.name, props.taken, m) : undefined;
  const complete = isComplete(draft);
  const ready = draft !== first && draft.name !== "" && wrong === undefined && complete;
  const parts = draft.kind === "enum" ? draft.members : draft.fields;
  const unnamed = parts.some((part) => part.name === "") || (draft.kind === "enum" && parts.length === 0);
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) {
          guard.requestClose();
        }
      }}
      title={type === undefined ? m.newType : m.edit(type.name)}
      size="lg"
      labels={{ close: m.close }}
    >
      <form
        className="flex flex-col gap-4"
        onSubmit={(e) => {
          e.preventDefault();
          if (ready) {
            props.onSave(declarationOf(draft));
          }
        }}
      >
        <FieldGrid>
          {type === undefined && (
            <>
              <Field label={m.name} description={m.nameHelp} error={wrong}>
                <Input
                  dir="ltr"
                  autoComplete="off"
                  spellCheck={false}
                  value={draft.name}
                  onChange={(e) => change({ name: e.target.value })}
                />
              </Field>
              <Field label={m.kind}>
                <Select
                  label={m.kind}
                  value={draft.kind}
                  options={[
                    { value: "object", label: m.object },
                    { value: "enum", label: m.enumKind },
                  ]}
                  onValueChange={(v) => change({ kind: v === "enum" ? "enum" : "object" })}
                />
              </Field>
            </>
          )}
          <Field label={m.description}>
            <Input dir="auto" value={draft.description} onChange={(e) => change({ description: e.target.value })} />
          </Field>
        </FieldGrid>
        <Parts draft={draft} names={[...props.declared, ...baseTypes]} m={m} onChange={change} />
        <div className="flex flex-wrap items-center justify-end gap-2">
          {unnamed && (
            <p className="flex-1 text-caption text-muted-foreground">
              {draft.kind === "enum" ? m.incompleteValues : m.incompleteFields}
            </p>
          )}
          <Button type="button" variant="ghost" onClick={guard.requestClose}>
            {m.cancel}
          </Button>
          <Button type="submit" variant="primary" disabled={!ready}>
            {type === undefined ? m.create : m.save}
          </Button>
        </div>
      </form>
      {guard.confirm}
    </Dialog>
  );
}

/** Asks for a type's new name. `onConfirm` resolves why nothing was written, which stays with what was typed. */
export function RenameTypeDialog(props: {
  readonly name: string;
  readonly taken: readonly string[];
  readonly onConfirm: (name: string) => Promise<string | undefined>;
  readonly onClose: () => void;
}): ReactElement {
  const m = typesMessages(useLingui().i18n);
  const [name, setName] = useState(props.name);
  const [busy, setBusy] = useState(false);
  const [refused, setRefused] = useState<string | undefined>(undefined);
  const wrong = name === props.name ? undefined : nameError(name, props.taken, m);
  const ready = name !== "" && name !== props.name && wrong === undefined && !busy;
  const confirm = async () => {
    setBusy(true);
    setRefused(await props.onConfirm(name));
    setBusy(false);
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open) {
          props.onClose();
        }
      }}
      title={m.rename(props.name)}
      labels={{ close: m.close }}
    >
      <form
        className="flex flex-col gap-4"
        onSubmit={(e) => {
          e.preventDefault();
          if (ready) {
            void confirm();
          }
        }}
      >
        <Field label={m.name} description={m.renameHelp} error={wrong}>
          <Input
            dir="ltr"
            autoComplete="off"
            spellCheck={false}
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
        </Field>
        {refused !== undefined && (
          <p role="alert" className="text-body text-destructive">
            {refused}
          </p>
        )}
        <div className="flex flex-wrap justify-end gap-2">
          <Button type="button" variant="ghost" onClick={props.onClose}>
            {m.cancel}
          </Button>
          <Button type="submit" variant="primary" disabled={!ready}>
            {m.renameAction}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
