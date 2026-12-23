// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Input, Select, Textarea } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { parseType } from "../state-designer/state-model.ts";
import type { SourceMessages } from "./source.messages.ts";
import { useProblem, useSource } from "./source-context.tsx";
import { Problem } from "./source-fields.tsx";
import { getAt, type Path } from "./source-model.ts";
import { emptyOf, type Shape, shapeOf, type TypeDecl } from "./source-types.ts";
import { isObject } from "./use-document.ts";

/** What a value's fields need of the editor they are in. */
export interface ValueForm {
  readonly canEdit: boolean;
  readonly types: readonly TypeDecl[];
  readonly m: SourceMessages;
}

interface ValueProps {
  readonly form: ValueForm;
  readonly type: string;
  readonly label: string;
  readonly value: unknown;
  readonly depth: number;
  readonly onChange: (value: unknown) => void;
}

/** A value as JSON text: what is typed stays as typed, and each text that is JSON is written. */
function JsonArea(p: {
  readonly form: Pick<ValueForm, "canEdit" | "m">;
  readonly label: string;
  readonly value: unknown;
  readonly rows?: number;
  readonly help?: string | undefined;
  readonly invalid?: string | undefined;
  readonly problem?: string | undefined;
  /** What clearing the text does; absent, an empty text is invalid like any other that is not JSON. */
  readonly onClear?: () => void;
  readonly onChange: (value: unknown) => void;
}): ReactElement {
  const { canEdit, m } = p.form;
  const [text, setText] = useState(() => (p.value === undefined ? "" : JSON.stringify(p.value, null, 2)));
  const [bad, setBad] = useState(false);
  return (
    <Field label={p.label} description={p.help} error={bad ? (p.invalid ?? m.jsonInvalid) : p.problem}>
      <Textarea
        dir="ltr"
        rows={p.rows ?? 8}
        value={text}
        disabled={!canEdit}
        onChange={(e) => {
          setText(e.target.value);
          if (e.target.value.trim() === "" && p.onClear !== undefined) {
            setBad(false);
            p.onClear();
            return;
          }
          try {
            p.onChange(JSON.parse(e.target.value));
            setBad(false);
          } catch {
            setBad(true);
          }
        }}
      />
    </Field>
  );
}

/** A value of the data source as JSON text. */
export function JsonText(p: Omit<Parameters<typeof JsonArea>[0], "form">): ReactElement {
  return <JsonArea {...p} form={useSource()} />;
}

function ListValue(p: ValueProps & { readonly item: string }): ReactElement {
  const { canEdit, types, m } = p.form;
  const items = Array.isArray(p.value) ? (p.value as readonly unknown[]) : [];
  return (
    <fieldset className="sheet-card-row">
      <legend className="px-1 text-sm font-medium">{p.label}</legend>
      {items.length === 0 && <p className="text-caption text-muted-foreground">{m.listEmpty}</p>}
      {items.map((item, i) => (
        <div
          // biome-ignore lint/suspicious/noArrayIndexKey: an item of a literal list has no identity but its place
          key={`${i}:${items.length}`}
          className="flex items-start gap-2"
        >
          <div className="min-w-0 flex-1">
            <TypedValue
              form={p.form}
              type={p.item}
              label={m.item(String(i + 1))}
              value={item}
              depth={p.depth + 1}
              onChange={(v) => p.onChange(items.map((x, k) => (k === i ? v : x)))}
            />
          </div>
          <Button
            size="sm"
            variant="ghost"
            aria-label={m.itemRemove(String(i + 1))}
            disabled={!canEdit}
            onClick={() => p.onChange(items.filter((_, k) => k !== i))}
          >
            <Icon name="trash" />
          </Button>
        </div>
      ))}
      <div>
        <Button
          size="sm"
          variant="secondary"
          disabled={!canEdit}
          onClick={() => p.onChange([...items, emptyOf(p.item, types, p.depth + 1)])}
        >
          <Icon name="plus" />
          {m.itemAdd}
        </Button>
      </div>
    </fieldset>
  );
}

function ObjectValue(
  p: ValueProps & { readonly fields: Extract<Shape, { readonly kind: "object" }>["fields"] },
): ReactElement {
  const value = isObject(p.value) ? p.value : {};
  // The first field filled in of an object that is not there makes the whole object.
  const whole = isObject(p.value)
    ? p.value
    : Object.fromEntries(p.fields.map((f) => [f.name, emptyOf(f.type, p.form.types, p.depth + 1)]));
  return (
    <fieldset className="sheet-card-row">
      <legend className="px-1 text-sm font-medium">{p.label}</legend>
      <div className="sheet-fields">
        {p.fields.map((f) => (
          <TypedValue
            key={f.name}
            form={p.form}
            type={f.type}
            label={f.name}
            value={value[f.name]}
            depth={p.depth + 1}
            onChange={(v) => p.onChange({ ...whole, [f.name]: v })}
          />
        ))}
      </div>
    </fieldset>
  );
}

