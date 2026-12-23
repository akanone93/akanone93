// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * A plugin's named flows (ACT-061): its action graph documents without a page, `actions/<key>.graph.json`, which
 * `callFlow` runs by name and a page's guards name by ID (NAV-009).
 */

import type { EditSession, WholeWrite } from "../editor/edit-session.ts";
import type { JsonValue } from "../editor/json-patch.ts";
import { uuidv7 } from "../plugin-canvas/screens.ts";
import { isObj, type Obj, placeholderStep } from "./graph-model.ts";

/** A flow as the Editors pane lists it. */
export interface FlowInfo {
  readonly id: string;
  readonly key: string;
  readonly path: string;
  /** Whether it answers as a page guard does. */
  readonly guard: boolean;
}

/** What a new flow is for: steps other steps run, or the decision whether a page opens. */
export type FlowUse = "flow" | "guard";

/** The output a page guard declares (`guardOutput` of the compiler). */
const GUARD_OUTPUT = "GuardResult";

/** `common.schema.json` › `key`: its pattern and its length. */
const KEY = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
const KEY_LENGTH = 64;

/** The flows among a plugin's documents, by name. */
export function flowsOf(documents: readonly { readonly path: string; readonly json: unknown }[]): FlowInfo[] {
  return documents
    .flatMap(({ path, json }) =>
      isObj(json) &&
      json["kind"] === "actionGraph" &&
      json["page"] === undefined &&
      typeof json["id"] === "string" &&
      typeof json["key"] === "string"
        ? [{ id: json["id"], key: json["key"], path, guard: json["output"] === GUARD_OUTPUT }]
        : [],
    )
    .sort((a, b) => a.key.localeCompare(b.key, "en"));
}

/** The names a plugin's action graphs have, a page's own included: each names a file of one folder (SCH-002). */
export const graphKeys = (documents: readonly { readonly json: unknown }[]): string[] =>
  documents.flatMap(({ json }) =>
    isObj(json) && json["kind"] === "actionGraph" && typeof json["key"] === "string" ? [json["key"]] : [],
  );

/** Why a flow cannot have the name: its form, or another action graph of the plugin has it; undefined when it can. */
export function flowKeyProblem(key: string, taken: readonly string[]): "form" | "taken" | undefined {
  if (!KEY.test(key) || key.length > KEY_LENGTH) {
    return "form";
  }
  return taken.includes(key) ? "taken" : undefined;
}

/** The document of the flow `key` of the plugin whose document is at `pluginPath`. */
export const flowPathOf = (pluginPath: string, key: string): string =>
  `${pluginPath.slice(0, pluginPath.length - "plugin.json".length)}actions/${key}.graph.json`;

/**
 * A new flow's document. A graph has at least one step (SCH-023), so a flow starts with the step that ends it, whose
 * place the first step added takes. A guard starts as the usual one: it lets a signed-in user in and shows the page's
 * fallback to anyone else, so that it never opens a page by being unfinished.
 */
export function newFlow(key: string, use: FlowUse, id: string): Obj {
  const doc: Obj = { schemaVersion: "1.0.0", kind: "actionGraph", id, key };
  if (use === "flow") {
    return { ...doc, steps: [placeholderStep()] };
  }
  return {
    ...doc,
    output: GUARD_OUTPUT,
    steps: [
      {
        id: "signedIn",
        action: "condition",
        input: { when: { $expr: "user.authenticated" } },
        // biome-ignore lint/suspicious/noThenProperty: a condition's branch is named `then` in the action registry
        branches: { then: "in", else: "out" },
      },
      { id: "in", action: "stop", input: { result: "allow" } },
      { id: "out", action: "stop", input: { result: "fallback" } },
    ],
  };
}

/** A flow just made: the ID a guard names it by and the document the editor opens, or why it was not made. */
export type FlowCreated =
  | { readonly ok: true; readonly id: string; readonly path: string }
  | Extract<WholeWrite, { readonly ok: false }>;

/** Saves a new flow in the plugin whose document is at `pluginPath`, as part of the undo step `step`. */
export async function createFlow(
  session: EditSession,
  pluginPath: string,
  key: string,
  use: FlowUse,
  step: string,
): Promise<FlowCreated> {
  const id = uuidv7();
  const path = flowPathOf(pluginPath, key);
  const written = await session.create(path, newFlow(key, use, id) as JsonValue, { step });
  return written.ok ? { ok: true, id, path } : written;
}
