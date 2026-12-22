// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Input, Select, Textarea } from "@plux/ui";
import { type ReactElement, useState } from "react";
import { parseType } from "../state-designer/state-model.ts";
import { useProblem, useSource } from "./source-context.tsx";
import { Problem } from "./source-fields.tsx";
import { getAt, type Path } from "./source-model.ts";
import { emptyOf, type Shape, shapeOf } from "./source-types.ts";
import { isObject } from "./use-document.ts";

interface ValueProps {
  readonly type: string;
  readonly label: string;
  readonly value: unknown;
  readonly depth: number;
  readonly onChange: (value: unknown) => void;
}

/** A value as JSON text: what is typed stays as typed, and each text that is JSON is written. */
export function JsonText(p: {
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
  const { canEdit, m } = useSource();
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

function ListValue(p: ValueProps & { readonly item: string }): ReactElement {
  const { canEdit, types, m } = useSource();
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
  return (
    <fieldset className="sheet-card-row">
      <legend className="px-1 text-sm font-medium">{p.label}</legend>
      <div className="sheet-fields">
        {p.fields.map((f) => (
          <TypedValue
            key={f.name}
            type={f.type}
            label={f.name}
            value={value[f.name]}
            depth={p.depth + 1}
            onChange={(v) => p.onChange({ ...value, [f.name]: v })}
          />
        ))}
      </div>
    </fieldset>
  );
}

/** A literal of a type as fields: an object's one by one, a list's item by item (DAT-001). */
function TypedValue(p: ValueProps): ReactElement {
  const { canEdit, types, m } = useSource();
  const shape = shapeOf(p.type, types, p.depth);
  const nothing = parseType(p.type)?.nullable === true ? null : undefined;
  switch (shape.kind) {
    case "list":
      return <ListValue {...p} item={shape.item} />;
    case "object":
      return <ObjectValue {...p} fields={shape.fields} />;
    case "json":
      return <JsonText label={m.jsonOf(p.label)} value={p.value} rows={3} onChange={p.onChange} />;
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

/** The value at a path, a literal of `type`: in a form by default, or as JSON (`json`), with a button that changes between them. */
export function ValueField(p: {
  readonly path: Path;
  readonly type: string;
  readonly label: string;
  /** The label of the JSON text; the field's own with "(JSON)" by default. */
  readonly jsonLabel?: string;
  readonly help?: string;
  readonly invalid?: string;
  readonly json?: boolean;
}): ReactElement {
  const { source, set, types, m } = useSource();
  const problem = useProblem(p.path, true);
  const [asJson, setAsJson] = useState(p.json === true);
  const value = getAt(source, p.path);
  const formless = shapeOf(p.type, types).kind === "json";
  const json = asJson || formless;
  return (
    <div className="flex flex-col gap-2">
      {json ? (
        <JsonText
          // Another type can replace an untouched value, which the text then shows.
          key={p.type}
          label={p.jsonLabel ?? m.jsonOf(p.label)}
          help={p.help}
          invalid={p.invalid}
          value={value}
          problem={problem}
          onChange={(v) => set(p.path, v)}
        />
      ) : (
        <>
          <TypedValue type={p.type} label={p.label} value={value} depth={0} onChange={(v) => set(p.path, v)} />
          {p.help !== undefined && <p className="text-caption text-muted-foreground">{p.help}</p>}
          <Problem text={problem} />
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
