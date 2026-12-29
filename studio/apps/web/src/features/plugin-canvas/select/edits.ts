// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { widget } from "@plux/schema";
import { variantArms } from "../variants.ts";
import { type ArrowKey, nudgeDelta } from "./geometry.ts";

/** Document edits of canvas interactions (STU-067) as recipes for the injected `edit` function. */

export type EditFn = (
  docId: string,
  recipe: (draft: unknown) => void,
  options?: { group?: string; step?: string },
) => void;

/** As `EditFn`, over the page's whole document: its forms and settings as well as its widgets. */
export type EditPageFn = (
  docId: string,
  recipe: (page: Record<string, unknown>) => void,
  options?: { group?: string; step?: string },
) => void;

interface Obj {
  type?: unknown;
  left?: unknown;
  top?: unknown;
  width?: unknown;
  height?: unknown;
  id?: unknown;
  props?: unknown;
  children?: unknown;
  slots?: unknown;
  offset?: unknown;
  size?: unknown;
  x?: unknown;
  y?: unknown;
  [key: string]: unknown;
}

const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** Where a node sits in its parent: the array and index, or the slot name. */
export interface Place {
  readonly node: Obj;
  readonly parent: Obj | null;
  readonly list: unknown[] | null;
  readonly index: number;
  readonly slot: string | null;
}

/** Node `id` among the nodes of `list` (a `children` array, or a list slot's when `slot` is set), at any depth. */
function searchList(owner: Obj, list: unknown[], slot: string | null, id: string): Place | null {
  for (const [i, child] of list.entries()) {
    if (isObj(child) && child.id === id) {
      return { node: child, parent: owner, list, index: i, slot };
    }
    const deeper = findNode(child, id, owner);
    if (deeper !== null) {
      return deeper;
    }
  }
  return null;
}

function searchIn(owner: Obj, id: string): Place | null {
  const slots = isObj(owner.slots) ? owner.slots : {};
  for (const [name, child] of Object.entries(slots)) {
    // A list slot (an app bar's `actions`, a scroll view's `slivers`) holds its nodes in an array.
    const found = Array.isArray(child)
      ? searchList(owner, child, name, id)
      : isObj(child) && child.id === id
        ? { node: child, parent: owner, list: null, index: -1, slot: name }
        : findNode(child, id, owner);
    if (found !== null) {
      return found;
    }
  }
  const child = searchList(owner, Array.isArray(owner.children) ? owner.children : [], null, id);
  return child ?? searchArms(owner, id);
}

/**
 * Node `id` in a Variant's arms (row 304). An arm's own root is found with neither a list nor a slot, so a recipe can
 * change its props but never removes, wraps or moves it: a Variant keeps its control and every variant it names.
 */
function searchArms(owner: Obj, id: string): Place | null {
  for (const arm of variantArms(owner)) {
    const found = arm.node["id"] === id ? { node: arm.node, parent: owner, list: null, index: -1, slot: null } : null;
    const place = found ?? searchIn(arm.node, id);
    if (place !== null) {
      return place;
    }
  }
  return null;
}

/** Finds the node `id` below `root` (a draft). */
export function findNode(root: unknown, id: string, parent: Obj | null = null): Place | null {
  if (!isObj(root)) {
    return null;
  }
  return root.id === id ? { node: root, parent, list: null, index: -1, slot: null } : searchIn(root, id);
}

function propsOf(node: Obj): Obj {
  if (!isObj(node.props)) {
    node.props = {};
  }
  return node.props as Obj;
}

const FLOW = new Set(["Row", "Column", "Wrap", "Flex"]);

/** The `Positioned` that places \`node\` in a \`Stack\`: the node itself, or its parent when the node is its child. */
function positionedOf(draft: unknown, place: Place): Obj | null {
  const candidate =
    place.node.type === "Positioned" ? place.node : place.parent?.type === "Positioned" ? place.parent : null;
  if (candidate === null || typeof candidate.id !== "string") {
    return null;
  }
  const outer = findNode(draft, candidate.id);
  return outer?.parent?.type === "Stack" ? candidate : null;
}

const num = (v: unknown): number => (typeof v === "number" ? v : 0);

/** Which sibling step an arrow means in a flow parent (F5: arrows step one sibling), or 0. */
function flowStep(parentType: unknown, key: ArrowKey): number {
  const back = key === "ArrowUp" || key === "ArrowLeft";
  const column = parentType === "Column";
  const row = parentType === "Row";
  const horizontal = key === "ArrowLeft" || key === "ArrowRight";
  if ((column && horizontal) || (row && !horizontal)) {
    return 0;
  }
  return back ? -1 : 1;
}

/**
 * Nudge / move by an arrow key, following the parent (F5): in a \`Stack\` the child's \`Positioned\` left/top change
 * by 1 px (Shift 10 px); in Row, Column or Wrap the node steps one sibling; anywhere else nothing changes.
 */
