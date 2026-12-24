// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The model of the action graph editor (STU-065, ACT-060): the catalogue of steps a graph can use, the ports
 * of a step, and the recipes that change a graph. Recipes run over a document inside the edit pipeline, so
 * each is one undo step and one JSON Patch (STU-121). Nothing here knows React or React Flow.
 */

import { actions, type InputDescriptor } from "@plux/schema";

export interface Obj {
  [key: string]: unknown;
}
export const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/**
 * Where an event's steps live: inline in a page node's event handler, in an action graph document, or in an event
 * handler at `pointer` inside a document — the app's own triggers in `app.json` (`triggers/onAppResume`, #284).
 */
export type GraphLocation =
  | { readonly kind: "inline"; readonly path: string; readonly nodeId: string; readonly event: string }
  | { readonly kind: "graph"; readonly path: string }
  | { readonly kind: "handler"; readonly path: string; readonly pointer: readonly string[] };

/** The object at `pointer` under `doc`, or undefined; with `create`, the missing objects on the way are made. */
function objectAt(doc: Obj, pointer: readonly string[], create: boolean): Obj | undefined {
  let at: Obj = doc;
  for (const key of pointer) {
    const next = at[key];
    if (!isObj(next)) {
      if (!create) {
        return undefined;
      }
      at[key] = {};
    }
    at = at[key] as Obj;
  }
  return at;
}

/** One step of a graph as the document holds it (§5). */
export interface Step {
  readonly id: string;
  readonly action: string;
  readonly input?: Obj;
  readonly next?: string;
  readonly onSuccess?: string;
  readonly onError?: string;
  readonly branches?: Readonly<Record<string, string>>;
  /** Where the editor drew the step (SCH-004: `x-` properties are kept and ignored by the compiler). */
  readonly "x-position"?: Obj;
}

/** The drag type of a catalogue entry; its value is the entry's key. */
export const ENTRY_DRAG_TYPE = "application/x-plux-action";

/** A point of the graph canvas, in flow units. */
export interface Point {
  readonly x: number;
  readonly y: number;
}

/** The position saved with a step, or undefined when it has none or the document holds something else. */
export function savedPosition(step: Step): Point | undefined {
  const p = step["x-position"];
  return p !== undefined && Number.isFinite(p["x"]) && Number.isFinite(p["y"])
    ? { x: p["x"] as number, y: p["y"] as number }
    : undefined;
}

/** An editable value of a step: a path below `input`, its type and what it means. */
export interface StepField {
  readonly path: readonly string[];
  readonly name: string;
  readonly type: string;
  readonly required: boolean;
  readonly description: string;
  /** What a string input names, such as an event its component declares (`componentEvent`). */
  readonly ref?: string;
}

export type CatalogueGroup = "builtin" | "custom" | "function" | "flow";

/** One line of the catalogue: what Add inserts, and how the step then looks. */
export interface CatalogueEntry {
  readonly key: string;
  readonly group: CatalogueGroup;
  readonly label: string;
  readonly description: string;
  /** The action category of a built-in; the group name for the others. */
  readonly category: string;
  /** The `action` of the step. */
  readonly action: string;
  /** Input values the entry fixes, such as the function a function step calls. */
  readonly preset: Obj;
  readonly fields: readonly StepField[];
  readonly output: string | undefined;
  readonly branches: readonly string[];
  readonly branchesFrom: string | undefined;
}

/** A host-registered custom action (ACT-060), as the native catalogue declares it. */
export interface CustomAction {
  readonly name: string;
  readonly description?: string | undefined;
  readonly inputs?: readonly { readonly name: string; readonly type: string; readonly required?: boolean }[];
  readonly output?: string | undefined;
}

/** What the project offers besides the built-in actions. */
export interface Extras {
  readonly custom: readonly CustomAction[];
  /** Functions the plugin may call (FN-012). */
  readonly functions: readonly string[];
  /** The plugin's flows: action graph documents that name no page (ACT-061). */
  readonly flows: readonly string[];
  /** The host events a plugin may send (HST-013); undefined while the app's document is not known. */
  readonly hostEvents?: DeclaredNames[string];
}

