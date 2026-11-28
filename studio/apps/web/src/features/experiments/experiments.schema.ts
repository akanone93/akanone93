// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { limitDefault } from "@plux/schema";
import { z } from "zod";

export const wizardSteps = ["target", "variants", "allocation", "targeting", "metrics", "schedule"] as const;
export type WizardStep = (typeof wizardSteps)[number];

/** A6 search: `?status` is an ExperimentState value; bad values mean any. */
export const experimentsSearchSchema = z.object({
  env: z.string().optional().catch(undefined),
  status: z.coerce.number().int().min(1).max(4).optional().catch(undefined),
});

/** A7 search: `?target` names the varied nodes, page or prop; `?step` the wizard step. */
export const newExperimentSearchSchema = z.object({
  env: z.string().optional().catch(undefined),
  target: z.string().optional().catch(undefined),
  /** The plugin whose canvas the target was selected on (subtree and prop experiments). */
  plugin: z.string().optional().catch(undefined),
  /** The type of the property a `prop:` target varies, as its widget declares it (build log row 329). */
  propType: z.string().optional().catch(undefined),
  step: z.enum(wizardSteps).optional().catch(undefined),
});

export const scopes = ["page", "subtree", "prop", "flow", "pluginVersion"] as const;
export type Scope = (typeof scopes)[number];

export interface DraftVariant {
  readonly id: string;
  readonly name: string;
  readonly control: boolean;
  readonly weight: number;
  /** A prop experiment's value of the prop for this variant, as typed (build log row 329). */
  readonly value?: string;
  /** A page experiment's page for this variant, given when the experiment is created (build log row 329). */
  readonly page?: string;
}

export interface Draft {
  readonly key: string;
  readonly scope: Scope;
  readonly target: string;
  readonly variants: readonly DraftVariant[];
  readonly holdout: number;
  /** Segment keys the experiment targets, separated by commas or spaces; a device in any of them is eligible. */
  readonly segments: string;
  /** Attribute conditions, one per line: `<attribute> <operator> <value>`; a device must meet every one. */
  readonly attributes: string;
  /** The lead primary metric. */
  readonly event: string;
  readonly kind: "proportion" | "mean";
  readonly direction: "increase" | "decrease";
  /** Further primary metrics, one event per line, analysed with the lead metric's kind and direction. */
  readonly primaries: string;
  /** Guardrail events, one per line, each a proportion that must not rise. */
  readonly guardrails: string;
  readonly minimumSample: number;
  readonly start: string;
  readonly end: string;
  /** The layer the experiment is mutually exclusive with others in (ABT-004); empty for none. */
  readonly layer: string;
  /** A prop experiment's prop type, as its widget declares it (`string`, `int`, `double`, `bool`). */
  readonly propType: string;
}

/** The widget and property of a `prop:<node>/<prop>` target, or undefined for any other target. */
export function propTarget(target: string): { readonly node: string; readonly prop: string } | undefined {
  const m = /^prop:([^/]+)\/([a-z][a-zA-Z0-9]*)$/.exec(target);
  return m === null ? undefined : { node: m[1] ?? "", prop: m[2] ?? "" };
}

/** The page of a `page:<id>` target, or undefined for any other target. */
export function pageTarget(target: string): string | undefined {
  const m = /^page:([0-9a-f-]{36})$/.exec(target);
  return m === null ? undefined : m[1];
}

/** The prop types a prop experiment varies, as the inspector offers them. */
const propTypes: ReadonlySet<string> = new Set(["string", "string?", "int", "double", "bool"]);

/** A variant's typed value of a prop of `type`, or undefined when the text is not one. */
export function propValue(type: string, text: string): string | number | boolean | undefined {
  const t = text.trim();
  switch (type) {
    case "string":
    case "string?":
      return text;
    case "int":
      return /^-?\d+$/.test(t) ? Number(t) : undefined;
    case "double":
      return t !== "" && Number.isFinite(Number(t)) ? Number(t) : undefined;
    case "bool":
      return t === "true" ? true : t === "false" ? false : undefined;
  }
  return undefined;
}

/** The scope a target string implies: `page:` and `prop:` prefixes, otherwise a component subtree. */
export function scopeOfTarget(target: string | undefined): Scope {
  if (target?.startsWith("page:") === true) {
    return "page";
  }
  return target?.startsWith("prop:") === true ? "prop" : "subtree";
}

export function initialDraft(target: string | undefined, propType = ""): Draft {
  return {
    key: "",
    scope: scopeOfTarget(target),
    target: target ?? "",
    variants: [
      { id: "v0", name: "control", control: true, weight: 50 },
      { id: "v1", name: "variant", control: false, weight: 50 },
    ],
    holdout: 0,
    segments: "",
    attributes: "",
    event: "",
    kind: "proportion",
    direction: "increase",
    primaries: "",
    guardrails: "",
    minimumSample: 1000,
    start: "",
    end: "",
    layer: "",
    propType,
  };
}

