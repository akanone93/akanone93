// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useLingui } from "@lingui/react";
import { Button, Field, Icon, Input, Select } from "@plux/ui";
import { Handle, type NodeProps, Position } from "@xyflow/react";
import { lazy, Suspense, useState } from "react";
import { StepChannelPanel } from "../channels/channel-panel.tsx";
import { channelMessages } from "../channels/channels.messages.ts";
import { readsAny, sensitivePaths, smsTemplatesOf } from "../channels/model.ts";
import { useContents } from "../editor/editor-provider.tsx";
import type { ActionGraphMessages } from "./action-graph.messages.ts";
import { useGraph } from "./graph-context.ts";
import {
  addAfterPortRecipe,
  calleeChoice,
  canConnect,
  changeStepRecipe,
  connectRecipe,
  entryOf,
  exprOf,
  fieldsOf,
  freshId,
  inputAt,
  literalText,
  literalValue,
  makeEntryRecipe,
  type Port,
  portsOf,
  removeStepRecipe,
  type Step,
  type StepField,
  setInputRecipe,
  targetOf,
} from "./graph-model.ts";

const PxlEditor = lazy(() => import("../panels/pxl-editor.tsx"));

const NONE = "-";

function InputRow({
  step,
  field,
  refuse,
}: {
  step: Step;
  field: StepField;
  /** Why a value may not be written here; undefined when it may. */
  refuse?: (value: unknown) => string | undefined;
}) {
  const g = useGraph();
  const value = inputAt(step, field.path);
  const expr = exprOf(value);
  const label = field.name;
  const group = `graph:${step.id}:${field.path.join(".")}`;
  const [refused, setRefused] = useState<string>();
  const set = (v: unknown) => {
    const why = refuse?.(v);
    setRefused(why);
    if (why === undefined) {
      g.apply(setInputRecipe(g.location, step.id, field.path, v), group);
    }
  };
  // An empty expression is not a document (SCH-011), so the choice of PXL is held here until there is one.
  const [wanted, setWanted] = useState(false);
  const pxl = wanted || expr !== undefined;
  const toggle = () => {
    setWanted(!pxl);
    if (pxl) {
      if (expr !== undefined) {
        set(literalValue(expr, field.type));
      }
    } else if (literalText(value) !== "") {
      set({ $expr: literalText(value) });
    }
  };
  // The same editor for an expression not typed yet: another one would take the focus at the first character.
  const source = pxl ? g.pxlSource(step, field) : undefined;
  const write = (text: string) => {
    setWanted(true);
    set(text === "" ? undefined : { $expr: text });
  };
  const plain = (
    <Input
      value={expr ?? ""}
      readOnly={!g.canEdit}
      aria-label={g.m.pxlNamed(label)}
      onChange={(e) => write(e.target.value)}
    />
  );
  return (
    <div className="flex flex-col gap-1">
      <Field label={field.required ? `${label} (${g.m.required})` : label} description={field.type}>
        {!pxl ? (
          <Input
            value={literalText(value)}
            readOnly={!g.canEdit}
            aria-label={g.m.valueNamed(label)}
            onChange={(e) => set(literalValue(e.target.value, field.type))}
          />
        ) : source === undefined ? (
          plain
        ) : (
          <Suspense fallback={plain}>
            <PxlEditor
              value={expr ?? ""}
              label={g.m.pxlNamed(label)}
              readOnly={!g.canEdit}
              source={source}
              onChange={write}
              onBlur={() => undefined}
            />
          </Suspense>
        )}
      </Field>
      <Button size="sm" variant="ghost" aria-pressed={pxl} disabled={!g.canEdit} onClick={toggle}>
        <Icon name="pencil-simple" />
        {g.m.pxl}
      </Button>
      {refused !== undefined && (
        <p role="alert" className="text-caption text-danger">
          {refused}
        </p>
      )}
    </div>
  );
}