export const noExtras: Extras = { custom: [], functions: [], flows: [] };

const fieldOf = (i: InputDescriptor, prefix: readonly string[] = []): StepField => ({
  path: [...prefix, i.name],
  name: i.name,
  type: i.type,
  required: i.required,
  description: i.description ?? "",
  ...(i.ref === undefined ? {} : { ref: i.ref }),
});

/** The entry of a built-in action; the inputs the action's wrapper fixes (`function`, `flow`, `action`) are not editable fields. */
function builtinEntry(a: (typeof actions)[number], fixed: string | undefined): CatalogueEntry {
  return {
    key: a.name,
    group: "builtin",
    label: a.name,
    description: a.description,
    category: a.category,
    action: a.name,
    preset: {},
    fields: a.inputs.filter((i) => i.name !== fixed).map((i) => fieldOf(i)),
    output: a.output,
    branches: a.branches,
    branchesFrom: a.branchesFrom,
  };
}

const wrapper = { callNative: "action", invokeFunction: "function", callFlow: "flow" } as const;

/** The catalogue: every built-in action from the registry, then custom actions, functions and flows, each sorted by name. */
export function buildCatalogue(extras: Extras = noExtras): readonly CatalogueEntry[] {
  const builtin = actions.map((a) =>
    builtinEntry(a, a.name in wrapper ? wrapper[a.name as keyof typeof wrapper] : undefined),
  );
  const entry = (name: string) => builtin.find((e) => e.action === name);
  const wrapped = (
    group: Exclude<CatalogueGroup, "builtin">,
    via: keyof typeof wrapper,
    name: string,
    description: string,
    fields: readonly StepField[],
    output: string | undefined,
  ): CatalogueEntry[] => {
    const base = entry(via);
    return base === undefined
      ? []
      : [
          {
            ...base,
            key: `${group}:${name}`,
            group,
            label: name,
            description: description === "" ? base.description : description,
            category: group,
            preset: { [wrapper[via]]: name },
            fields: fields.length > 0 ? fields : base.fields,
            output: output ?? base.output,
          },
        ];
  };
  const sorted = <T>(xs: readonly T[], by: (x: T) => string) =>
    [...xs].sort((a, b) => by(a).localeCompare(by(b), "en"));
  return [
    ...sorted(builtin, (e) => e.label),
    ...sorted(extras.custom, (c) => c.name).flatMap((c) =>
      wrapped(
        "custom",
        "callNative",
        c.name,
        c.description ?? "",
        (c.inputs ?? []).map((i) => ({
          path: ["input", i.name],
          name: i.name,
          type: i.type,
          required: i.required === true,
          description: "",
        })),
        c.output,
      ),
    ),
    ...[...extras.functions].sort().flatMap((f) => wrapped("function", "invokeFunction", f, "", [], undefined)),
    ...[...extras.flows].sort().flatMap((f) => wrapped("flow", "callFlow", f, "", [], undefined)),
  ];
}

/**
 * The entries a person can add: every one but the bare `invokeFunction` and `callNative`. The function or native action
 * they call is fixed by the entries of the project's own functions and actions, so no field of the bare step sets it and
 * the step could never be completed (E-A-x3-01); a `callFlow` step chooses its flow on the step.
 */
export const offeredEntries = (catalogue: readonly CatalogueEntry[]): readonly CatalogueEntry[] =>
  catalogue.filter((e) => e.group !== "builtin" || (e.action !== "invokeFunction" && e.action !== "callNative"));

/** What a step calls by name: the input that names it, the one it names now ("" for none) and the ones it can name. */
export interface CalleeChoice {
  readonly group: "flow" | "function";
  readonly field: string;
  readonly now: string;
  readonly names: readonly string[];
}

