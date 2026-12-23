// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Input, Select, type SelectOption, Textarea } from "@plux/ui";
import { Switch } from "@plux/ui/components/switch";
import { lazy, type ReactElement, type ReactNode, Suspense, useId, useState } from "react";
import { type Container, composeType, parseType } from "../state-designer/state-model.ts";
import type { SourceMessages } from "./source.messages.ts";
import { useProblem, useSource } from "./source-context.tsx";
import { exprOf, freeName, getAt, inMode, modeOf, type Path, renameKey, type ValueMode } from "./source-model.ts";
import { typeNames } from "./source-types.ts";
import { isObject, type Json } from "./use-document.ts";

const PxlEditor = lazy(() => import("../panels/pxl-editor.tsx"));

/** The value of a list's "nothing chosen" entry: no name, type or path is written this way. */
export const NONE = "-";

const text = (v: unknown): string => (typeof v === "string" ? v : "");

interface FieldProps {
  readonly path: Path;
  readonly label: string;
  readonly help?: string | undefined;
}

interface TextProps extends FieldProps {
  /** Keeps an empty text instead of removing the value, where the value is what makes its entry exist. */
  readonly keep?: boolean;
}

/** A line of text at a path; cleared, it removes the value. */
export function TextField(p: TextProps): ReactElement {
  const { source, set, canEdit } = useSource();
  return (
    <Field label={p.label} description={p.help} error={useProblem(p.path)}>
      <Input
        dir="ltr"
        value={text(getAt(source, p.path))}
        disabled={!canEdit}
        onChange={(e) => set(p.path, e.target.value === "" && p.keep !== true ? undefined : e.target.value)}
      />
    </Field>
  );
}

/** Several lines of text at a path, such as a GraphQL document. */
export function LongTextField(p: TextProps & { readonly rows?: number }): ReactElement {
  const { source, set, canEdit } = useSource();
  return (
    <Field label={p.label} description={p.help} error={useProblem(p.path)}>
      <Textarea
        dir="ltr"
        rows={p.rows ?? 5}
        value={text(getAt(source, p.path))}
        disabled={!canEdit}
        onChange={(e) => set(p.path, e.target.value === "" && p.keep !== true ? undefined : e.target.value)}
      />
    </Field>
  );
}

/** A whole number at a path; cleared, it removes the value. */
export function NumberField(p: FieldProps & { readonly min?: number }): ReactElement {
  const { source, set, canEdit } = useSource();
  const value = getAt(source, p.path);
  return (
    <Field label={p.label} description={p.help} error={useProblem(p.path)}>
      <Input
        type="number"
        dir="ltr"
        min={p.min ?? 0}
        value={typeof value === "number" ? value : ""}
        disabled={!canEdit}
        onChange={(e) => set(p.path, e.target.value === "" ? undefined : Number(e.target.value))}
      />
    </Field>
  );
}

/** A choice at a path. `fallback` is the value that holds when nothing is set, which choosing it leaves unset. */
export function ChoiceField(
  p: FieldProps & {
    readonly options: readonly SelectOption[];
    readonly fallback?: string;
    readonly placeholder?: string;
    readonly onChoose?: (value: string) => void;
  },
): ReactElement {
  const { source, set, canEdit } = useSource();
  const value = getAt(source, p.path);
  const shown = typeof value === "string" ? value : p.fallback;
  // A value the list does not have, from an import or a removed entry, stays visible and is not replaced.
  const options =
    shown === undefined || p.options.some((o) => o.value === shown)
      ? p.options
      : [{ value: shown, label: shown }, ...p.options];
  return (
    <Field label={p.label} description={p.help} error={useProblem(p.path)}>
      <Select
        label={p.label}
        options={options}
        value={shown ?? ""}
        {...(p.placeholder !== undefined && { placeholder: p.placeholder })}
        disabled={!canEdit}
        onValueChange={(v) => (p.onChoose ?? ((next) => set(p.path, next === p.fallback ? undefined : next)))(v)}
      />
    </Field>
  );
}