export function nudgeRecipe(id: string, key: ArrowKey, shift: boolean): (draft: unknown) => void {
  return (draft) => {
    const p = findNode(draft, id);
    if (p === null) {
      return;
    }
    const positioned = positionedOf(draft, p);
    if (positioned !== null) {
      const d = nudgeDelta(key, shift);
      const props = propsOf(positioned);
      props.left = num(props.left) + d.x;
      props.top = num(props.top) + d.y;
      return;
    }
    const step =
      p.parent !== null && p.list !== null && FLOW.has(String(p.parent.type)) ? flowStep(p.parent.type, key) : 0;
    const to = p.index + step;
    if (step !== 0 && p.list !== null && to >= 0 && to < p.list.length) {
      const [moved] = p.list.splice(p.index, 1);
      p.list.splice(to, 0, moved);
    }
  };
}

/** Move by a drag: in a \`Stack\` the \`Positioned\` left/top change by (dx, dy) rounded to whole pixels; else nothing. */
export function moveRecipe(id: string, dx: number, dy: number): (draft: unknown) => void {
  return (draft) => {
    const p = findNode(draft, id);
    const positioned = p === null ? null : positionedOf(draft, p);
    if (positioned !== null) {
      const props = propsOf(positioned);
      props.left = num(props.left) + Math.round(dx);
      props.top = num(props.top) + Math.round(dy);
    }
  };
}

/** Resize: sets width/height only where the node's descriptor has those size props. */
export function resizeRecipe(
  id: string,
  width: number,
  height: number,
  propsOfType: (type: string) => readonly string[] = (t) => widget(t)?.props.map((p) => p.name) ?? [],
): (draft: unknown) => void {
  return (draft) => {
    const p = findNode(draft, id);
    const names = typeof p?.node.type === "string" ? propsOfType(p.node.type) : [];
    if (p === null || !names.includes("width") || !names.includes("height")) {
      return;
    }
    const props = propsOf(p.node);
    props.width = width;
    props.height = height;
  };
}

/** Reparent: moves `ids` into `parent` at `index`; refuses to move a node into itself. */
export function reparentRecipe(ids: readonly string[], parent: string, index: number): (draft: unknown) => void {
  return (draft) => {
    const target = findNode(draft, parent);
    if (target === null || ids.some((id) => findNode(findNode(draft, id)?.node, parent) !== null)) {
      return;
    }
    const moved: unknown[] = [];
    for (const id of ids) {
      const p = findNode(draft, id);
      if (p?.list != null) {
        moved.push(p.list.splice(p.index, 1)[0]);
      }
    }
    if (!Array.isArray(target.node.children)) {
      target.node.children = [];
    }
    const kids = target.node.children as unknown[];
    kids.splice(Math.min(index, kids.length), 0, ...moved);
  };
}

/** Removes a node from its parent's list or slot; false when it has neither. */
function detach(p: Place): boolean {
  if (p.list !== null) {
    p.list.splice(p.index, 1);
    return true;
  }
  if (p.slot !== null && p.parent !== null && isObj(p.parent.slots)) {
    delete p.parent.slots[p.slot];
    return true;
  }
  return false;
}

/**
 * Drops `id` into the Stack `stack` at `position`: the node is lifted out of its parent (with its own `Positioned`
 * when it has one) and placed in a `Positioned` whose left/top are the drop point (F5). Only schema fields are written.
 */
export function stackDropRecipe(
  id: string,
  stack: string,
  position: { readonly left: number; readonly top: number },
  fresh: () => string,
): (draft: unknown) => void {
  return (draft) => {
    const target = findNode(draft, stack);
    const p = findNode(draft, id);
    if (target === null || p === null || p.parent === null || findNode(p.node, stack) !== null) {
      return;
    }
    const outer = positionedOf(draft, p);
    const lifted = outer === null ? p : findNode(draft, String(outer.id));
    if (lifted === null || lifted.parent === null) {
      return;
    }
    if (!detach(lifted)) {
      return;
    }
    const wrapper = outer ?? { id: fresh(), type: "Positioned", slots: { child: p.node } };
    propsOf(wrapper).left = position.left;
    propsOf(wrapper).top = position.top;
    if (!Array.isArray(target.node.children)) {
      target.node.children = [];
    }
    (target.node.children as unknown[]).push(wrapper);
  };
}

/** Wrap: replaces `id` by a new `wrapper` node (given ID and type) that contains it. */
export function wrapRecipe(id: string, wrapperId: string, wrapperType: string): (draft: unknown) => void {
  return (draft) => {
    const p = findNode(draft, id);
    if (p === null || p.parent === null) {
      return;
    }
    const wrapper = { id: wrapperId, type: wrapperType, children: [p.node] };
    if (p.list !== null) {
      p.list[p.index] = wrapper;
    } else if (p.slot !== null && isObj(p.parent.slots)) {
      p.parent.slots[p.slot] = wrapper;
    }
  };
}

/** Unwrap: replaces a container by its children. */
export function unwrapRecipe(id: string): (draft: unknown) => void {
  return (draft) => {
    const p = findNode(draft, id);
    if (p?.list == null) {
      return;
    }
    const kids = Array.isArray(p.node.children) ? p.node.children : [];
    p.list.splice(p.index, 1, ...kids);
  };
}

