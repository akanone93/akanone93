// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { pointerOf } from "../panels/properties-model.ts";
import type { Node } from "../plugin-canvas/plugin-model.ts";

/** A screen as inspect mode sees it: its ID and its root node. */
export interface InspectScreen {
  readonly id: string;
  readonly root: Node | undefined;
}

const prefix = "/pages/";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** The value the JSON Pointer `pointer` names under `doc`, or undefined. */
function at(doc: unknown, pointer: string): unknown {
  let v: unknown = doc;
  for (const raw of pointer.split("/").slice(1)) {
    const seg = raw.replaceAll("~1", "/").replaceAll("~0", "~");
    v = Array.isArray(v) ? v[Number(seg)] : isObj(v) ? v[seg] : undefined;
  }
  return v;
}

/**
 * The document path of a node (DEV-030): `/pages/<screen>` and the node's JSON Pointer in the page document, such as
 * `/pages/home/root/slots/body`. The device names a tapped or failing node so from its bundle's source map, which
 * holds each node's page and pointer (CMP-041), and outlines the node Studio names so (build log row 499).
 */
export function nodePathOf(screens: readonly InspectScreen[], nodeId: string): string | undefined {
  for (const screen of screens) {
    const pointer = screen.root === undefined ? null : pointerOf({ root: screen.root }, nodeId);
    if (pointer !== null) {
      return `${prefix}${screen.id}${pointer}`;
    }
  }
  return undefined;
}

/** The screen and node ID a device-reported path names, or undefined when it names nothing here. */
export function resolveNodePath(
  screens: readonly InspectScreen[],
  path: string,
): { readonly screen: string; readonly node: string } | undefined {
  if (!path.startsWith(prefix)) {
    return undefined;
  }
  const rest = path.slice(prefix.length);
  const cut = rest.indexOf("/");
  const screenId = cut < 0 ? rest : rest.slice(0, cut);
  const pointer = cut < 0 ? "" : rest.slice(cut);
  const screen = screens.find((s) => s.id === screenId);
  if (screen === undefined || !(pointer === "/root" || pointer.startsWith("/root/"))) {
    return undefined;
  }
  const node = at({ root: screen.root }, pointer);
  return isObj(node) && typeof node["id"] === "string" ? { screen: screenId, node: node["id"] } : undefined;
}
