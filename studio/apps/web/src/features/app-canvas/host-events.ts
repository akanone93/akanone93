// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The events the app and its host send each other, as `app.json` › `hostEvents` declares them (HST-013). The recipes
 * run inside the app canvas's edit session, each as one undo step.
 */

import { eventInput, objectsIn } from "../action-graph/declared-events.ts";
import { isObj, type Obj } from "../action-graph/graph-model.ts";
import type { DocumentDraft } from "../editor/edit-session.ts";

export const directions = ["toHost", "toPlux", "both"] as const;
export type Direction = (typeof directions)[number];

export interface HostEventField {
  readonly name: string;
  readonly type: string;
}

export interface HostEvent {
  readonly name: string;
  readonly direction: Direction;
  readonly fields: readonly HostEventField[];
}

const text = (v: unknown): string => (typeof v === "string" ? v : "");
const objects = (v: unknown): Obj[] => (Array.isArray(v) ? v.filter(isObj) : []);

/** The host events the app declares, in the order of the document, which their places here follow. */
export function hostEventsOf(app: unknown): HostEvent[] {
  return objects(isObj(app) ? app["hostEvents"] : undefined).map((e) => ({
    name: text(e["name"]),
    direction: directions.find((d) => d === e["direction"]) ?? "toHost",
    fields: objects(e["fields"]).map((f) => ({ name: text(f["name"]), type: text(f["type"]) })),
  }));
}

/** The form of `common.schema.json` › `name`. */
const NAME = /^[a-z][a-zA-Z0-9]*$/;
const NAME_LENGTH = 64;

/** Why a host event, or a field of one, cannot have the name beside the others; undefined when it can. */
export function hostNameProblem(name: string, others: readonly string[]): "form" | "taken" | undefined {
  if (!NAME.test(name) || name.length > NAME_LENGTH) {
    return "form";
  }
  return others.includes(name) ? "taken" : undefined;
}

/** The first of `base`, `base2`, … that is not taken. */
export function freshHostName(base: string, taken: readonly string[]): string {
  for (let n = 1; ; n += 1) {
    const name = n === 1 ? base : `${base}${n}`;
    if (!taken.includes(name)) {
      return name;
    }
  }
}

/** The host events the documents' steps send. */
export function sentIn(documents: readonly unknown[]): ReadonlySet<string> {
  const sent = documents.flatMap((d) =>
    [...objectsIn(d)].flatMap((o) =>
      o["action"] === "emitHostEvent" && isObj(o["input"]) ? [text(o["input"]["event"])] : [],
    ),
  );
  return new Set(sent);
}

type Recipe = (doc: DocumentDraft) => void;

/** Changes a list of an object, made when it is missing and removed with its last item. */
function changeList(owner: Obj, key: string, change: (list: Obj[]) => void): void {
  const list = Array.isArray(owner[key]) ? (owner[key] as Obj[]) : [];
  change(list);
  if (list.length === 0) {
    delete owner[key];
  } else if (owner[key] !== list) {
    owner[key] = list;
  }
}

export const addHostEvent =
  (name: string): Recipe =>
  (doc) =>
    changeList(doc, "hostEvents", (list) => list.push({ name }));

export const removeHostEvent =
  (name: string): Recipe =>
  (doc) =>
    changeList(doc, "hostEvents", (list) => {
      const at = list.findIndex((e) => e["name"] === name);
      if (at >= 0) {
        list.splice(at, 1);
      }
    });

/** Changes the declaration of the host event `name`. */
const changeEvent =
  (name: string, change: (event: Obj) => void): Recipe =>
  (doc) => {
    const event = objects(doc["hostEvents"]).find((e) => e["name"] === name);
    if (event !== undefined) {
      change(event);
    }
  };

/** Sets who sends the event; plugins do when nothing is said. */
export const setDirection = (name: string, direction: Direction): Recipe =>
  changeEvent(name, (event) => {
    if (direction === "toHost") {
      delete event["direction"];
    } else {
      event["direction"] = direction;
    }
  });

export const addField = (name: string, field: HostEventField): Recipe =>
  changeEvent(name, (event) => changeList(event, "fields", (list) => list.push({ ...field })));

export const removeField = (name: string, index: number): Recipe =>
  changeEvent(name, (event) => changeList(event, "fields", (list) => list.splice(index, 1)));

export const setField = (name: string, index: number, values: Partial<HostEventField>): Recipe =>
  changeEvent(name, (event) => {
    const field = objects(event["fields"])[index];
    if (field !== undefined) {
      Object.assign(field, values);
    }
  });

/** Gives a host event another name, with the app's own handler of it and the app's own steps that send it. */
export function renameHostEvent(from: string, to: string): Recipe {
  return (doc) => {
    changeEvent(from, (event) => {
      event["name"] = to;
    })(doc);
    const triggers = doc["triggers"];
    const handled = isObj(triggers) ? triggers["hostEvents"] : undefined;
    if (isObj(handled) && from in handled) {
      handled[to] = handled[from];
      delete handled[from];
    }
    for (const o of [...objectsIn(triggers)]) {
      const input = eventInput(o, "emitHostEvent", from);
      if (input !== undefined) {
        input["event"] = to;
      }
    }
  };
}