/**
 * The fields of a node whose `id`s are not node identifiers: the steps of an inline action graph have names, unique in
 * their graph; literal data may have any `id`; a component reference names a component document (SCH-030).
 */
const NOT_NODES: ReadonlySet<string> = new Set(["events", "props", "component", "components"]);

/**
 * Clones `node` with the ID of every node in it replaced by `fresh(oldId)`, and what refers to those nodes inside the
 * copy with them; also returns the old-to-new map.
 */
export function cloneWithFreshIds(
  node: unknown,
  fresh: (oldId: string) => string,
): { node: unknown; map: Map<string, string> } {
  const map = new Map<string, string>();
  const collect = (n: unknown): void => {
    if (Array.isArray(n)) {
      n.forEach(collect);
    } else if (isObj(n)) {
      if (typeof n["id"] === "string") {
        map.set(n["id"], fresh(n["id"]));
      }
      for (const [k, v] of Object.entries(n)) {
        if (!NOT_NODES.has(k)) {
          collect(v);
        }
      }
    }
  };
  const copy = (n: unknown): unknown => {
    if (typeof n === "string") {
      return map.get(n) ?? n;
    }
    if (Array.isArray(n)) {
      return n.map(copy);
    }
    return isObj(n) ? Object.fromEntries(Object.entries(n).map(([k, v]) => [map.get(k) ?? k, copy(v)])) : n;
  };
  collect(node);
  return { node: copy(node), map };
}

/** Duplicate: inserts a copy with fresh IDs right after `id` (children lists only). */
export function duplicateRecipe(id: string, fresh: (oldId: string) => string): (draft: unknown) => void {
  return (draft) => {
    const p = findNode(draft, id);
    if (p?.list == null) {
      return;
    }
    p.list.splice(p.index + 1, 0, cloneWithFreshIds(JSON.parse(JSON.stringify(p.node)), fresh).node);
  };
}

/** Takes node `id` out of its list or slot and hands it to `taken` (a move to another page, PC-20). */
export function takeOutRecipe(id: string, taken: (node: unknown) => void): (draft: unknown) => void {
  return (draft) => {
    const p = findNode(draft, id);
    if (p === null || p.parent === null) {
      return;
    }
    if (p.list !== null) {
      p.list.splice(p.index, 1);
    } else if (p.slot !== null && isObj(p.parent.slots)) {
      delete p.parent.slots[p.slot];
    } else {
      return;
    }
    // A plain copy: the draft the recipe runs on is gone once the edit ends, and the node goes to another page.
    taken(JSON.parse(JSON.stringify(p.node)) as unknown);
  };
}

/** Where a dropped node goes: `parent`'s `children` at `index`, or its `slot` (at `index` when the slot is a list). */
export interface Spot {
  readonly parent: string;
  readonly index: number;
  readonly slot?: string | null;
  readonly list?: boolean;
}

/** Inserts `node` into the array `list` at `index`, or at its end; returns the array. */
function insertAt(list: unknown, index: number, node: unknown): unknown[] {
  const out = Array.isArray(list) ? list : [];
  out.splice(Math.min(index, out.length), 0, node);
  return out;
}

/** The slot name of `spot`, or undefined for its parent's `children`. */
const slotName = (spot: Spot): string | undefined => (spot.slot === null ? undefined : spot.slot);

/** Whether `spot` is a single slot that already holds a node. */
const slotTaken = (target: Place, spot: Spot): boolean => {
  const name = slotName(spot);
  return name !== undefined && spot.list !== true && isObj(target.node.slots) && target.node.slots[name] !== undefined;
};

/** Puts `node` at `spot`: into a list at its index, or into an empty single slot. */
export function putRecipe(node: unknown, spot: Spot): (draft: unknown) => void {
  return (draft) => {
    const target = findNode(draft, spot.parent);
    const name = slotName(spot);
    if (target === null || slotTaken(target, spot)) {
      return;
    }
    if (name === undefined) {
      target.node.children = insertAt(target.node.children, spot.index, node);
      return;
    }
    const slots = isObj(target.node.slots) ? target.node.slots : {};
    slots[name] = spot.list === true ? insertAt(slots[name], spot.index, node) : node;
    target.node.slots = slots;
  };
}

/**
 * Moves node `id` to `spot` in the same page (PC-20), first into the wrapper `wrap` makes of it when given; nothing when
 * the spot is inside the node, or is a single slot that is taken. `spot.index` counts the list without the node.
 */
export function moveToRecipe(id: string, spot: Spot, wrap?: (node: unknown) => unknown): (draft: unknown) => void {
  return (draft) => {
    const at = findNode(draft, id);
    const target = findNode(draft, spot.parent);
    if (at === null || target === null || findNode(at.node, spot.parent) !== null || slotTaken(target, spot)) {
      return;
    }
    let moved: unknown;
    takeOutRecipe(id, (node) => {
      moved = node;
    })(draft);
    if (moved !== undefined) {
      putRecipe(wrap === undefined ? moved : wrap(moved), spot)(draft);
    }
  };
}