/** The flow a `callFlow` step runs, or the function an `invokeFunction` step calls, from the plugin's (ACT-061, FN-012). */
function CalleeRow({ step }: { step: Step }) {
  const g = useGraph();
  const choice = calleeChoice(step, g.catalogue);
  if (choice === undefined || exprOf(step.input?.[choice.field]) !== undefined) {
    return null;
  }
  const none = choice.names.length === 0;
  return (
    <Field
      label={`${choice.field} (${g.m.required})`}
      description={choice.group === "function" && none ? g.m.noFunctionsHow : undefined}
    >
      <Select
        label={choice.field}
        value={choice.now}
        placeholder={
          choice.group === "flow" ? (none ? g.m.noFlows : g.m.chooseFlow) : none ? g.m.noFunctions : g.m.chooseFunction
        }
        options={choice.names.map((f) => ({ value: f, label: f }))}
        disabled={!g.canEdit || none}
        onValueChange={(v) => g.apply(setInputRecipe(g.location, step.id, [choice.field], v))}
      />
    </Field>
  );
}

/** An input that names something declared elsewhere, such as an event of the component (`emitEvent`), from what is. */
function NameRow({ step, field, names }: { step: Step; field: StepField; names: readonly string[] }) {
  const g = useGraph();
  const now = literalText(inputAt(step, field.path));
  // A name nothing declares any more stays shown as it is.
  const options = now === "" || names.includes(now) ? names : [...names, now];
  return (
    <Field
      label={`${field.name} (${g.m.required})`}
      description={options.length === 0 ? g.m.declaredWhere(field.ref ?? "") : undefined}
    >
      <Select
        label={field.name}
        value={now}
        placeholder={options.length === 0 ? g.m.noDeclaredEvents : g.m.chooseEvent}
        options={options.map((n) => ({ value: n, label: n }))}
        disabled={!g.canEdit || options.length === 0}
        onValueChange={(v) => g.apply(setInputRecipe(g.location, step.id, field.path, v))}
      />
    </Field>
  );
}

/** The control of one input: a list where what it names is declared, else a value or an expression. */
function FieldRow({ step, field }: { step: Step; field: StepField }) {
  const g = useGraph();
  const names = g.names[field.ref ?? ""];
  return names === undefined || exprOf(inputAt(step, field.path)) !== undefined ? (
    <InputRow step={step} field={field} />
  ) : (
    <NameRow step={step} field={field} names={names.map((n) => n.name)} />
  );
}

/** The quick add of an SMS after a success or failure branch (STU-148). */
function AddSms({ step, port }: { readonly step: Step; readonly port: Port }) {
  const g = useGraph();
  const channel = channelMessages(useLingui().i18n);
  const entry = g.catalogue.find((e) => e.group === "builtin" && e.action === "sendSms");
  if (entry === undefined) {
    return null;
  }
  return (
    <Button
      size="sm"
      variant="ghost"
      onClick={() =>
        g.apply(addAfterPortRecipe(g.location, entry, freshId(g.steps, entry.action), g.catalogue, step.id, port))
      }
    >
      <Icon name="plus" />
      {channel.addSms(port.name)}
    </Button>
  );
}

/** The form of `sendSms`: a template of the plugin, its parameters, and the recipient (CHN-027). */
function SmsFields({ step, fields }: { readonly step: Step; readonly fields: readonly StepField[] }) {
  const g = useGraph();
  const channel = channelMessages(useLingui().i18n);
  const docs = useContents();
  // Wherever the layout puts the plugin's document.
  const plugin = Object.entries(docs).find(([path]) => path === "plugin.json" || path.endsWith("/plugin.json"))?.[1];
  const templates = smsTemplatesOf(plugin);
  const chosen = inputAt(step, ["template"]);
  const template = templates.find((t) => t.key === chosen);
  const to = fields.find((f) => f.name === "to");
  const sensitive = sensitivePaths(docs["app.json"], plugin, docs[g.location.path]);
  const refuse = (v: unknown) => (readsAny(v, sensitive) ? channel.sensitiveRefused : undefined);
  return (
    <>
      <Field label={`${channel.template} (${g.m.required})`}>
        <Select
          label={channel.template}
          value={template?.key ?? NONE}
          disabled={!g.canEdit}
          options={[{ value: NONE, label: g.m.nowhere }, ...templates.map((t) => ({ value: t.key, label: t.key }))]}
          onValueChange={(v) =>
            g.apply(
              changeStepRecipe(g.location, step.id, (s) => {
                // Another template has other parameters; without one the compiler says that it is missing.
                const { template: _template, params: _params, ...rest } = (s["input"] ?? {}) as Record<string, unknown>;
                s["input"] = v === NONE ? rest : { ...rest, template: v };
              }),
            )
          }
        />
      </Field>
      {templates.length === 0 && <p className="text-caption text-muted-foreground">{channel.noTemplates}</p>}
      {template?.params.map((p) => (
        <InputRow
          key={p.name}
          refuse={refuse}
          step={step}
          field={{
            path: ["params", p.name],
            name: p.name,
            type: p.type,
            required: p.required,
            description: "",
          }}
        />
      ))}
      {to !== undefined && <InputRow step={step} field={to} />}
    </>
  );
}

