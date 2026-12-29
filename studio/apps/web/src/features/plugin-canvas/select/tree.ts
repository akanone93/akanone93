// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { LABEL_SUFFIX } from "@plux/canvas";
import { shallow } from "zustand/shallow";
import type { Node } from "../plugin-model.ts";
import { armLabel, variantArms } from "../variants.ts";

/** Where the part of a widget's item id begins (`LABEL_SUFFIX`, `PAINT_SUFFIX`). */
const PART_MARK = LABEL_SUFFIX[0] as string;

/** Parent, children and depth of every node of a screen tree, by ID (F5: IDs, not positions). */
export interface NodeIndex {
  readonly parent: ReadonlyMap<string, string | null>;
  readonly children: ReadonlyMap<string, readonly string[]>;
  readonly depth: ReadonlyMap<string, number>;
  readonly type: ReadonlyMap<string, string>;
  /** The slot of its parent each node is in; null for a node of its parent's `children`, or a root. */
  readonly slot: ReadonlyMap<string, string | null>;
}

/** Children of a node in document order: slots (in key order; a list slot such as an app bar's `actions` in its own order) then `children`. */
export function childNodes(node: Node): readonly Node[] {
  // A slot holds one widget or, in documents, a list of them; the `Node` type names only the first.
  const slots = Object.values(node.slots ?? {}) as readonly (Node | readonly Node[])[];
  // A Variant's arms follow: the control, then each variant by name, as the compiler orders them (row 304).
  const arms = variantArms(node).map((a) => a.node as unknown as Node);
  return [...slots.flatMap((v) => (Array.isArray(v) ? v : [v as Node])), ...(node.children ?? []), ...arms];
}

/** Notes the slot of `n` each of its slotted children is in; a Variant's arm goes by its variant name, or `control`. */
function noteSlots(n: Node, slot: Map<string, string | null>): void {
  for (const [name, v] of Object.entries(n.slots ?? {}) as [string, Node | readonly Node[]][]) {
    for (const k of Array.isArray(v) ? v : [v as Node]) {
      slot.set(k.id, name);
    }
  }
  for (const arm of variantArms(n)) {
    slot.set(String(arm.node["id"]), armLabel(arm));
  }
}

/** Indexes the trees rooted at `roots`. */
export function indexNodes(roots: readonly (Node | undefined)[]): NodeIndex {
  const parent = new Map<string, string | null>();
  const children = new Map<string, readonly string[]>();
  const depth = new Map<string, number>();
  const type = new Map<string, string>();
  const slot = new Map<string, string | null>();
  const visit = (n: Node, p: string | null, d: number): void => {
    parent.set(n.id, p);
    if (!slot.has(n.id)) {
      slot.set(n.id, null);
    }
    depth.set(n.id, d);
    if (n.type !== undefined) {
      type.set(n.id, n.type);
    }
    const kids = childNodes(n);
    children.set(
      n.id,
      kids.map((k) => k.id),
    );
    noteSlots(n, slot);
    for (const k of kids) {
      visit(k, n.id, d + 1);
    }
  };
  for (const r of roots) {
    if (r !== undefined) {
      visit(r, null, 0);
    }
  }
  return { parent, children, depth, type, slot };
}

/** Whether two indexes say the same of the same nodes, as they do after an edit of a property (STU-121). */
export function sameIndex(a: NodeIndex, b: NodeIndex): boolean {
  return (
    shallow(a.parent, b.parent) &&
    shallow(a.depth, b.depth) &&
    shallow(a.type, b.type) &&
    shallow(a.slot, b.slot) &&
    a.children.size === b.children.size &&
    [...a.children].every(([id, kids]) => shallow(kids, b.children.get(id)))
  );
}

/**
 * The widgets inside a plugin's screens, as the editor's header and the Overview both count them (#5): every indexed
 * node but each screen's root, which is the screen, not a widget.
 */
export function widgetCount(index: NodeIndex, screens: number): number {
  return Math.max(0, index.parent.size - screens);
}

/** `id` and its ancestors, innermost first. */
export function lineage(index: NodeIndex, id: string): string[] {
  const out: string[] = [];
  let cur: string | null | undefined = id;
  while (cur !== null && cur !== undefined && index.parent.has(cur)) {
    out.push(cur);
    cur = index.parent.get(cur);
  }
  return out;
}

/** Hit and item IDs are `<screen>/<node>` (canvas `screens.ts`); the document node ID is the part after the slash. */
export const itemIdOf = (screen: string, node: string): string => `${screen}/${node}`;

export function nodeIdOfHit(hit: string): string {
  const i = hit.indexOf("/");
  const id = i < 0 ? hit : hit.slice(i + 1);
  // A box's label and the boxes a widget paints are items of their own (`#label`, `#paint0`…); a hit on one is a hit on
  // the widget. A copy the canvas draws of a list's item template (`~item3`, PC-24), a list's default state view or an
  // app bar's implied button (`~…`) is a hit on the widget it stands for.
  const part = id.search(/[#~]/);
  return part < 0 ? id : id.slice(0, part);
}

/**
 * The screen whose device frame, header or overflow band item `hit` is (`screen:`, `title:`, `overflow:`), if any; a
 * part of the header (`title:<screen>#meta`, its route and kind) is the header.
 */
export function screenOfItem(hit: string): string | undefined {
  for (const prefix of ["screen:", "title:", "overflow:"]) {
    if (hit.startsWith(prefix)) {
      const rest = hit.slice(prefix.length);
      const part = rest.indexOf(PART_MARK);
      return part < 0 ? rest : rest.slice(0, part);
    }
  }
  return undefined;
}

/**
 * The document nodes under the pointer, topmost first and once each: item ids (`<screen>/<node>`, a widget's parts)
 * become node ids, and a screen's frame, title or overflow band stands for the screen's root. Anything else (ghosts,
 * arrows) is left out.
 */
export function nodesOfHits(
  hits: readonly string[],
  index: NodeIndex,
  rootOf: (screen: string) => string | undefined,
): string[] {
  const out: string[] = [];
  for (const hit of hits) {
    const screen = screenOfItem(hit);
    const id = screen === undefined ? nodeIdOfHit(hit) : rootOf(screen);
    if (id !== undefined && index.parent.has(id) && !out.includes(id)) {
      out.push(id);
    }
  }
  return out;
}
