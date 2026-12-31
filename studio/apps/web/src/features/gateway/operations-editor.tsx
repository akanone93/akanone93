// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { create } from "@bufbuild/protobuf";
import {
  type ConfigBinding,
  ConfigBindingSchema,
  ConfigTier,
  UpstreamConfirmationSchema,
  type UpstreamOperation,
  UpstreamOperationSchema,
  type UpstreamTransaction,
  UpstreamTransactionSchema,
} from "@plux/api";
import { Button, Field, Input, Select } from "@plux/ui";
import { Checkbox } from "@plux/ui/components/checkbox";
import { type ReactElement, type ReactNode, useId } from "react";
import { usePluginChoices } from "../data/scope.tsx";
import { uuidv7 } from "../plugin-canvas/screens.ts";
import type { GatewayMessages } from "./gateway.messages.ts";
import { useConfigValues } from "./use-gateway.ts";

/** An operation as the form edits it: the message itself, and a key that tells the rows apart. */
export interface OperationDraft {
  readonly key: string;
  readonly value: UpstreamOperation;
}

export const operationDraft = (value: UpstreamOperation): OperationDraft => ({ key: uuidv7(), value });

type Place = Exclude<ConfigBinding["location"]["case"], undefined>;
const PLACES: readonly Place[] = ["jsonPointer", "header", "pathParam", "queryParam"];

const toggled = (list: readonly string[], item: string) =>
  list.includes(item) ? list.filter((x) => x !== item) : [...list, item];

/** A labelled group of checkboxes over a list of strings; an empty choice has the meaning the label states. */
function Checks(props: {
  readonly label: string;
  readonly options: readonly { readonly value: string; readonly label: string }[];
  readonly value: readonly string[];
  readonly onChange: (value: string[]) => void;
}): ReactElement {
  const id = useId();
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="text-label">{props.label}</legend>
      <div className="flex flex-wrap gap-3">
        {props.options.map((o) => (
          <span key={o.value} className="flex items-center gap-1.5 text-body">
            <Checkbox
              id={`${id}-${o.value}`}
              checked={props.value.includes(o.value)}
              onCheckedChange={() => props.onChange(toggled(props.value, o.value))}
            />
            <label htmlFor={`${id}-${o.value}`}>{o.label}</label>
          </span>
        ))}
      </div>
    </fieldset>
  );
}

function Flag(props: { readonly label: string; readonly checked: boolean; readonly onChange: (on: boolean) => void }) {
  const id = useId();
  return (
    <span className="flex items-center gap-2 text-body">
      <Checkbox id={id} checked={props.checked} onCheckedChange={(v) => props.onChange(v === true)} />
      <label htmlFor={id}>{props.label}</label>
    </span>
  );
}

/** Where in the request body the confirmed amount, currency and payee are (SEC-028). */
function TransactionFields(props: {
  readonly value: UpstreamTransaction;
  readonly m: GatewayMessages;
  readonly onChange: (value: UpstreamTransaction) => void;
}): ReactElement {
  const { value, m, onChange } = props;
  const field = (key: "amount" | "currency" | "payee" | "summary", label: string) => (
    <Field label={label}>
      <Input
        dir="ltr"
        placeholder={`/${key}`}
        value={value[key]}
        onChange={(e) => onChange(create(UpstreamTransactionSchema, { ...value, [key]: e.target.value }))}
      />
    </Field>
  );
  return (
    <div className="flex flex-col gap-2">
      <p className="text-caption text-muted-foreground">{m.opPointersHint}</p>
      <div className="grid grid-cols-2 gap-3">
        {field("amount", m.opAmount)}
        {field("currency", m.opCurrency)}
        {field("payee", m.opPayee)}
        {field("summary", m.opSummary)}
      </div>
    </div>
  );
}

