// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/** A valid node of every widget: as inserted from the Insert tab, inside the parents it needs. */

import type { WidgetDescriptor } from "@plux/schema";
import { buildNode, type StarterTexts } from "../catalogue.ts";
import type { Obj } from "./validator.ts";

const starter: StarterTexts = {
  text: "Text",
  button: "Button",
  chip: "Chip",
  item: "Item",
  title: "Title",
  add: "Add",
  first: "One",
  second: "Two",
};

let n = 0x1000;
const newId = () => `01e0c450-6c00-7000-8000-${(++n).toString(16).padStart(12, "0")}`;

/** Parents a widget is only valid inside, outermost first, each with the slot the next goes in. */
const PARENTS: Readonly<Record<string, readonly (readonly [string, string])[]>> = {
  Expanded: [["Row", "children"]],
  Flexible: [["Row", "children"]],
  Spacer: [["Row", "children"]],
  Positioned: [["Stack", "children"]],
  TableCell: [["Table", "children"]],
};

export interface Placed {
  /** The node to put under the page's root. */
  readonly root: Obj;
  /** The widget under test within it. */
  readonly node: Obj;
  /** The pointer from `root` to `node`. */
  readonly pointer: string;
}

export function place(d: WidgetDescriptor): Placed {
  const node = buildNode(d, newId, starter) as unknown as Obj;
  let parents = PARENTS[d.type] ?? [];
  if (d.type.startsWith("Sliver")) {
    parents = [["CustomScrollView", "slivers"]];
  }
  let root = node;
  let pointer = "";
  for (const [type, slot] of [...parents].reverse()) {
    root = { id: newId(), type, ...(slot === "children" ? { children: [root] } : { slots: { [slot]: [root] } }) };
    pointer = `${slot === "children" ? "/children/0" : `/slots/${slot}/0`}${pointer}`;
  }
  return { root, node, pointer };
}

/** A deep copy of a placed node with ids of its own, the widget under test changed by `change`. */
export function copyWith(p: Placed, change: (node: Obj) => void): Obj {
  const root = structuredClone(p.root);
  const reid = (v: unknown): void => {
    if (Array.isArray(v)) {
      v.forEach(reid);
    } else if (v !== null && typeof v === "object") {
      const o = v as Obj;
      if (typeof o["id"] === "string" && typeof o["type"] === "string") {
        o["id"] = newId();
      }
      Object.values(o).forEach(reid);
    }
  };
  reid(root);
  let at: unknown = root;
  for (const part of p.pointer.split("/").slice(1)) {
    at = (at as Obj)[part];
  }
  change(at as Obj);
  return root;
}