/** The flows a `callFlow` step can run, or the functions an `invokeFunction` step can call; undefined for any other. */
export function calleeChoice(step: Step, catalogue: readonly CatalogueEntry[]): CalleeChoice | undefined {
  if (step.action !== "callFlow" && step.action !== "invokeFunction") {
    return undefined;
  }
  const group = step.action === "callFlow" ? "flow" : "function";
  const field = wrapper[step.action];
  const value = step.input?.[field];
  const now = typeof value === "string" ? value : "";
  const own = catalogue.filter((e) => e.group === group).map((e) => e.label);
  // A flow of another plugin, or a flow or function that is gone, stays shown as it is.
  return { group, field, now, names: now === "" || own.includes(now) ? own : [...own, now] };
}

/** The catalogue entry a step is, so a custom, function or flow step shows its own name and inputs. */
export function entryOf(step: Step, catalogue: readonly CatalogueEntry[]): CatalogueEntry | undefined {
  const via = step.action in wrapper ? wrapper[step.action as keyof typeof wrapper] : undefined;
  const name = via === undefined ? undefined : step.input?.[via];
  const group = step.action === "callNative" ? "custom" : step.action === "invokeFunction" ? "function" : "flow";
  const own = typeof name === "string" ? catalogue.find((e) => e.key === `${group}:${name}`) : undefined;
  return own ?? catalogue.find((e) => e.group === "builtin" && e.action === step.action);
}

/** The type parameter an event step's payload has: the type its event declares. */
const PAYLOAD_TYPE = "E";

/** The names a document declares for an input's `ref`, each with the type of what it carries, if anything. */
export type DeclaredNames = Readonly<
  Record<string, readonly { readonly name: string; readonly payload?: string }[] | undefined>
>;

/**
 * The inputs of a step as its form shows them: a payload has the type the chosen event declares, and is left out
 * where that event carries none.
 */
export function fieldsOf(entry: CatalogueEntry | undefined, step: Step, names: DeclaredNames): readonly StepField[] {
  const fields = entry?.fields ?? [];
  const naming = fields.find((f) => f.ref !== undefined && names[f.ref] !== undefined);
  const event = names[naming?.ref ?? ""]?.find((e) => naming !== undefined && e.name === inputAt(step, naming.path));
  if (event === undefined) {
    return fields;
  }
  return fields.flatMap((f) =>
    f.type !== PAYLOAD_TYPE
      ? [f]
      : event.payload !== undefined
        ? [{ ...f, type: event.payload }]
        : inputAt(step, f.path) === undefined
          ? []
          : [f],
  );
}

/** An output of a step and where it leads. */
export interface Port {
  /** The edge: `next`, `onSuccess`, `onError`, or the name of a branch. */
  readonly name: string;
  readonly kind: "next" | "onSuccess" | "onError" | "branch";
  /** The type the step produces on this port; empty for ports that carry none. */
  readonly type: string;
}

/** The steps that always leave by one of their branches: nothing follows them on `next` or `onSuccess`. */
const ALWAYS_BRANCH: ReadonlySet<string> = new Set([
  "biometricAuth",
  "condition",
  "requestPermission",
  "switch",
  "validateForm",
]);

/** The steps that run their branches first and then continue (ACT-005): their own port comes last. */
const RUNS_BRANCHES: ReadonlySet<string> = new Set(["forEach", "parallel"]);

/**
 * The ports of a step (§5): one per branch; `onSuccess` for a step with an output, `next` for any other, unless
 * the step always takes a branch; and `onError` for every step. Branches that the step's list input names
 * (`branchesFrom`) come from the document.
 */
export function portsOf(entry: CatalogueEntry | undefined, step: Step): readonly Port[] {
  const branches: Port[] = branchNames(entry, step).map((name) => ({ name, kind: "branch", type: "" }));
  const out = entry?.output ?? "";
  const own: Port[] = ALWAYS_BRANCH.has(step.action)
    ? []
    : [{ name: out === "" ? "next" : "onSuccess", kind: out === "" ? "next" : "onSuccess", type: out }];
  const first = RUNS_BRANCHES.has(step.action) ? [...branches, ...own] : [...own, ...branches];
  return [...first, { name: "onError", kind: "onError", type: "" }];
}

