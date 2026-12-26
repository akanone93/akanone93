// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { limitDefault } from "@plux/schema";
import { Button, Field, Icon, Input, Select } from "@plux/ui";
import type { ReactElement } from "react";
import { FieldGrid } from "../../components/editor-sheet.tsx";
import { useProblem, useSource } from "./source-context.tsx";
import { ChoiceField, FlagField, NONE, NumberField, PairList, Problem } from "./source-fields.tsx";
import {
  addCondition,
  type Comparison,
  comparisonOn,
  type FieldKind,
  GROUPS,
  groupOf,
  inGroup,
  kindOfField,
  operatorsOf,
  regroup,
  removeAt,
  replaceAt,
  withOperator,
  withParam,
} from "./source-filter.ts";
import { configOf, type Path } from "./source-model.ts";
import { SourceFold } from "./source-section.tsx";
import { isObject, type Json } from "./use-document.ts";

interface CollectionField {
  readonly name: string;
  readonly type: string;
}

/** The fields of the collection a source reads; empty while none is chosen. */
function useCollectionFields(): readonly CollectionField[] {
  const { source, collections } = useSource();
  const chosen = collections.find((c) => c["key"] === configOf(source)["collection"]);
  const fields = Array.isArray(chosen?.["fields"]) ? (chosen["fields"] as readonly unknown[]).filter(isObject) : [];
  return fields.map((f) => ({ name: String(f["name"] ?? ""), type: String(f["type"] ?? "") }));
}

/** The literal a condition compares with, edited by the type of its field. */
function LiteralInput(p: {
  readonly kind: FieldKind;
  readonly list: boolean;
  readonly value: unknown;
  readonly onChange: (value: unknown) => void;
}): ReactElement {
  const { canEdit, m } = useSource();
  const parse = (text: string): unknown =>
    p.kind === "number" ? Number(text) : p.kind === "bool" ? text === "true" : text;
  if (p.list) {
    const items = Array.isArray(p.value) ? (p.value as readonly unknown[]) : [];
    return (
      <Field label={m.filterValues}>
        <Input
          dir="ltr"
          defaultValue={items.map(String).join(", ")}
          disabled={!canEdit}
          onChange={(e) =>
            p.onChange(
              e.target.value
                .split(",")
                .map((s) => s.trim())
                .filter((s) => s !== "")
                .map(parse),
            )
          }
        />
      </Field>
    );
  }
  if (p.kind === "bool") {
    return (
      <Field label={m.filterValue}>
        <Select
          label={m.filterValue}
          options={[
            { value: "true", label: m.yes },
            { value: "false", label: m.no },
          ]}
          value={String(p.value === true)}
          disabled={!canEdit}
          onValueChange={(v) => p.onChange(parse(v))}
        />
      </Field>
    );
  }
  return (
    <Field label={m.filterValue}>
      <Input
        dir="ltr"
        type={p.kind === "number" ? "number" : "text"}
        step="any"
        value={typeof p.value === "string" || typeof p.value === "number" ? p.value : ""}
        disabled={!canEdit}
        onChange={(e) => p.onChange(parse(e.target.value))}
      />
    </Field>
  );
}

interface NodeProps {
  readonly node: unknown;
  /** Where the node is in the source, for the problems the compiler finds at it. */
  readonly path: Path;
  readonly onChange: (node: unknown) => void;
  readonly onRemove: () => void;
}