/** A switch with its label and a line of help; off, it removes the value. */
export function FlagField(p: FieldProps): ReactElement {
  const { source, set, canEdit } = useSource();
  const problem = useProblem(p.path);
  const id = useId();
  return (
    <div className="flex flex-col gap-1">
      <span className="flex items-center gap-2">
        <Switch
          id={id}
          size="sm"
          checked={getAt(source, p.path) === true}
          disabled={!canEdit}
          aria-describedby={`${id}-help`}
          onCheckedChange={(on) => set(p.path, on ? true : undefined)}
        />
        <label htmlFor={id} className="text-sm font-medium">
          {p.label}
        </label>
      </span>
      {p.help !== undefined && (
        <p id={`${id}-help`} className="text-caption text-muted-foreground">
          {p.help}
        </p>
      )}
      <Problem text={problem} />
    </div>
  );
}

/** A finding that belongs to a group of fields, not to one control. */
export function Problem({ text: message }: { readonly text: string | undefined }): ReactElement | null {
  return message === undefined ? null : (
    <p role="alert" className="text-sm text-destructive">
      {message}
    </p>
  );
}

type ShapeChoice = `${Container}${"" | "?"}`;

/**
 * A type expression in two lists: how many, then of what, from the declared types and the built-in ones. One the lists
 * cannot say, such as a list of lists, is edited as text.
 */
export function TypePicker(p: {
  readonly label: string;
  readonly help?: string | undefined;
  readonly problem?: string | undefined;
  /** The expression; empty for none. */
  readonly value: string;
  readonly names: readonly string[];
  readonly disabled: boolean;
  /** Offers "None", which removes the type. */
  readonly optional?: boolean;
  readonly m: SourceMessages;
  readonly onChange: (type: string | undefined) => void;
}): ReactElement {
  const { m, names } = p;
  const parts = parseType(p.value);
  if (p.value !== "" && parts === undefined) {
    return (
      <Field label={p.label} description={p.help} error={p.problem}>
        <Input dir="ltr" value={p.value} disabled={p.disabled} onChange={(e) => p.onChange(e.target.value)} />
      </Field>
    );
  }
  const base = parts?.base ?? NONE;
  const options = [
    ...(p.optional === true || parts === undefined ? [{ value: NONE, label: m.typeNone }] : []),
    ...(parts === undefined || names.includes(base) ? names : [base, ...names]).map((t) => ({ value: t, label: t })),
  ];
  const shapes: readonly { readonly value: ShapeChoice; readonly label: string }[] = [
    { value: "single", label: m.typeSingle },
    { value: "list", label: m.typeList },
    { value: "map", label: m.typeMap },
    { value: "single?", label: m.typeSingleNull },
    { value: "list?", label: m.typeListNull },
    { value: "map?", label: m.typeMapNull },
  ];
  return (
    <fieldset className="flex min-w-0 flex-col gap-2">
      <legend className="text-sm font-medium">{p.label}</legend>
      <div className="grid grid-cols-2 gap-2">
        <Select
          label={m.typeShapeOf(p.label)}
          options={shapes}
          value={parts === undefined ? "single" : `${parts.container}${parts.nullable ? "?" : ""}`}
          disabled={p.disabled || parts === undefined}
          onValueChange={(v) =>
            parts !== undefined &&
            p.onChange(composeType({ ...parts, container: v.replace("?", "") as Container, nullable: v.endsWith("?") }))
          }
        />
        <Select
          label={m.typeOf(p.label)}
          options={options}
          value={base}
          disabled={p.disabled}
          onValueChange={(v) =>
            p.onChange(
              v === NONE ? undefined : composeType({ container: "single", nullable: false, ...parts, base: v }),
            )
          }
        />
      </div>
      {p.help !== undefined && <p className="text-caption text-muted-foreground">{p.help}</p>}
      <Problem text={p.problem} />
    </fieldset>
  );
}