function branchNames(entry: CatalogueEntry | undefined, step: Step): string[] {
  const named = new Set(entry?.branches ?? []);
  const list = entry?.branchesFrom === undefined ? undefined : step.input?.[entry.branchesFrom];
  for (const b of Array.isArray(list) ? list : []) {
    if (typeof b === "string") {
      named.add(b);
    }
  }
  for (const b of Object.keys(step.branches ?? {})) {
    named.add(b);
  }
  return [...named];
}

/** The step a port leads to, if any. */
export function targetOf(step: Step, port: Port): string | undefined {
  const t = port.kind === "branch" ? step.branches?.[port.name] : step[port.kind];
  return typeof t === "string" ? t : undefined;
}

/** A directed edge between two steps. */
export interface GraphEdge {
  readonly id: string;
  readonly from: string;
  readonly port: string;
  readonly to: string;
}

export function edgesOf(steps: readonly Step[], catalogue: readonly CatalogueEntry[]): readonly GraphEdge[] {
  const ids = new Set(steps.map((s) => s.id));
  return steps.flatMap((s) =>
    portsOf(entryOf(s, catalogue), s).flatMap((p) => {
      const to = targetOf(s, p);
      return to !== undefined && ids.has(to) ? [{ id: `${s.id}:${p.name}`, from: s.id, port: p.name, to }] : [];
    }),
  );
}

/** Reads the steps of a document at `loc`, ignoring what is not a step. */
export function stepsAt(doc: unknown, loc: GraphLocation): readonly Step[] {
  const list = rawSteps(doc, loc);
  return list === undefined
    ? []
    : (list.filter(
        (s): s is Obj => isObj(s) && typeof s["id"] === "string" && typeof s["action"] === "string",
      ) as unknown as Step[]);
}

export function findNodeIn(n: unknown, id: string): Obj | undefined {
  if (!isObj(n)) {
    return undefined;
  }
  if (n["id"] === id) {
    return n;
  }
  const kids: unknown[] = [];
  if (Array.isArray(n["children"])) {
    kids.push(...n["children"]);
  }
  if (isObj(n["slots"])) {
    for (const s of Object.values(n["slots"])) {
      kids.push(...(Array.isArray(s) ? s : [s]));
    }
  }
  for (const k of kids) {
    const f = findNodeIn(k, id);
    if (f !== undefined) {
      return f;
    }
  }
  return undefined;
}

function rawSteps(doc: unknown, loc: GraphLocation): unknown[] | undefined {
  if (!isObj(doc)) {
    return undefined;
  }
  if (loc.kind === "graph") {
    return Array.isArray(doc["steps"]) ? doc["steps"] : undefined;
  }
  if (loc.kind === "handler") {
    const handler = objectAt(doc, loc.pointer, false);
    return handler !== undefined && Array.isArray(handler["steps"]) ? handler["steps"] : undefined;
  }
  const node = findNodeIn(doc["root"], loc.nodeId);
  const handler = node !== undefined && isObj(node["events"]) ? node["events"][loc.event] : undefined;
  return isObj(handler) && Array.isArray(handler["steps"]) ? handler["steps"] : undefined;
}