/** One condition: a field, a comparison and what it is compared with. */
function ConditionRow(p: NodeProps & { readonly node: Comparison }): ReactElement {
  const { source, canEdit, m } = useSource();
  const fields = useCollectionFields();
  const problem = useProblem(p.path, true);
  const { node } = p;
  const type = fields.find((f) => f.name === node.field)?.type ?? "";
  const kind = kindOfField(type);
  const params = Object.keys(isObject(configOf(source)["params"]) ? (configOf(source)["params"] as Json) : {});
  const names =
    fields.some((f) => f.name === node.field) || node.field === "" ? fields : [{ name: node.field, type }, ...fields];
  const operators = operatorsOf(type);
  const labels = m as unknown as Readonly<Record<string, string>>;
  const compared = node.op !== "isNull" && node.op !== "notNull";
  const bound = node.param !== undefined;
  return (
    <li className="flex flex-col gap-1">
      <div className="flex items-end gap-2">
        <div className="sheet-fields min-w-0 flex-1">
          <Field label={m.filterField}>
            <Select
              label={m.filterField}
              options={names.map((f) => ({ value: f.name, label: f.name }))}
              value={node.field}
              disabled={!canEdit}
              onValueChange={(name) => p.onChange(comparisonOn(name, fields.find((f) => f.name === name)?.type ?? ""))}
            />
          </Field>
          <Field label={m.filterOp}>
            <Select
              label={m.filterOp}
              options={operators.map((op) => ({ value: op, label: labels[`op_${op}`] ?? op }))}
              value={node.op}
              disabled={!canEdit}
              onValueChange={(op) => p.onChange(withOperator(node, op, type))}
            />
          </Field>
          {compared && params.length > 0 && (
            <Field label={m.filterWith}>
              <Select
                label={m.filterWith}
                options={[
                  { value: "value", label: m.filterLiteral },
                  { value: "param", label: m.filterParam },
                ]}
                value={bound ? "param" : "value"}
                disabled={!canEdit}
                onValueChange={(v) =>
                  p.onChange(v === "param" ? withParam(node, params[0] ?? "") : comparisonOn(node.field, type, node.op))
                }
              />
            </Field>
          )}
          {compared && bound && (
            <Field label={m.filterParamName}>
              <Select
                label={m.filterParamName}
                options={params.map((name) => ({ value: name, label: name }))}
                value={node.param ?? ""}
                disabled={!canEdit}
                onValueChange={(name) => p.onChange(withParam(node, name))}
              />
            </Field>
          )}
          {compared && !bound && (
            <LiteralInput
              key={`${node.field}:${node.op}`}
              kind={kind}
              list={node.op === "in"}
              value={node.value}
              onChange={(value) => p.onChange({ ...node, value })}
            />
          )}
        </div>
        <Button size="sm" variant="ghost" aria-label={m.filterRemove} disabled={!canEdit} onClick={p.onRemove}>
          <Icon name="trash" />
        </Button>
      </div>
      <Problem text={problem} />
    </li>
  );
}

/** A group of conditions: all, any or the opposite of what is in it. Groups hold groups. */
function GroupBox(p: NodeProps & { readonly root: boolean }): ReactElement {
  const { canEdit, m } = useSource();
  const fields = useCollectionFields();
  const { key, items } = groupOf(p.node);
  const labels = { and: m.filterAll, or: m.filterAny, not: m.filterNot };
  const first = fields[0];
  const fresh = first === undefined ? undefined : comparisonOn(first.name, first.type);
  const write = (next: readonly unknown[]) => p.onChange(inGroup(key, next));
  return (
    <fieldset className="sheet-card-row" aria-label={m.filterGroup}>
      <div className="flex items-end gap-2">
        <div className="min-w-0 flex-1">
          <Field label={m.filterMatch}>
            <Select
              label={m.filterMatch}
              options={GROUPS.map((g) => ({ value: g, label: labels[g] }))}
              value={key}
              disabled={!canEdit}
              onValueChange={(g) => p.onChange(regroup(p.node, g))}
            />
          </Field>
        </div>
        {!p.root && (
          <Button size="sm" variant="ghost" disabled={!canEdit} onClick={p.onRemove}>
            <Icon name="trash" />
            {m.filterRemoveGroup}
          </Button>
        )}
      </div>
      <ul className="flex flex-col gap-3">
        {items.map((item, i) => (
          <FilterNode
            // biome-ignore lint/suspicious/noArrayIndexKey: a condition has no identity but its place in the group
            key={`${i}:${items.length}`}
            node={item}
            path={[...p.path, key, ...(key === "not" ? [] : [i])]}
            onChange={(next) => write(replaceAt(items, i, next))}
            onRemove={() => (items.length === 1 ? p.onRemove() : write(removeAt(items, i)))}
          />
        ))}
      </ul>
      {key !== "not" && (
        <div className="flex gap-2">
          <Button
            size="sm"
            variant="secondary"
            disabled={!canEdit || fresh === undefined}
            onClick={() => write([...items, fresh])}
          >
            <Icon name="plus" />
            {m.filterAdd}
          </Button>
          <Button
            size="sm"
            variant="ghost"
            disabled={!canEdit || fresh === undefined}
            onClick={() => write([...items, { or: [fresh] }])}
          >
            {m.filterAddGroup}
          </Button>
        </div>
      )}
    </fieldset>
  );
}