function PortRow({ step, port, m }: { step: Step; port: Port; m: ActionGraphMessages }) {
  const g = useGraph();
  const target = targetOf(step, port);
  const options = [
    { value: NONE, label: m.nowhere },
    ...g.steps.filter((s) => canConnect(g.steps, step.id, s.id)).map((s) => ({ value: s.id, label: s.id })),
  ];
  return (
    <div className="relative flex flex-col gap-1">
      {/* The list's name, shown: without it every branch reads "Nowhere". */}
      <span aria-hidden="true" className="text-caption text-muted-foreground">
        {m.continuesTo(port.name)}
      </span>
      <Select
        label={m.continuesTo(port.name)}
        value={target ?? NONE}
        options={options}
        disabled={!g.canEdit}
        onValueChange={(v) => g.apply(connectRecipe(g.location, step.id, port, v === NONE ? undefined : v))}
      />
      {g.canEdit && target === undefined && (port.kind === "onSuccess" || port.kind === "onError") && (
        <AddSms step={step} port={port} />
      )}
      {port.type !== "" && <span className="font-mono text-tag text-tertiary">{m.outputType(port.type)}</span>}
      <Handle
        type="source"
        position={Position.Right}
        id={port.name}
        isConnectable={g.canEdit}
        aria-label={m.outgoing(port.name)}
      />
    </div>
  );
}

/** One step of the graph: a small form, so input methods, focus and screen readers work as in any panel (A4.5, STU-011). */
export function StepNode({ id }: NodeProps) {
  const g = useGraph();
  const step = g.steps.find((s) => s.id === id);
  if (step === undefined) {
    return null;
  }
  const entry = entryOf(step, g.catalogue);
  const found = g.problems.get(step.id) ?? [];
  const first = g.steps[0]?.id === step.id;
  return (
    <section
      aria-label={step.id}
      className="flex w-72 flex-col gap-2 rounded-xl border border-hairline bg-card p-3 text-foreground"
    >
      <Handle type="target" position={Position.Left} id="in" aria-label={g.m.incoming} isConnectable={g.canEdit} />
      <header className="flex items-center gap-2">
        <span className="min-w-0 flex-1 truncate font-mono text-data">{step.id}</span>
        {first && <span className="text-tag text-muted-foreground">{g.m.entry}</span>}
        {found.length > 0 && (
          <span role="status" className="flex items-center gap-1 text-caption text-danger">
            <Icon name="x-circle" />
            {g.m.stepProblems(found.length)}
          </span>
        )}
      </header>
      <p className="truncate font-mono text-tag text-muted-foreground">
        {entry?.label ?? step.action} · {entry?.category ?? ""}
      </p>
      <div className="nodrag nopan flex flex-col gap-2">
        <CalleeRow step={step} />
        {step.action === "sendSms" ? (
          <SmsFields step={step} fields={entry?.fields ?? []} />
        ) : (
          fieldsOf(entry, step, g.names).map((f) => <FieldRow key={f.path.join(".")} step={step} field={f} />)
        )}
        {portsOf(entry, step).map((p) => (
          <PortRow key={p.name} step={step} port={p} m={g.m} />
        ))}
        <StepChannelPanel
          step={step}
          steps={g.steps}
          index={g.steps.indexOf(step)}
          canEdit={g.canEdit}
          edit={(change) => g.apply(changeStepRecipe(g.location, step.id, change))}
        />
        {g.canEdit && (
          <div className="flex gap-2">
            {!first && (
              <Button size="sm" variant="secondary" onClick={() => g.apply(makeEntryRecipe(g.location, step.id))}>
                {g.m.makeEntry}
              </Button>
            )}
            <Button
              size="sm"
              variant="ghost"
              aria-label={g.m.removeNamed(step.id)}
              onClick={() => g.apply(removeStepRecipe(g.location, step.id))}
            >
              <Icon name="trash" />
              {g.m.removeStep}
            </Button>
          </div>
        )}
      </div>
    </section>
  );
}
