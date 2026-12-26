// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The events a component declares (SCH-030): what `emitEvent` names inside the component, and what the places that
 * use the component handle. The recipes run inside the edit pipeline, each as one undo step.
 */

import type { DocumentDraft } from "../editor/edit-session.ts";
import { instanceRef } from "../plugin-canvas/component-instances.ts";
import { isObj, type Obj } from "./graph-model.ts";

/** An event as its document declares it; without a payload it carries none. */
export interface DeclaredEvent {
  readonly name: string;
  readonly payload?: string;
}

/** A component document of the plugin. */
export interface ComponentInfo {
  readonly id: string;
  readonly path: string;
  readonly name: string;
  readonly events: readonly DeclaredEvent[];
}

/** The form of a component event's name (`component.schema.json`). */
const EVENT_NAME = /^on[A-Z][A-Za-z0-9]*$/;
const NAME_LENGTH = 64;

/** The events a component document declares; one without a name is the JSON editor's to repair. */
export function declaredEvents(doc: unknown): DeclaredEvent[] {
  return (isObj(doc) && Array.isArray(doc["events"]) ? doc["events"] : []).flatMap((e: unknown) =>
    isObj(e) && typeof e["name"] === "string"
      ? [{ name: e["name"], ...(typeof e["payload"] === "string" ? { payload: e["payload"] } : {}) }]
      : [],
  );
}

/** The components among the documents, by name. */
export function componentsIn(docs: readonly { readonly path: string; readonly json: unknown }[]): ComponentInfo[] {
  return docs
    .flatMap(({ path, json }) => {
      if (!isObj(json) || json["kind"] !== "component" || typeof json["id"] !== "string") {
        return [];
      }
      const name = [json["name"], json["key"]].find((n) => typeof n === "string" && n !== "");
      return [{ id: json["id"], path, name: String(name ?? path), events: declaredEvents(json) }];
    })
    .sort((a, b) => a.name.localeCompare(b.name, "en"));
}

/** Why an event cannot have the name beside the component's others; undefined when it can. */
export function eventNameProblem(name: string, others: readonly string[]): "form" | "taken" | undefined {
  if (!EVENT_NAME.test(name) || name.length > NAME_LENGTH) {
    return "form";
  }
  return others.includes(name) ? "taken" : undefined;
}

/** The first of `onEvent`, `onEvent2`, … the component has not declared. */
export function freshEventName(events: readonly DeclaredEvent[]): string {
  const taken = new Set(events.map((e) => e.name));
  for (let n = 1; ; n += 1) {
    const name = n === 1 ? "onEvent" : `onEvent${n}`;
    if (!taken.has(name)) {
      return name;
    }
  }
}

type EventRecipe = (doc: DocumentDraft) => void;

/** Declares an event, after the others. */
export function addEvent(name: string): EventRecipe {
  return (doc) => {
    if (Array.isArray(doc["events"])) {
      doc["events"].push({ name });
    } else {
      doc["events"] = [{ name }];
    }
  };
}

const positionOf = (events: unknown, name: string): number =>
  Array.isArray(events) ? events.findIndex((e) => isObj(e) && e["name"] === name) : -1;

/** Removes the declaration of an event, and the list with the last one. */
export function removeEvent(name: string): EventRecipe {
  return (doc) => {
    const events = doc["events"];
    const at = positionOf(events, name);
    if (!Array.isArray(events) || at < 0) {
      return;
    }
    if (events.length === 1) {
      delete doc["events"];
    } else {
      events.splice(at, 1);
    }
  };
}

/** Sets the type of an event's payload; undefined for an event that carries none. */
export function setEventPayload(name: string, payload: string | undefined): EventRecipe {
  return (doc) => {
    const events = doc["events"];
    const event: unknown = Array.isArray(events) ? events[positionOf(events, name)] : undefined;
    if (!isObj(event)) {
      return;
    }
    if (payload === undefined) {
      delete event["payload"];
    } else {
      event["payload"] = payload;
    }
  };
}

/** Every object in `value`, itself included. */
export function* objectsIn(value: unknown): Generator<Obj> {
  if (isObj(value)) {
    yield value;
  }
  if (typeof value === "object" && value !== null) {
    for (const v of Object.values(value)) {
      yield* objectsIn(v);
    }
  }
}

/** The input of a step that runs `action` with the event `name`; undefined for any other object. */
export const eventInput = (o: Obj, action: "emitEvent" | "emitHostEvent", name: string): Obj | undefined =>
  o["action"] === action && isObj(o["input"]) && o["input"]["event"] === name ? o["input"] : undefined;

/** Whether an object is a placed component `id` that handles the event `name`. */
const handles = (o: Obj, id: string, name: string): boolean =>
  instanceRef(o)?.id === id && isObj(o["events"]) && name in o["events"];

/** Whether a document names the event of the component `id`: the component itself, or one that handles it. */
export function namesEvent(doc: unknown, id: string, name: string): boolean {
  return (isObj(doc) && doc["id"] === id) || [...objectsIn(doc)].some((o) => handles(o, id, name));
}

/** The handlers of a component's instance with one under another name, in the order they had. */
const renamed = (handlers: Obj, from: string, to: string): Obj =>
  Object.fromEntries(Object.entries(handlers).map(([event, handler]) => [event === from ? to : event, handler]));

/** Renames an event in the component that declares it: its declaration and the steps that emit it. */
function renameOwn(doc: DocumentDraft, from: string, to: string): void {
  const events = doc["events"];
  const declared: unknown = Array.isArray(events) ? events[positionOf(events, from)] : undefined;
  const steps = [...objectsIn(doc)].map((o) => eventInput(o, "emitEvent", from));
  if (isObj(declared)) {
    declared["name"] = to;
  }
  for (const input of steps.filter(isObj)) {
    input["event"] = to;
  }
}

/** Gives an event of the component `id` another name in one document: the component's own, or one that handles it. */
export function renameEvent(id: string, from: string, to: string): EventRecipe {
  return (doc) => {
    if (doc["id"] === id) {
      renameOwn(doc, from, to);
    }
    for (const o of [...objectsIn(doc)].filter((x) => handles(x, id, from))) {
      o["events"] = renamed(o["events"] as Obj, from, to);
    }
  };
}