/** The steps array of `doc` at `loc` for a recipe to change, created when the event has no handler yet. */
function ensureSteps(doc: unknown, loc: GraphLocation): unknown[] | undefined {
  if (!isObj(doc)) {
    return undefined;
  }
  if (loc.kind === "graph") {
    if (!Array.isArray(doc["steps"])) {
      doc["steps"] = [];
    }
    return doc["steps"] as unknown[];
  }
  if (loc.kind === "handler") {
    const handler = objectAt(doc, loc.pointer, true);
    if (handler !== undefined && !Array.isArray(handler["steps"])) {
      handler["steps"] = [];
    }
    return handler?.["steps"] as unknown[] | undefined;
  }
  const node = findNodeIn(doc["root"], loc.nodeId);
  if (node === undefined) {
    return undefined;
  }
  if (!isObj(node["events"])) {
    node["events"] = {};
  }
  const events = node["events"] as Obj;
  const handler = events[loc.event];
  if (!isObj(handler) || !Array.isArray(handler["steps"])) {
    events[loc.event] = { steps: [] };
  }
  return (events[loc.event] as Obj)["steps"] as unknown[];
}

export type Recipe = (doc: unknown) => void;

const withSteps =
  (loc: GraphLocation, change: (steps: Obj[]) => void): Recipe =>
  (doc) => {
    const steps = ensureSteps(doc, loc);
    if (steps !== undefined) {
      change(steps as Obj[]);
    }
  };

/** An identifier no step uses: the action name and the smallest free number (`name` is lowerCamelCase, SCH-002). */
export function freshId(steps: readonly Step[], action: string): string {
  const used = new Set(steps.map((s) => s.id));
  for (let n = 1; ; n += 1) {
    if (!used.has(`${action}${n}`)) {
      return `${action}${n}`;
    }
  }
}

/** The document form of a position; JSON cannot hold a coordinate that is not a finite number, so there is none then. */
const positionValue = (p: Point): Obj | undefined =>
  Number.isFinite(p.x) && Number.isFinite(p.y) ? { x: Math.round(p.x), y: Math.round(p.y) } : undefined;

function place(step: Obj, p: Point): void {
  const value = positionValue(p);
  if (value !== undefined) {
    step["x-position"] = value;
  }
}

/** Saves where steps were drawn, all in one recipe so a drag of several steps is one undo step. */
export function setPositionsRecipe(loc: GraphLocation, positions: ReadonlyMap<string, Point>): Recipe {
  return withSteps(loc, (steps) => {
    for (const step of steps) {
      const at = positions.get(String(step["id"]));
      if (at !== undefined) {
        place(step, at);
      }
    }
  });
}

/** Appends a step for `entry` and, when `after` names a step with a free first port, continues from it. A step added at `at` is drawn there. */
export function addStepRecipe(
  loc: GraphLocation,
  entry: CatalogueEntry,
  id: string,
  catalogue: readonly CatalogueEntry[],
  after?: string,
  at?: Point,
): Recipe {
  return withSteps(loc, (steps) => {
    if (loc.kind === "graph" && steps.length === 1 && isPlaceholder(steps[0])) {
      steps.pop();
    }
    const step = newStep(entry, id, at);
    const prev = after === undefined ? undefined : steps.find((s) => s["id"] === after);
    steps.push(step);
    if (prev !== undefined) {
      const free = firstFreePort(prev, catalogue);
      if (free !== undefined) {
        connect(prev, free, id);
      }
    }
  });
}

/** The document form of a new step: the entry's fixed inputs, the required ones with a neutral value, and where it is drawn. */
function newStep(entry: CatalogueEntry, id: string, at: Point | undefined): Obj {
  const step: Obj = { id, action: entry.action };
  const input: Obj = { ...entry.preset };
  for (const f of entry.fields.filter((x) => x.required && x.path.length === 1)) {
    const name = f.path[0];
    const value = defaultFor(f.type);
    if (name !== undefined && !(name in input) && value !== undefined) {
      input[name] = value;
    }
  }
  if (Object.keys(input).length > 0) {
    step["input"] = input;
  }
  if (at !== undefined) {
    place(step, at);
  }
  return step;
}

function firstFreePort(prev: Obj, catalogue: readonly CatalogueEntry[]): Port | undefined {
  const step = prev as unknown as Step;
  const ports = portsOf(entryOf(step, catalogue), step).filter((p) => p.kind !== "onError");
  return ports.find((p) => targetOf(step, p) === undefined);
}

