// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What a proposal of the assistant says, read for Studio (AI-005): its changes in the groups that are accepted
 * together, what each one does, the documents it makes and the nodes it touches.
 */

import type { AiChange, AiDocument, Document } from "@plux/api";
import { type JsonValue, jsonEqual } from "../editor/json-patch.ts";
import { parseDocument } from "../plugin-canvas/plugin-model.ts";

/** Changes that need each other: a person accepts or leaves out all of them. */
export interface ChangeGroup {
  readonly id: number;
  readonly changes: readonly AiChange[];
  /** Why the group needs a decision of its own (AI-042), in the server's words; empty when it does not. */
  readonly security: readonly string[];
}

/** The changes by their groups: those that need a decision of their own first, then in the order of the proposal. */
export function groupsOf(changes: readonly AiChange[]): readonly ChangeGroup[] {
  const byId = new Map<number, AiChange[]>();
  for (const c of changes) {
    byId.set(c.group, [...(byId.get(c.group) ?? []), c]);
  }
  const groups = [...byId].map(([id, list]) => ({
    id,
    changes: list,
    security: [...new Set(list.flatMap((c) => c.security))],
  }));
  return [...groups.filter((g) => g.security.length > 0), ...groups.filter((g) => g.security.length === 0)];
}

/** What is chosen at first: every group but those that need a decision of their own. */
export function chosenAtFirst(groups: readonly ChangeGroup[]): ReadonlySet<number> {
  return new Set(groups.filter((g) => g.security.length === 0).map((g) => g.id));
}

/** The ids of the changes in the chosen groups, in the order of the proposal. */
export function changeIds(changes: readonly AiChange[], chosen: ReadonlySet<number>): number[] {
  return changes.filter((c) => chosen.has(c.group)).map((c) => c.id);
}

/** The JSON of a document or of a change's side: undefined for one that is not there. */
export function jsonOf(content: Uint8Array): JsonValue | undefined {
  return content.length === 0 ? undefined : (parseDocument(content) as JsonValue | undefined);
}

/** Documents by their path; null for one that is not there. */
export type Documents = Readonly<Record<string, JsonValue | null>>;

/** Documents of the server by their path. */
export function documentsOf(list: readonly AiDocument[]): Documents {
  return Object.fromEntries(list.map((d) => [d.path, jsonOf(d.content) ?? null]));
}

type Obj = Readonly<Record<string, unknown>>;
const isObject = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);
const text = (v: unknown): string | undefined => (typeof v === "string" && v !== "" ? v : undefined);

/** A document's own word for what it is: `page`, `component`, `actionGraph` and so on. */
export function kindOf(content: unknown): string {
  return isObject(content) ? (text(content["kind"]) ?? "") : "";
}

/** The name people know a document by: its title, its name, or its key. */
export function nameOf(content: unknown): string | undefined {
  return isObject(content) ? (text(content["title"]) ?? text(content["name"]) ?? text(content["key"])) : undefined;
}

/** The id of a page document. */
export function pageIdOf(content: unknown): string | undefined {
  return kindOf(content) === "page" && isObject(content) ? text(content["id"]) : undefined;
}

/** The folder of each plugin in the project's layout with the plugin's id: `plugins/shop/` for one with the key shop. */
export type PluginFolders = ReadonlyMap<string, string>;

/** The plugins' folders, from the documents of the project. */
export function pluginFolders(documents: readonly Pick<Document, "path" | "pluginId">[]): PluginFolders {
  const out = new Map<string, string>();
  for (const d of documents) {
    if (d.pluginId !== "" && (d.path === "plugin.json" || d.path.endsWith("/plugin.json"))) {
      out.set(d.path.slice(0, -"plugin.json".length), d.pluginId);
    }
  }
  return out;
}

/** The plugin a document belongs to; empty for the app's own. */
export function pluginOf(path: string, folders: PluginFolders): string {
  let at = "";
  let found = "";
  for (const [folder, plugin] of folders) {
    if (path.startsWith(folder) && folder.length >= at.length) {
      at = folder;
      found = plugin;
    }
  }
  return found;
}

/** What happened to a node, as the canvas marks it. */
export type ChangeMark = "added" | "changed" | "moved" | "removed";

const MARKS: Readonly<Record<string, ChangeMark>> = {
  insertNode: "added",
  replaceNode: "changed",
  moveNode: "moved",
  deleteNode: "removed",
  setValue: "changed",
  unsetValue: "changed",
  upsertEntry: "changed",
  removeEntry: "changed",
};

/** The node a change is about: the one it adds, moves or removes, or the one whose value it sets. */
export function nodeOf(change: AiChange): string {
  return change.node !== "" ? change.node : change.target;
}

/**
 * The nodes the chosen changes touch and how (AI-005). A new page is marked as a whole: `rootOf` gives the root of a
 * page. A node that was added stays "added" when it is changed as well.
 */
export function marksOf(
  changes: readonly AiChange[],
  chosen: ReadonlySet<number>,
  rootOf: (page: string) => string | undefined,
): ReadonlyMap<string, ChangeMark> {
  const out = new Map<string, ChangeMark>();
  for (const c of changes) {
    if (!chosen.has(c.group)) {
      continue;
    }
    if (c.op === "createDocument") {
      const root = rootOf(nodeOf(c));
      if (root !== undefined) {
        out.set(root, "added");
      }
      continue;
    }
    const mark = MARKS[c.op];
    const id = nodeOf(c);
    if (mark !== undefined && id !== "" && out.get(id) !== "added") {
      out.set(rootOf(id) ?? id, mark);
    }
  }
  return out;
}

/** The type of every node in the documents, by the node's id. */
export function nodeTypes(...documents: readonly Documents[]): ReadonlyMap<string, string> {
  const out = new Map<string, string>();
  const visit = (v: unknown): void => {
    if (Array.isArray(v)) {
      v.forEach(visit);
    } else if (isObject(v)) {
      const id = text(v["id"]);
      const type = text(v["type"]);
      if (id !== undefined && type !== undefined) {
        out.set(id, type);
      }
      Object.values(v).forEach(visit);
    }
  };
  for (const list of documents) {
    Object.values(list).forEach(visit);
  }
  return out;
}

/** A JSON Pointer as people read it: `/props/style/color` is `style.color`. */
export function readablePath(pointer: string): string {
  return pointer
    .split("/")
    .slice(1)
    .map((s) => s.replaceAll("~1", "/").replaceAll("~0", "~"))
    .filter((s, i) => !(i === 0 && s === "props"))
    .join(".");
}

const LONGEST = 80;

/** A value in one line, shortened. */
export function shortValue(content: Uint8Array): string {
  const v = jsonOf(content);
  const line = v === undefined ? "" : typeof v === "string" ? v : JSON.stringify(v);
  return line.length > LONGEST ? `${line.slice(0, LONGEST - 1)}…` : line;
}

/** The documents a proposal changes, the pages first, each once. */
export function touched(after: Documents, before: Documents): readonly string[] {
  const paths = Object.keys(after).filter((p) => !jsonEqual(after[p], before[p] ?? null));
  const page = (p: string) => kindOf(after[p]) === "page";
  return [...paths.filter(page), ...paths.filter((p) => !page(p))];
}