export type DraftProblem =
  | "key"
  | "weights"
  | "control"
  | "event"
  | "targeting"
  | "metrics"
  | "limits"
  | "values"
  | "layer";

const eventName = /^[a-z][a-zA-Z0-9_]*$/;
const segmentKey = /^[a-z0-9]+(-[a-z0-9]+)*$/;
const attributeName = /^[a-z][a-zA-Z0-9]*(\.[a-z][a-zA-Z0-9]*)?$/;
/**
 * The attributes a condition may name (schema/json/segment.schema.json, REL-051): one every device has, or
 * `user.<name>` from the user context. Any other name is refused where the rule is used (PLX-1704, PLX-3152), so a
 * segment saved with it could never target anything (build log row 320).
 */
const deviceAttributes = new Set([
  "build",
  "runtimeVersion",
  "os",
  "osVersion",
  "deviceClass",
  "locale",
  "region",
  "channel",
]);
const knownAttribute = (name: string) => deviceAttributes.has(name) || /^user\.[a-z][a-zA-Z0-9]*$/.test(name);
const operators = ["eq", "neq", "in", "notIn", "lt", "lte", "gt", "gte"] as const;
const ordering = new Set(["lt", "lte", "gt", "gte"]);
const versions = new Set(["runtimeVersion", "osVersion"]);

const lines = (text: string) =>
  text
    .split("\n")
    .map((l) => l.trim())
    .filter((l) => l !== "");

/** The segment keys of a draft, in the order they are written. */
export function segmentKeys(text: string): string[] {
  return text.split(/[\s,]+/).filter((k) => k !== "");
}

export interface AttributeCondition {
  readonly attribute: string;
  readonly operator: (typeof operators)[number];
  readonly value: string | number | boolean | (string | number | boolean)[];
}

/** One operand: orderings on numbers read numbers, user attributes read booleans, versions stay text. */
function operand(attribute: string, operator: string, raw: string): string | number | boolean {
  if (ordering.has(operator) && !versions.has(attribute) && raw !== "" && !Number.isNaN(Number(raw))) {
    return Number(raw);
  }
  if (attribute.startsWith("user.") && (raw === "true" || raw === "false")) {
    return raw === "true";
  }
  return raw;
}

/** The conditions of an attribute text; a line that is not a condition makes the whole text invalid (`undefined`). */
export function parseAttributes(text: string): AttributeCondition[] | undefined {
  const out: AttributeCondition[] = [];
  for (const line of lines(text)) {
    const m = /^(\S+)\s+(\S+)\s+(.+)$/.exec(line);
    const attribute = m?.[1] ?? "";
    const operator = operators.find((o) => o === m?.[2]);
    const raw = m?.[3] ?? "";
    if (operator === undefined || !attributeName.test(attribute) || !knownAttribute(attribute)) {
      return undefined;
    }
    const list = operator === "in" || operator === "notIn";
    const parts = list ? raw.split(",").map((v) => v.trim()) : [raw];
    if (parts.some((v) => v === "")) {
      return undefined;
    }
    const values = parts.map((v) => operand(attribute, operator, v));
    out.push({ attribute, operator, value: list ? values : (values[0] ?? "") });
  }
  return out;
}

/**
 * The user attributes the app declares (`app.json` `userContext`): a condition may name `user.<name>` only for one of
 * them, or the build refuses it (PLX-1704, build log row 325). Undefined while the app's document is not known.
 */
export function declaredUserAttributes(app: Record<string, unknown> | undefined): ReadonlySet<string> | undefined {
  if (app === undefined) {
    return undefined;
  }
  const list = app["userContext"];
  const names = Array.isArray(list)
    ? list.flatMap((a: unknown) => {
        const name = typeof a === "object" && a !== null ? (a as { name?: unknown }).name : undefined;
        return typeof name === "string" ? [name] : [];
      })
    : [];
  return new Set(names);
}

/** The `user.<name>` attributes the conditions of `text` name and the app does not declare; none while that is not known. */
export function undeclaredUserAttributes(text: string, declared: ReadonlySet<string> | undefined): readonly string[] {
  if (declared === undefined) {
    return [];
  }
  const named = (parseAttributes(text) ?? []).map((c) => c.attribute);
  return [...new Set(named.filter((a) => a.startsWith("user.") && !declared.has(a.slice("user.".length))))];
}

/** What keeps a prop or page experiment's target, values or layer from being written (build log row 329). */
function scopeProblems(d: Draft): DraftProblem[] {
  const found: DraftProblem[] = [];
  const badValue = (v: DraftVariant) => propValue(d.propType, v.value ?? "") === undefined;
  if (
    d.scope === "prop" &&
    (propTarget(d.target) === undefined || !propTypes.has(d.propType) || d.variants.some(badValue))
  ) {
    found.push("values");
  }
  if (d.scope === "page" && pageTarget(d.target) === undefined) {
    found.push("targeting");
  }
  if (d.layer !== "" && !/^[a-z][a-zA-Z0-9]*$/.test(d.layer)) {
    found.push("layer");
  }
  return found;
}