/**
 * A neutral value of a type, so a new step starts valid where a required input has an obvious one. Any other is left
 * out, so that the compiler says it is missing: an empty text or key compiles and fails on the device (E-A-L12).
 */
function defaultFor(type: string): unknown {
  if (type === "bool") {
    return false;
  }
  if (type === "int" || type === "double" || type === "number") {
    return 0;
  }
  return undefined;
}

function connect(step: Obj, port: Port, to: string | undefined): void {
  if (port.kind === "branch") {
    const branches = isObj(step["branches"]) ? (step["branches"] as Obj) : {};
    if (to === undefined) {
      delete branches[port.name];
    } else {
      branches[port.name] = to;
    }
    if (Object.keys(branches).length === 0) {
      delete step["branches"];
    } else {
      step["branches"] = branches;
    }
    return;
  }
  if (to === undefined) {
    delete step[port.kind];
  } else {
    step[port.kind] = to;
  }
}

/** Points the port of step `from` at `to`; `undefined` removes the edge. */
export function connectRecipe(loc: GraphLocation, from: string, port: Port, to: string | undefined): Recipe {
  return withSteps(loc, (steps) => {
    const step = steps.find((s) => s["id"] === from);
    if (step !== undefined) {
      connect(step, port, to);
    }
  });
}

/** Drops every edge of `step` that leads to `id`. */
function unlink(step: Obj, id: string): void {
  for (const key of ["next", "onSuccess", "onError"]) {
    if (step[key] === id) {
      delete step[key];
    }
  }
  if (isObj(step["branches"])) {
    const b = step["branches"] as Obj;
    for (const [name, to] of Object.entries(b)) {
      if (to === id) {
        delete b[name];
      }
    }
    if (Object.keys(b).length === 0) {
      delete step["branches"];
    }
  }
}

/** Removes a step and every edge that led to it; with the last step goes the event's handler (ACT-001). */
export function removeStepRecipe(loc: GraphLocation, id: string): Recipe {
  const remove = withSteps(loc, (steps) => {
    const at = steps.findIndex((s) => s["id"] === id);
    if (at < 0) {
      return;
    }
    steps.splice(at, 1);
    for (const s of steps) {
      unlink(s, id);
    }
  });
  return (doc) => {
    remove(doc);
    if (ensureSteps(doc, loc)?.length === 0) {
      dropHandler(doc, loc);
    }
  };
}

/** The step an action graph document without any other has, since it needs one (SCH-023): it ends the run. */
export const placeholderStep = (): Obj => ({ id: "end", action: "stop" });

const isPlaceholder = (step: Obj | undefined): boolean =>
  step?.["id"] === "end" && step["action"] === "stop" && step["input"] === undefined;

/** Deletes an event's handler; a graph of its own has no event to leave, so it keeps the step that ends it. */
function dropHandler(doc: Parameters<Recipe>[0], loc: GraphLocation): void {
  if (loc.kind === "inline") {
    const node = findNodeIn((doc as Obj)["root"], loc.nodeId);
    delete (node?.["events"] as Obj | undefined)?.[loc.event];
  } else if (loc.kind === "handler") {
    const [event] = loc.pointer.slice(-1);
    delete objectAt(doc as Obj, loc.pointer.slice(0, -1), false)?.[event ?? ""];
  } else {
    ensureSteps(doc, loc)?.push(placeholderStep());
  }
}

/** Makes a step the entry: the first step of a graph is where it starts (§5). */
export function makeEntryRecipe(loc: GraphLocation, id: string): Recipe {
  return withSteps(loc, (steps) => {
    const at = steps.findIndex((s) => s["id"] === id);
    const [moved] = at > 0 ? steps.splice(at, 1) : [];
    if (moved !== undefined) {
      steps.unshift(moved);
    }
  });
}