function FilterNode(p: NodeProps): ReactElement {
  return isObject(p.node) && typeof p.node["field"] === "string" ? (
    <ConditionRow {...p} node={p.node as unknown as Comparison} />
  ) : (
    <li>
      <GroupBox {...p} root={false} />
    </li>
  );
}

const FILTER: Path = ["config", "filter"];

function FilterSection(): ReactElement {
  const { source, set, canEdit, m } = useSource();
  const fields = useCollectionFields();
  const filter = configOf(source)["filter"];
  const first = fields[0];
  const single = isObject(filter) && typeof filter["field"] === "string";
  return (
    <div className="flex flex-col gap-2">
      <h4 className="text-sm font-medium">{m.filter}</h4>
      {filter === undefined && <p className="text-caption text-muted-foreground">{m.filterHelp}</p>}
      {single && (
        <ul>
          <FilterNode
            node={filter}
            path={FILTER}
            onChange={(node) => set(FILTER, node)}
            onRemove={() => set(FILTER, undefined)}
          />
        </ul>
      )}
      {filter !== undefined && !single && (
        <GroupBox
          root
          node={filter}
          path={FILTER}
          onChange={(node) => set(FILTER, node)}
          onRemove={() => set(FILTER, undefined)}
        />
      )}
      {(filter === undefined || single) && (
        <div>
          <Button
            size="sm"
            variant="secondary"
            disabled={!canEdit || first === undefined}
            onClick={() =>
              first !== undefined && set(FILTER, addCondition(filter, comparisonOn(first.name, first.type)))
            }
          >
            <Icon name="plus" />
            {m.filterAdd}
          </Button>
        </div>
      )}
    </div>
  );
}

/** A database source: the collection it watches, which records, in which order and how many (DB-006). */
export function DatabaseEssentials(): ReactElement {
  const { source, collections, set, m } = useSource();
  const fields = useCollectionFields();
  const ordered = configOf(source)["orderBy"] !== undefined;
  const sortable = fields.filter((f) => kindOfField(f.type) !== "other");
  const max = String(limitDefault("db.queryRows"));
  return (
    <>
      <ChoiceField
        path={["config", "collection"]}
        label={m.collection}
        help={collections.length === 0 ? m.collectionNone : undefined}
        placeholder={m.collectionChoose}
        options={collections.map((c) => ({ value: String(c["key"] ?? ""), label: String(c["key"] ?? "") }))}
      />
      <FilterSection />
      <FieldGrid>
        <ChoiceField
          path={["config", "orderBy"]}
          label={m.orderBy}
          fallback={NONE}
          options={[{ value: NONE, label: m.orderNone }, ...sortable.map((f) => ({ value: f.name, label: f.name }))]}
          onChoose={(v) => {
            const config = { ...configOf(source), orderBy: v === NONE ? undefined : v };
            const { descending, orderBy, ...rest } = config as Json;
            // Without an order there is no direction, which the compiler refuses.
            set(
              ["config"],
              orderBy === undefined ? rest : { ...rest, orderBy, ...(descending !== undefined && { descending }) },
            );
          }}
        />
        {ordered && <FlagField path={["config", "descending"]} label={m.descending} />}
        <NumberField path={["config", "limit"]} label={m.limit} help={m.limitHelp(max)} />
        <NumberField path={["config", "offset"]} label={m.offset} />
      </FieldGrid>
    </>
  );
}

/** The parameters a database source's conditions take their values from. */
export function DatabaseParams(): ReactElement {
  const { source, m } = useSource();
  const params = configOf(source)["params"];
  return (
    <SourceFold
      id="params"
      icon="list"
      title={m.params}
      under={[["config", "params"]]}
      set={isObject(params) ? Object.keys(params).length : 0}
    >
      <PairList
        path={["config", "params"]}
        label={m.params}
        help={m.paramsHelpDb}
        add={m.paramAdd}
        base="param"
        bound
      />
    </SourceFold>
  );
}