/**
 * What keeps a draft from being created (ABT-001: one control, weights summing to 100, targeting and metrics within the
 * limits); `declared` is the app's user attributes, when known.
 */
export function problems(d: Draft, declared?: ReadonlySet<string>): readonly DraftProblem[] {
  const found: DraftProblem[] = [];
  if (!/^[a-z][a-zA-Z0-9_]*$/.test(d.key)) {
    found.push("key");
  }
  if (Math.abs(d.variants.reduce((sum, v) => sum + v.weight, 0) - 100) > 1e-9) {
    found.push("weights");
  }
  if (d.variants.filter((v) => v.control).length !== 1) {
    found.push("control");
  }
  if (!eventName.test(d.event)) {
    found.push("event");
  }
  const keys = segmentKeys(d.segments);
  const attributes = parseAttributes(d.attributes);
  if (
    keys.some((k) => !segmentKey.test(k)) ||
    new Set(keys).size !== keys.length ||
    attributes === undefined ||
    undeclaredUserAttributes(d.attributes, declared).length > 0
  ) {
    found.push("targeting");
  }
  if ([...lines(d.primaries), ...lines(d.guardrails)].some((e) => !eventName.test(e))) {
    found.push("metrics");
  }
  found.push(...scopeProblems(d));
  if (
    keys.length > limitDefault("experiments.segmentsPerTargeting") ||
    (attributes?.length ?? 0) > limitDefault("experiments.attributesPerTargeting") ||
    1 + lines(d.primaries).length > limitDefault("experiments.primaryMetrics") ||
    lines(d.guardrails).length > limitDefault("experiments.guardrailMetrics")
  ) {
    found.push("limits");
  }
  return found;
}

const dateTime = (value: string) => new Date(value).toISOString();

/** One variant of the document: a prop experiment's value of `prop`, a page experiment's page. */
function variantDoc(d: Draft, v: DraftVariant, prop: string | undefined, pages: boolean) {
  return {
    name: v.name,
    weight: v.weight,
    ...(v.control && { control: true }),
    ...(prop !== undefined && { props: { [prop]: propValue(d.propType, v.value ?? "") } }),
    ...(pages && !v.control && v.page !== undefined && { page: v.page }),
  };
}

/** A prop or page experiment's own fields — its page, its props — and the layer, when given. */
function scopeFields(d: Draft, prop: string | undefined, page: string | undefined) {
  return {
    ...(page !== undefined && { page }),
    ...(prop !== undefined && { props: [{ name: prop, type: d.propType }] }),
    ...(d.layer !== "" && { layer: d.layer }),
  };
}

/** The experiment document (`experiment.schema.json`) of a draft; the server validates and assigns the id. */
export function buildDocument(d: Draft, id: string): Uint8Array {
  const [segment, ...moreSegments] = segmentKeys(d.segments);
  const attributes = parseAttributes(d.attributes) ?? [];
  const primaries = lines(d.primaries);
  const guardrails = lines(d.guardrails);
  const prop = d.scope === "prop" ? propTarget(d.target) : undefined;
  const page = d.scope === "page" ? pageTarget(d.target) : undefined;
  const doc = {
    schemaVersion: "1.0.0",
    kind: "experiment",
    id,
    key: d.key,
    scope: d.scope,
    variants: d.variants.map((v) => variantDoc(d, v, prop?.prop, page !== undefined)),
    ...scopeFields(d, prop?.prop, page),
    holdout: d.holdout,
    ...(segment !== undefined && { segment }),
    ...(moreSegments.length > 0 && { segments: moreSegments }),
    ...(attributes.length > 0 && { attributes }),
    primaryMetric: { event: d.event, kind: d.kind, direction: d.direction },
    ...(primaries.length > 0 && {
      primaryMetrics: primaries.map((event) => ({ event, kind: d.kind, direction: d.direction })),
    }),
    ...(guardrails.length > 0 && {
      guardrailMetrics: guardrails.map((event) => ({ event, kind: "proportion", direction: "decrease" })),
    }),
    minimumSampleSize: d.minimumSample,
    salt: d.key,
    ...((d.start !== "" || d.end !== "") && {
      schedule: { ...(d.start !== "" && { start: dateTime(d.start) }), ...(d.end !== "" && { end: dateTime(d.end) }) },
    }),
    ...(d.target !== "" && { description: d.target }),
  };
  return new TextEncoder().encode(JSON.stringify(doc));
}

/** The rows of one experiment's definition, read from the stored JSON; a malformed definition has none. */
export function parseDefinition(json: string): {
  scope: string;
  variants: { name: string; weight: number; control: boolean }[];
} {
  const schema = z.object({
    scope: z.string().catch(""),
    variants: z.array(z.object({ name: z.string(), weight: z.number(), control: z.boolean().optional() })).catch([]),
  });
  try {
    const parsed = schema.parse(JSON.parse(json));
    return { scope: parsed.scope, variants: parsed.variants.map((v) => ({ ...v, control: v.control === true })) };
  } catch {
    return { scope: "", variants: [] };
  }
}