/** Sets (or, with `undefined`, clears) the value at `path` below a step's `input`. */
export function changeStepRecipe(
  loc: GraphLocation,
  id: string,
  change: (step: Record<string, unknown>) => void,
): Recipe {
  return (draft) => {
    const step = stepsAt(draft, loc).find((s) => s.id === id);
    if (step !== undefined) {
      change(step as unknown as Record<string, unknown>);
    }
  };
}

/** Appends a step for `entry` and continues to it from `port` of `from`, as one change. */
export function addAfterPortRecipe(
  loc: GraphLocation,
  entry: CatalogueEntry,
  id: string,
  catalogue: readonly CatalogueEntry[],
  from: string,
  port: Port,
): Recipe {
  const add = addStepRecipe(loc, entry, id, catalogue);
  const link = connectRecipe(loc, from, port, id);
  return (draft) => {
    add(draft);
    link(draft);
  };
}

export function setInputRecipe(loc: GraphLocation, id: string, path: readonly string[], value: unknown): Recipe {
  return withSteps(loc, (steps) => {
    const step = steps.find((s) => s["id"] === id);
    if (step === undefined || path.length === 0) {
      return;
    }
    if (!isObj(step["input"])) {
      step["input"] = {};
    }
    let at = step["input"] as Obj;
    for (const key of path.slice(0, -1)) {
      if (!isObj(at[key])) {
        at[key] = {};
      }
      at = at[key] as Obj;
    }
    const last = path[path.length - 1] as string;
    if (value === undefined) {
      delete at[last];
    } else {
      at[last] = value;
    }
  });
}

/** The value at `path` below a step's `input`. */
export function inputAt(step: Step, path: readonly string[]): unknown {
  let at: unknown = step.input;
  for (const key of path) {
    at = isObj(at) ? at[key] : undefined;
  }
  return at;
}

/** A PXL binding in an input is `{ "$expr": "…" }`. */
export function exprOf(value: unknown): string | undefined {
  return isObj(value) && typeof value["$expr"] === "string" ? value["$expr"] : undefined;
}

/** The text a literal input shows. */
export function literalText(value: unknown): string {
  if (value === undefined || value === null) {
    return "";
  }
  return typeof value === "string" ? value : JSON.stringify(value);
}

/** The value a literal input's text stands for: text for string types, JSON where it parses for the others. */
export function literalValue(text: string, type: string): unknown {
  if (text === "") {
    return undefined;
  }
  if (type === "string" || type === "string?") {
    return text;
  }
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return text;
  }
}

/** Whether `from` may connect to `to`: not to itself and not into the entry step, which nothing leads to. */
export function canConnect(steps: readonly Step[], from: string, to: string): boolean {
  return from !== to && steps[0]?.id !== to && steps.some((s) => s.id === from) && steps.some((s) => s.id === to);
}

/**
 * Finds where an event's steps live: an inline handler, or the action graph document a `$graph` reference
 * names (by its id or key). Returns undefined when the reference names no document.
 */
export function resolveLocation(
  docs: Readonly<Record<string, unknown>>,
  pagePath: string,
  nodeId: string,
  event: string,
): GraphLocation | undefined {
  const inline: GraphLocation = { kind: "inline", path: pagePath, nodeId, event };
  const node = findNodeIn(isObj(docs[pagePath]) ? (docs[pagePath] as Obj)["root"] : undefined, nodeId);
  const handler = node !== undefined && isObj(node["events"]) ? node["events"][event] : undefined;
  return locate(docs, handler, inline);
}

/** A page lifecycle event's steps (ACT-002, SCH-022): in the page's `lifecycle`, or the graph its handler names. */
export function resolveLifecycle(
  docs: Readonly<Record<string, unknown>>,
  pagePath: string,
  event: string,
): GraphLocation | undefined {
  const page = docs[pagePath];
  const lifecycle = isObj(page) && isObj(page["lifecycle"]) ? page["lifecycle"] : undefined;
  return locate(docs, lifecycle?.[event], { kind: "handler", path: pagePath, pointer: ["lifecycle", event] });
}

