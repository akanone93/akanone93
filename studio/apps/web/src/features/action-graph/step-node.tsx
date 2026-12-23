// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { Button, Field, Icon, Input, Select } from "@plux/ui";
import { Handle, type NodeProps, Position } from "@xyflow/react";
import { lazy, Suspense, useState } from "react";
import type { ActionGraphMessages } from "./action-graph.messages.ts";
import { useGraph } from "./graph-context.ts";
import {
  calleeChoice,
  canConnect,
  connectRecipe,
  entryOf,
  exprOf,
  fieldsOf,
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

function InputRow({ step, field }: { step: Step; field: StepField }) {
  const g = useGraph();
  const value = inputAt(step, field.path);
  const expr = exprOf(value);
  const label = field.name;
  const group = `graph:${step.id}:${field.path.join(".")}`;
  const set = (v: unknown) => g.apply(setInputRecipe(g.location, step.id, field.path, v), group);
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
        {fieldsOf(entry, step, g.names).map((f) => (
          <FieldRow key={f.path.join(".")} step={step} field={f} />
        ))}
        {portsOf(entry, step).map((p) => (
          <PortRow key={p.name} step={step} port={p} m={g.m} />
        ))}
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