/** The type at a path of the source, chosen from the plugin's and the app's own types and the built-in ones. */
export function TypeField(
  p: FieldProps & {
    /** Offers "None", which removes the type. */
    readonly optional?: boolean;
    readonly onType?: (type: string) => void;
  },
): ReactElement {
  const { source, set, canEdit, types, m } = useSource();
  return (
    <TypePicker
      label={p.label}
      help={p.help}
      problem={useProblem(p.path)}
      value={text(getAt(source, p.path))}
      names={typeNames(types)}
      disabled={!canEdit}
      optional={p.optional === true}
      m={m}
      onChange={(next) => (next !== undefined && p.onType !== undefined ? p.onType(next) : set(p.path, next))}
    />
  );
}

/** A PXL expression at a path of the source, with completion and types from the validator's language service (PXL-007). */
export function ExpressionInput(p: {
  readonly path: Path;
  readonly label: string;
  readonly value: string;
  readonly onChange: (value: string) => void;
}): ReactElement {
  const { canEdit, pxl } = useSource();
  const service = pxl(p.path);
  const plain = (
    <Input
      dir="ltr"
      value={p.value}
      aria-label={p.label}
      readOnly={!canEdit}
      onChange={(e) => p.onChange(e.target.value)}
    />
  );
  return service === undefined ? (
    plain
  ) : (
    <Suspense fallback={plain}>
      <PxlEditor
        value={p.value}
        label={p.label}
        readOnly={!canEdit}
        source={service}
        onChange={p.onChange}
        onBlur={() => undefined}
      />
    </Suspense>
  );
}

/** An expression that is a property of its own, such as a transform; cleared, it removes the value. */
export function ExpressionField(p: FieldProps): ReactElement {
  const { source, set } = useSource();
  return (
    <Field label={p.label} description={p.help} error={useProblem(p.path)}>
      <ExpressionInput
        path={p.path}
        label={p.label}
        value={exprOf(getAt(source, p.path)) ?? ""}
        onChange={(v) => set(p.path, v === "" ? undefined : { $expr: v })}
      />
    </Field>
  );
}

/** A value that is text, a number, yes or no, an expression or JSON: the editor of its kind. */
function BoundInput(p: { readonly path: Path; readonly label: string; readonly mode: ValueMode }): ReactElement {
  const { source, set, canEdit, m } = useSource();
  const value = getAt(source, p.path);
  const [draft, setDraft] = useState(() => JSON.stringify(value));
  switch (p.mode) {
    case "expr":
      return (
        <ExpressionInput
          path={p.path}
          label={p.label}
          value={exprOf(value) ?? ""}
          onChange={(v) => set(p.path, { $expr: v })}
        />
      );
    case "bool":
      return (
        <Select
          label={p.label}
          options={[
            { value: "true", label: m.yes },
            { value: "false", label: m.no },
          ]}
          value={String(value === true)}
          disabled={!canEdit}
          onValueChange={(v) => set(p.path, v === "true")}
        />
      );
    case "number":
      return (
        <Input
          type="number"
          step="any"
          dir="ltr"
          aria-label={p.label}
          value={typeof value === "number" ? value : ""}
          disabled={!canEdit}
          onChange={(e) => set(p.path, Number(e.target.value))}
        />
      );
    case "text":
      return (
        <Input
          dir="ltr"
          aria-label={p.label}
          value={text(value)}
          disabled={!canEdit}
          onChange={(e) => set(p.path, e.target.value)}
        />
      );
    case "json":
      return (
        <Input
          dir="ltr"
          aria-label={p.label}
          value={draft}
          disabled={!canEdit}
          onChange={(e) => {
            setDraft(e.target.value);
            try {
              set(p.path, JSON.parse(e.target.value));
            } catch {
              // Kept as typed until it is JSON; the document keeps the last value that was.
            }
          }}
        />
      );
  }
}