/** `own`, unless the handler names an action graph document with `$graph`. */
function locate(
  docs: Readonly<Record<string, unknown>>,
  handler: unknown,
  own: GraphLocation,
): GraphLocation | undefined {
  if (!isObj(handler) || typeof handler["$graph"] !== "string") {
    return own;
  }
  const ref = handler["$graph"];
  const found = Object.entries(docs).find(
    ([, d]) => isObj(d) && d["kind"] === "actionGraph" && (d["id"] === ref || d["key"] === ref),
  );
  return found === undefined ? undefined : { kind: "graph", path: found[0] };
}

/** The JSON Pointer of the steps array of `loc` in `doc`, or null when its node is not in the document. */
export function stepsPointer(
  doc: unknown,
  loc: GraphLocation,
  pointerOf: (page: unknown, id: string) => string | null,
): string | null {
  if (loc.kind === "graph") {
    return "/steps";
  }
  if (loc.kind === "handler") {
    return `/${loc.pointer.map((k) => k.replaceAll("~", "~0").replaceAll("/", "~1")).join("/")}/steps`;
  }
  const node = pointerOf(doc, loc.nodeId);
  return node === null ? null : `${node}/events/${loc.event}/steps`;
}

/** Sorts findings into the steps they sit in; findings elsewhere in the handler are listed under the empty key. */
export function groupProblems<P extends { readonly path: string }>(
  problems: readonly P[],
  prefix: string | null,
  steps: readonly Step[],
): ReadonlyMap<string, readonly P[]> {
  const out = new Map<string, P[]>();
  if (prefix === null) {
    return out;
  }
  for (const p of problems) {
    if (p.path !== prefix && !p.path.startsWith(`${prefix}/`)) {
      continue;
    }
    const head = p.path.slice(prefix.length + 1).split("/")[0] ?? "";
    const index = head === "" ? Number.NaN : Number(head);
    const key = Number.isInteger(index) ? (steps[index]?.id ?? "") : "";
    out.set(key, [...(out.get(key) ?? []), p]);
  }
  return out;
}

function grantedFunctions(doc: Obj): string[] {
  const caps = doc["capabilities"];
  const grants = isObj(caps) && Array.isArray(caps["functions"]) ? caps["functions"] : [];
  return grants.flatMap((g) => {
    const name = isObj(g) ? (g["alias"] ?? g["function"]) : undefined;
    return typeof name === "string" ? [name] : [];
  });
}

/** The host events an app declares for its plugins to send, each with its fields written as the payload's type (HST-013). */
function sentHostEvents(app: Obj): NonNullable<DeclaredNames[string]> {
  const events = Array.isArray(app["hostEvents"]) ? app["hostEvents"].filter(isObj) : [];
  return events.flatMap((e) => {
    if (typeof e["name"] !== "string" || e["direction"] === "toPlux") {
      return [];
    }
    const fields = Array.isArray(e["fields"]) ? e["fields"].filter(isObj) : [];
    const payload = fields.map((f) => `${String(f["name"])}: ${String(f["type"])}`).join(", ");
    return [{ name: e["name"], ...(fields.length === 0 ? {} : { payload: `{ ${payload} }` }) }];
  });
}

/** What a project offers besides the built-in actions: its plugin flows (graphs without a page, ACT-061) and the functions its capabilities grant (FN-012). */
export function extrasOf(contents: readonly unknown[], custom: readonly CustomAction[]): Extras {
  const objects = contents.filter(isObj);
  const flows = objects.flatMap((d) =>
    d["kind"] === "actionGraph" && d["page"] === undefined && typeof d["key"] === "string" ? [d["key"]] : [],
  );
  const app = objects.find((d) => d["kind"] === "app");
  return {
    custom,
    functions: [...new Set(objects.flatMap(grantedFunctions))],
    flows,
    ...(app === undefined ? {} : { hostEvents: sentHostEvents(app) }),
  };
}