/** A literal of a type as fields: an object's one by one, a list's item by item (DAT-001). */
function TypedValue(p: ValueProps): ReactElement {
  const { canEdit, types, m } = p.form;
  const shape = shapeOf(p.type, types, p.depth);
  const nothing = parseType(p.type)?.nullable === true ? null : undefined;
  switch (shape.kind) {
    case "list":
      return <ListValue {...p} item={shape.item} />;
    case "object":
      return <ObjectValue {...p} fields={shape.fields} />;
    case "json":
      return <JsonArea form={p.form} label={m.jsonOf(p.label)} value={p.value} rows={3} onChange={p.onChange} />;
    case "bool":
      return (
        <Field label={p.label}>
          <Select
            label={p.label}
            options={[
              { value: "true", label: m.yes },
              { value: "false", label: m.no },
            ]}
            value={typeof p.value === "boolean" ? String(p.value) : ""}
            disabled={!canEdit}
            onValueChange={(v) => p.onChange(v === "true")}
          />
        </Field>
      );
    case "enum":
      return (
        <Field label={p.label}>
          <Select
            label={p.label}
            options={shape.members.map((e) => ({ value: e, label: e }))}
            value={typeof p.value === "string" ? p.value : ""}
            disabled={!canEdit}
            onValueChange={p.onChange}
          />
        </Field>
      );
    case "number":
      return (
        <Field label={p.label}>
          <Input
            type="number"
            step="any"
            dir="ltr"
            value={typeof p.value === "number" ? p.value : ""}
            disabled={!canEdit}
            onChange={(e) => p.onChange(e.target.value === "" ? (nothing ?? 0) : Number(e.target.value))}
          />
        </Field>
      );
    case "text":
      return (
        <Field label={p.label}>
          <Input
            dir="auto"
            value={typeof p.value === "string" ? p.value : ""}
            disabled={!canEdit}
            onChange={(e) => p.onChange(e.target.value === "" && nothing === null ? null : e.target.value)}
          />
        </Field>
      );
  }
}

interface LiteralProps {
  readonly type: string;
  readonly label: string;
  /** The label of the JSON text; the field's own with "(JSON)" by default. */
  readonly jsonLabel?: string | undefined;
  readonly help?: string | undefined;
  readonly invalid?: string | undefined;
  readonly json?: boolean | undefined;
}

/** A literal of `type`: in a form by default, or as JSON (`json`), with a button that changes between them. */
export function LiteralField(
  p: LiteralProps & {
    readonly form: ValueForm;
    readonly value: unknown;
    readonly problem?: string | undefined;
    readonly onChange: (value: unknown) => void;
  },
): ReactElement {
  const { form } = p;
  const { m } = form;
  const [asJson, setAsJson] = useState(p.json === true);
  const formless = shapeOf(p.type, form.types).kind === "json";
  const json = asJson || formless;
  return (
    <div className="flex flex-col gap-2">
      {json ? (
        <JsonArea
          // Another type can replace an untouched value, which the text then shows.
          key={p.type}
          form={form}
          label={p.jsonLabel ?? m.jsonOf(p.label)}
          help={p.help}
          invalid={p.invalid}
          value={p.value}
          problem={p.problem}
          onChange={p.onChange}
        />
      ) : (
        <>
          <TypedValue form={form} type={p.type} label={p.label} value={p.value} depth={0} onChange={p.onChange} />
          {p.help !== undefined && <p className="text-caption text-muted-foreground">{p.help}</p>}
          <Problem text={p.problem} />
        </>
      )}
      {!formless && (
        <div>
          <Button size="sm" variant="ghost" onClick={() => setAsJson(!asJson)}>
            <Icon name={json ? "list" : "braces"} />
            {json ? m.asForm : m.asJson}
          </Button>
        </div>
      )}
    </div>
  );
}

/** The value at a path of the source. */
export function ValueField({ path, ...p }: LiteralProps & { readonly path: Path }): ReactElement {
  const editor = useSource();
  return (
    <LiteralField
      {...p}
      form={editor}
      value={getAt(editor.source, path)}
      problem={useProblem(path, true)}
      onChange={(v) => editor.set(path, v)}
    />
  );
}