/** One server-held value the gateway puts into the request (DAT-091), and where. */
function BindingRow(props: {
  readonly value: ConfigBinding;
  readonly keys: readonly string[];
  readonly transaction: boolean;
  readonly m: GatewayMessages;
  readonly onChange: (value: ConfigBinding) => void;
  readonly onRemove: () => void;
}): ReactElement {
  const { value, m } = props;
  const set = (change: Partial<Pick<ConfigBinding, "key" | "location" | "display" | "label">>) =>
    props.onChange(create(ConfigBindingSchema, { ...value, ...change }));
  const place = value.location.case ?? "jsonPointer";
  const keys = value.key === "" || props.keys.includes(value.key) ? props.keys : [value.key, ...props.keys];
  const places: Readonly<Record<Place, string>> = {
    jsonPointer: m.placeBody,
    header: m.placeHeader,
    pathParam: m.placePath,
    queryParam: m.placeQuery,
  };
  return (
    <div className="flex flex-col gap-2">
      <div className="grid grid-cols-3 gap-3">
        <Field label={m.bindingKey}>
          <Select
            label={m.bindingKey}
            placeholder={m.bindingKey}
            options={keys.map((k) => ({ value: k, label: k }))}
            {...(value.key !== "" && { value: value.key })}
            onValueChange={(key) => set({ key })}
          />
        </Field>
        <Field label={m.bindingPlace}>
          <Select
            label={m.bindingPlace}
            options={PLACES.map((p) => ({ value: p, label: places[p] }))}
            value={place}
            onValueChange={(p) => set({ location: { case: p as Place, value: value.location.value ?? "" } })}
          />
        </Field>
        <Field label={place === "jsonPointer" ? m.bindingPointer : m.bindingName}>
          <Input
            dir="ltr"
            value={value.location.value ?? ""}
            onChange={(e) => set({ location: { case: place, value: e.target.value } })}
          />
        </Field>
      </div>
      <div className="flex flex-wrap items-end gap-3">
        {props.transaction && place === "jsonPointer" && (
          <>
            <Flag label={m.bindingDisplay} checked={value.display} onChange={(display) => set({ display })} />
            {value.display && (
              <Field label={m.bindingLabel}>
                <Input value={value.label} onChange={(e) => set({ label: e.target.value })} />
              </Field>
            )}
          </>
        )}
        <Button variant="ghost" size="sm" onClick={props.onRemove}>
          {m.removeBinding}
        </Button>
      </div>
    </div>
  );
}