function PairRow(p: {
  readonly path: Path;
  readonly name: string;
  readonly row: number;
  readonly bound: boolean;
  readonly literal: boolean;
  readonly taken: readonly string[];
}): ReactElement {
  const { source, set, canEdit, m } = useSource();
  const [name, setName] = useState(p.name);
  const at = [...p.path, p.name];
  const value = getAt(source, at);
  const problem = useProblem(at, true);
  const fault = name === "" ? m.rowNameEmpty : name !== p.name && p.taken.includes(name) ? m.rowNameTaken : undefined;
  const rename = (next: string) => {
    setName(next);
    const all = getAt(source, p.path);
    if (next !== "" && !p.taken.includes(next) && isObject(all)) {
      set(p.path, renameKey(all, p.name, next));
    }
  };
  const mode = modeOf(value);
  const modes: readonly { readonly value: ValueMode; readonly label: string }[] = [
    { value: "text", label: m.modeText },
    { value: "number", label: m.modeNumber },
    { value: "bool", label: m.modeBool },
    ...(p.literal ? [] : [{ value: "expr" as const, label: m.modeExpr }]),
    { value: "json", label: m.modeJson },
  ];
  return (
    <li className="flex flex-col gap-1">
      <div className="source-pair" data-bound={p.bound || undefined}>
        <Input
          dir="ltr"
          aria-label={m.rowName(String(p.row))}
          aria-invalid={fault !== undefined || undefined}
          value={name}
          disabled={!canEdit}
          onChange={(e) => rename(e.target.value)}
        />
        {p.bound && (
          <Select
            label={m.rowKind(p.name)}
            options={modes}
            value={mode}
            disabled={!canEdit}
            onValueChange={(v) => set(at, inMode(value, v as ValueMode))}
          />
        )}
        <BoundInput path={at} label={m.rowValue(p.name)} mode={p.bound ? mode : "text"} />
        <Button
          size="sm"
          variant="ghost"
          aria-label={m.rowRemove(p.name)}
          disabled={!canEdit}
          onClick={() => set(at, undefined)}
        >
          <Icon name="trash" />
        </Button>
      </div>
      <Problem text={fault ?? problem} />
    </li>
  );
}

/** Rows of a name and a value: parameters, whose values may be expressions, or headers, which are plain text. */
export function PairList(p: {
  readonly path: Path;
  readonly label: string;
  readonly help?: ReactNode;
  readonly add: string;
  /** The name a new row starts with. */
  readonly base: string;
  readonly bound: boolean;
  /** The values are fixed: the compiler takes no expression here. */
  readonly literal?: boolean;
}): ReactElement {
  const { source, set, canEdit } = useSource();
  const all = getAt(source, p.path);
  const pairs: Json = isObject(all) ? all : {};
  const names = Object.keys(pairs);
  return (
    <div className="flex flex-col gap-2">
      {p.help !== undefined && <p className="text-caption text-muted-foreground">{p.help}</p>}
      {names.length > 0 && (
        <ul aria-label={p.label} className="flex flex-col gap-2">
          {names.map((name, i) => (
            <PairRow
              // A row is where it is in the list: its name is what is typed into it.
              // biome-ignore lint/suspicious/noArrayIndexKey: renaming must not remount the row being typed in
              key={`${i}:${names.length}`}
              path={p.path}
              name={name}
              row={i + 1}
              bound={p.bound}
              literal={p.literal === true}
              taken={names.filter((n) => n !== name)}
            />
          ))}
        </ul>
      )}
      <div>
        <Button
          size="sm"
          variant="secondary"
          disabled={!canEdit}
          onClick={() => set([...p.path, freeName(p.base, names)], "")}
        >
          <Icon name="plus" />
          {p.add}
        </Button>
      </div>
    </div>
  );
}
