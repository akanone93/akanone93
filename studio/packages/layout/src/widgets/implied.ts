// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The buttons Flutter's `AppBar` adds on its own (STU-005): under a `Scaffold` with a drawer, a `DrawerButton` as the
 * leading widget, unless the bar has one or `automaticallyImplyLeading` is false; with an end drawer, an
 * `EndDrawerButton` in the place of missing actions, unless `automaticallyImplyActions` is false. A back button, which
 * depends on the pages below, is not the screen's to know. The added ids carry `#`, so the canvas cannot select them.
 */

import type { WidgetNode } from "./screen.ts";

type Slot = WidgetNode | WidgetNode[] | undefined;
type Slots = Record<string, Slot>;

const BARS: ReadonlySet<string> = new Set(["AppBar", "SliverAppBar"]);

const menu = (bar: string, side: "drawer" | "endDrawer"): WidgetNode => ({
  id: `${bar}#${side}`,
  type: "IconButton",
  slots: { icon: { id: `${bar}#${side}-icon`, type: "Icon", props: { icon: { set: "material", name: "menu" } } } },
  events: { onPressed: [{ id: "open", action: "openDrawer", input: {} }] },
});

const filled = (slot: Slot): boolean => (Array.isArray(slot) ? slot.length > 0 : slot !== undefined);

function implied(node: WidgetNode, drawer: boolean, end: boolean): WidgetNode {
  const slots = (node.slots ?? {}) as Slots;
  const added: Slots = {};
  if (drawer && !filled(slots["leading"]) && node.props?.["automaticallyImplyLeading"] !== false) {
    added["leading"] = menu(node.id, "drawer");
  }
  if (end && !filled(slots["actions"]) && node.props?.["automaticallyImplyActions"] !== false) {
    added["actions"] = [menu(node.id, "endDrawer")];
  }
  return Object.keys(added).length === 0 ? node : { ...node, slots: { ...slots, ...added } as WidgetNode["slots"] };
}

function walk(node: WidgetNode, drawer: boolean, end: boolean): WidgetNode {
  const slots = node.slots as Slots | undefined;
  // `Scaffold.maybeOf`: the nearest scaffold above a bar is the one whose drawers it opens.
  const own = node.type === "Scaffold";
  const hasDrawer = own ? filled(slots?.["drawer"]) : drawer;
  const hasEnd = own ? filled(slots?.["endDrawer"]) : end;
  const inner = (child: WidgetNode) => walk(child, hasDrawer, hasEnd);
  const out = BARS.has(node.type ?? "") && (drawer || end) ? implied(node, drawer, end) : node;
  const next = out.slots as Slots | undefined;
  return {
    ...out,
    ...(out.children === undefined ? {} : { children: out.children.map(inner) }),
    ...(next === undefined
      ? {}
      : {
          slots: Object.fromEntries(
            Object.entries(next).map(([k, s]) => [k, Array.isArray(s) ? s.map(inner) : s && inner(s)]),
          ) as WidgetNode["slots"],
        }),
  };
}

/** `root` with the drawer buttons its app bars get on the device. */
export function withImpliedButtons(root: WidgetNode | null | undefined): WidgetNode | null | undefined {
  return root === null || root === undefined ? root : walk(root, false, false);
}