function OperationCard(props: {
  readonly value: UpstreamOperation;
  readonly methods: readonly string[];
  readonly levels: readonly string[];
  readonly plugins: readonly { readonly value: string; readonly label: string }[];
  readonly configKeys: readonly string[];
  readonly nameError: string | undefined;
  readonly m: GatewayMessages;
  readonly onChange: (value: UpstreamOperation) => void;
  readonly onRemove: () => void;
}): ReactElement {
  const { value: op, m } = props;
  const set = (change: Partial<Omit<UpstreamOperation, "$typeName" | "$unknown">>) =>
    props.onChange(create(UpstreamOperationSchema, { ...op, ...change }));
  // An operation is confirmed in one form at most, so choosing one drops the other.
  const confirmWith = (form: Partial<Pick<UpstreamOperation, "transaction" | "confirmation">>) =>
    props.onChange(
      create(UpstreamOperationSchema, {
        name: op.name,
        methods: op.methods,
        pathPrefix: op.pathPrefix,
        requiresAssurance: op.requiresAssurance,
        plugins: op.plugins,
        bindings: op.bindings,
        ...form,
      }),
    );
  const setBinding = (at: number, next: ConfigBinding | undefined) =>
    set({ bindings: op.bindings.flatMap((b, i) => (i !== at ? [b] : next === undefined ? [] : [next])) });
  const plugins = [
    ...props.plugins,
    ...op.plugins.filter((k) => !props.plugins.some((p) => p.value === k)).map((k) => ({ value: k, label: k })),
  ];
  return (
    <fieldset className="flex flex-col gap-3 rounded-lg border border-border p-3">
      <legend className="px-1 font-mono text-label">{op.name === "" ? m.newOperation : op.name}</legend>
      <div className="grid grid-cols-2 gap-3">
        <Field label={m.opName} {...(props.nameError === undefined ? {} : { error: props.nameError })}>
          <Input dir="ltr" value={op.name} onChange={(e) => set({ name: e.target.value.trim() })} />
        </Field>
        <Field label={m.opPath}>
          <Input
            dir="ltr"
            placeholder="/transfers"
            value={op.pathPrefix}
            onChange={(e) => set({ pathPrefix: e.target.value.trim() })}
          />
        </Field>
      </div>
      <Checks
        label={m.opMethods}
        options={props.methods.map((x) => ({ value: x, label: x }))}
        value={op.methods}
        onChange={(methods) => set({ methods })}
      />
      <Field label={m.opAssurance}>
        <Select
          label={m.opAssurance}
          options={[
            { value: "upstream", label: m.opAssuranceUpstream },
            ...props.levels.map((l) => ({ value: l, label: l })),
          ]}
          value={op.requiresAssurance === "" ? "upstream" : op.requiresAssurance}
          onValueChange={(v) => set({ requiresAssurance: v === "upstream" ? "" : v })}
        />
      </Field>
      {plugins.length > 0 && (
        <Checks label={m.opPlugins} options={plugins} value={op.plugins} onChange={(v) => set({ plugins: v })} />
      )}
      <Flag
        label={m.opTransaction}
        checked={op.transaction !== undefined}
        onChange={(on) => confirmWith(on ? { transaction: create(UpstreamTransactionSchema) } : {})}
      />
      {op.transaction !== undefined && (
        <TransactionFields value={op.transaction} m={m} onChange={(transaction) => set({ transaction })} />
      )}
      <Flag
        label={m.opConfirmation}
        checked={op.confirmation !== undefined}
        onChange={(on) => confirmWith(on ? { confirmation: create(UpstreamConfirmationSchema) } : {})}
      />
      {op.confirmation !== undefined && (
        <Field label={m.opContent}>
          <Input
            dir="ltr"
            placeholder="/content"
            value={op.confirmation.content}
            onChange={(e) => set({ confirmation: create(UpstreamConfirmationSchema, { content: e.target.value }) })}
          />
        </Field>
      )}
      {op.bindings.map((b, i) => (
        <BindingRow
          // biome-ignore lint/suspicious/noArrayIndexKey: every field of a row is controlled, and a binding has no id
          key={i}
          value={b}
          keys={props.configKeys}
          transaction={op.transaction !== undefined}
          m={m}
          onChange={(next) => setBinding(i, next)}
          onRemove={() => setBinding(i, undefined)}
        />
      ))}
      <div className="flex flex-wrap gap-2">
        {props.configKeys.length > 0 && (
          <Button
            variant="secondary"
            size="sm"
            onClick={() =>
              set({
                bindings: [
                  ...op.bindings,
                  create(ConfigBindingSchema, { location: { case: "jsonPointer", value: "" } }),
                ],
              })
            }
          >
            {m.addBinding}
          </Button>
        )}
        <Button variant="ghost" size="sm" onClick={props.onRemove}>
          {m.removeOperation}
        </Button>
      </div>
    </fieldset>
  );
}

/** The named operations of an upstream (SEC-027, SEC-080): what each covers and what it asks for. */
export function OperationsEditor(props: {
  readonly value: readonly OperationDraft[];
  readonly methods: readonly string[];
  readonly levels: readonly string[];
  readonly app: string;
  readonly environmentId: string;
  /** Said under an operation without a name once the person tried to save. */
  readonly nameError: string | undefined;
  readonly m: GatewayMessages;
  readonly onChange: (value: readonly OperationDraft[]) => void;
}): ReactElement {
  const { value, m, onChange } = props;
  const plugins = (usePluginChoices(props.app).data ?? []).map((p) => ({ value: p.key, label: p.name }));
  const configKeys = (useConfigValues(props.app, props.environmentId).data?.values ?? [])
    .filter((v) => v.tier === ConfigTier.SERVER_BOUND)
    .map((v) => v.key);
  const hint: ReactNode = value.length === 0 ? m.noOperations : m.operationsHint;
  return (
    <fieldset className="flex flex-col gap-3">
      <legend className="text-label">{m.fieldOperations}</legend>
      <p className="text-caption text-muted-foreground">{hint}</p>
      {value.map((o) => (
        <OperationCard
          key={o.key}
          value={o.value}
          methods={props.methods}
          levels={props.levels}
          plugins={plugins}
          configKeys={configKeys}
          nameError={o.value.name === "" ? props.nameError : undefined}
          m={m}
          onChange={(next) => onChange(value.map((x) => (x.key === o.key ? { ...x, value: next } : x)))}
          onRemove={() => onChange(value.filter((x) => x.key !== o.key))}
        />
      ))}
      <div>
        <Button
          variant="secondary"
          size="sm"
          onClick={() => onChange([...value, operationDraft(create(UpstreamOperationSchema))])}
        >
          {m.addOperation}
        </Button>
      </div>
    </fieldset>
  );
}
