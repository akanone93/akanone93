// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, mock, test } from "bun:test";
import { createStudioI18n } from "@plux/i18n";
import { widget } from "@plux/schema";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { I18nProvider } from "../../i18n-provider.tsx";
import { loadSourceCatalogue } from "../../test-harness.tsx";
import type { Node } from "../plugin-canvas/plugin-model.ts";
import type { PlacedScreen } from "../plugin-canvas/scene.ts";
import type { EditFn } from "../plugin-canvas/select/edits.ts";
import { emptySelection, type Selection } from "../plugin-canvas/select/selection.ts";
import { indexNodes } from "../plugin-canvas/select/tree.ts";
import { buildNode, catalogue, search } from "./catalogue.ts";
import { LeftDock } from "./left-dock.tsx";
import { dropTarget, insertionPoint, insertRecipe, insertWidget, layerDrop, modelOf, moveLayer } from "./model.ts";
import { insertDropHandlers } from "./use-insert-drop.ts";

/** Opens a folded section of the dock by its name, as a person clicks its head (MR-3). */
const openSection = (label: string) =>
  fireEvent.click(
    [...document.querySelectorAll<HTMLElement>(".dock-section-trigger")].find((b) =>
      (b.textContent ?? "").startsWith(label),
    ) as HTMLElement,
  );

afterEach(() => {
  cleanup();
  localStorage.clear();
});

const root: Node = {
  id: "r",
  type: "Column",
  children: [
    { id: "row", type: "Row", children: [{ id: "t1", type: "Text" }] },
    { id: "t2", type: "Text" },
  ],
};
const screens: PlacedScreen[] = [{ id: "pg", title: "Home", at: { x: 0, y: 0 }, root }];
const index = indexNodes([root]);
const model = modelOf([root]);
const screenOf = new Map([...index.parent.keys()].map((id) => [id, "pg"]));
const uuid7 = /^[0-9a-f]{8}-[0-9a-f]{4}-7[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

function dock(canEdit: boolean, selection: Selection, set: (s: Selection) => void, edit: EditFn, top: Node = root) {
  const nodes = top === root ? index : indexNodes([top]);
  const studio = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
  let current = selection;
  return render(
    <I18nProvider studio={studio}>
      <LeftDock
        screens={top === root ? screens : [{ id: "pg", title: "Home", at: { x: 0, y: 0 }, root: top }]}
        entryPage="pg"
        index={nodes}
        screenOf={new Map([...nodes.parent.keys()].map((id) => [id, "pg"]))}
        selection={selection}
        store={{
          get: () => current,
          set: (s) => {
            current = s;
            set(s);
          },
        }}
        edit={edit}
        canEdit={canEdit}
        surface={() => null}
        canvas={() => null}
      />
    </I18nProvider>,
  );
}

describe("[STU-061] left panels", () => {
  test("Layers tree selects into the shared selection and shows the shared selection", async () => {
    const set = mock((_: Selection) => undefined);
    dock(true, { ids: ["t1"], anchor: "t1", scope: "row" }, set, mock());
    fireEvent.click(await screen.findByRole("tab", { name: "Layers" }));
    const rows = await screen.findAllByRole("treeitem");
    const t1 = rows.find((r) => r.getAttribute("data-item-id") === "t1");
    expect(t1?.getAttribute("aria-selected")).toBe("true");
    const t2 = rows.find((r) => r.getAttribute("data-item-id") === "t2");
    if (t2 === undefined) {
      throw new Error("row t2 missing");
    }
    fireEvent.click(t2);
    expect(set.mock.calls[0]?.[0]).toEqual({ ids: ["t2"], anchor: "t2", scope: "r" });
  });

  test("the Layers tab holds the screens and summarises a multi-selection above the tree", async () => {
    const set = mock((_: Selection) => undefined);
    dock(true, { ids: ["t1", "t2"], anchor: "t2", scope: "r" }, set, mock());
    fireEvent.click(await screen.findByRole("tab", { name: "Layers" }));
    await waitFor(() => expect(screen.getByText(/2 nodes selected/)).toBeTruthy());
    expect(screen.getByText("t1")).toBeTruthy();
    const home = (await screen.findAllByRole("treeitem")).find((r) => r.getAttribute("data-item-id") === "r");
    expect(home?.textContent).toContain("Home");
    expect(home?.textContent).toContain("Entry");
    fireEvent.click(screen.getByRole("button", { name: "Clear selection" }));
    expect(set.mock.calls[0]?.[0]).toEqual({ ids: [], anchor: null, scope: null });
  });

  test("the Layers filter keeps the matching rows and their screen", async () => {
    dock(true, emptySelection, mock(), mock());
    fireEvent.click(await screen.findByRole("tab", { name: "Layers" }));
    fireEvent.change(screen.getByLabelText("Filter layers"), { target: { value: "row" } });
    const ids = (await screen.findAllByRole("treeitem")).map((r) => r.getAttribute("data-item-id"));
    expect(ids).toEqual(["r", "row"]);
    fireEvent.change(screen.getByLabelText("Filter layers"), { target: { value: "nothing like it" } });
    expect(await screen.findByText("No layer matches the filter.")).toBeTruthy();
  });

  test("insert builds a valid node from the descriptor with a fresh UUIDv7", () => {
    const d = widget("Text");
    if (d === undefined) {
      throw new Error("no Text descriptor");
    }
    const a = buildNode(d);
    expect(a.id).toMatch(uuid7);
    expect(a.type).toBe("Text");
    expect(buildNode(d).id).not.toBe(a.id);
    const draft = { id: "r", type: "Column", children: [{ id: "x" }] };
    insertRecipe(a, { parent: "r", index: 0, slot: null })(draft);
    expect(draft.children[0]).toBe(a);
    expect(search(catalogue(), "text").some((x) => x.type === "Text")).toBe(true);
  });

  test("a new button, chip or list tile starts with a label; a wrapper starts empty", () => {
    const starter = {
      text: "Text",
      button: "Button",
      chip: "Chip",
      item: "List item",
      title: "Title",
      add: "Add",
      first: "First",
      second: "Second",
    };
    const button = buildNode(widget("ElevatedButton") as NonNullable<ReturnType<typeof widget>>, undefined, starter);
    expect(button.slots?.["child"]).toMatchObject({ type: "Text", props: { data: "Button" } });
    const chip = buildNode(widget("FilterChip") as NonNullable<ReturnType<typeof widget>>, undefined, starter);
    expect(chip.slots?.["label"]).toMatchObject({ type: "Text", props: { data: "Chip" } });
    const fab = buildNode(widget("FloatingActionButton") as NonNullable<ReturnType<typeof widget>>, undefined, starter);
    expect(Object.keys(fab.slots ?? {}).sort()).toEqual(["icon", "label"]);
    const icon = buildNode(widget("IconButton") as NonNullable<ReturnType<typeof widget>>, undefined, starter);
    expect(icon.slots?.["icon"]).toMatchObject({ type: "Icon", props: { icon: { name: "add" } } });
    const card = buildNode(widget("Card") as NonNullable<ReturnType<typeof widget>>, undefined, starter);
    expect(card.slots).toBeUndefined();
    const text = buildNode(widget("Text") as NonNullable<ReturnType<typeof widget>>, undefined, starter);
    expect(text.props?.["data"]).toBe("Text");
    // A required number starts where it shows something: an opacity of 1, an aspect ratio of 1.
    expect(buildNode(widget("Opacity") as NonNullable<ReturnType<typeof widget>>).props?.["opacity"]).toBe(1);
    expect(buildNode(widget("AspectRatio") as NonNullable<ReturnType<typeof widget>>).props?.["aspectRatio"]).toBe(1);
    // Without starter texts (a template, a paste), nothing is added.
    expect(buildNode(widget("ElevatedButton") as NonNullable<ReturnType<typeof widget>>).slots).toBeUndefined();
  });

  test("[WGT-002] a new grid starts with two columns: without a column count the device cannot lay it out", () => {
    const starter = {
      text: "Text",
      button: "Button",
      chip: "Chip",
      item: "List item",
      title: "Title",
      add: "Add",
      first: "First",
      second: "Second",
    };
    for (const type of ["GridView", "SliverGrid"]) {
      const grid = buildNode(widget(type) as NonNullable<ReturnType<typeof widget>>, undefined, starter);
      expect(grid.props?.["crossAxisCount"]).toBe(2);
    }
  });

  test("keyboard insert goes to the selection or its nearest container, through edit", async () => {
    const edit = mock<EditFn>();
    const place = insertionPoint(model, index, { ids: ["t1"], anchor: "t1", scope: "row" }, "r");
    expect(place).toEqual({ parent: "row", index: 1, slot: null });
    const set = mock();
    dock(true, { ids: ["row"], anchor: "row", scope: "r" }, set, edit);
    await screen.findByRole("group", { name: "Categories" });
    openSection("Content");
    fireEvent.click(await screen.findByRole("button", { name: "Insert Text" }));
    expect(edit).toHaveBeenCalledTimes(1);
    expect(edit.mock.calls[0]?.[0]).toBe("pg");
  });

  test("an inserted widget is selected once the edit reaches the index (PC-04)", async () => {
    const studio = createStudioI18n({ load: async () => loadSourceCatalogue(), pseudo: false });
    const draft = structuredClone(root);
    const edit = mock<EditFn>((_doc, recipe) => recipe(draft));
    let current: Selection = { ids: ["row"], anchor: "row", scope: "r" };
    const ui = (idx: ReturnType<typeof indexNodes>) => (
      <I18nProvider studio={studio}>
        <LeftDock
          screens={screens}
          entryPage="pg"
          index={idx}
          screenOf={new Map([...idx.parent.keys()].map((id) => [id, "pg"]))}
          selection={current}
          store={{ get: () => current, set: (s) => (current = s) }}
          edit={edit}
          canEdit
          surface={() => null}
          canvas={() => null}
        />
      </I18nProvider>
    );
    const view = render(ui(index));
    await screen.findByRole("group", { name: "Categories" });
    openSection("Content");
    fireEvent.click(await screen.findByRole("button", { name: "Insert Text" }));
    // Until the index holds the new node the selection stays; then it moves to the new node.
    expect(current.ids).toEqual(["row"]);
    const after = indexNodes([draft]);
    const added = [...after.parent.keys()].find((id) => !index.parent.has(id));
    view.rerender(ui(after));
    await waitFor(() => expect(current.ids).toEqual([added as string]));
  });

  test("drop target resolves with the S2.5 hit-test and indicator, and a drop inserts", () => {
    const boxes: Record<string, { l: number; t: number; r: number; b: number }> = {
      r: { l: 0, t: 0, r: 100, b: 200 },
      row: { l: 0, t: 0, r: 100, b: 40 },
      t1: { l: 0, t: 0, r: 50, b: 40 },
      t2: { l: 0, t: 100, r: 100, b: 140 },
    };
    const env = {
      index,
      edit: mock<EditFn>(),
      docOf: () => "pg",
      boxOf: (id: string) => boxes[id],
      typeOf: (id: string) => index.type.get(id),
    };
    expect(dropTarget(env, 80, 20, "Text")).toMatchObject({ ok: true, target: { parent: "row", index: 1 } });
    expect(dropTarget(env, 50, 180, "Text")).toMatchObject({ ok: true, target: { parent: "r" } });
    const edit = mock<EditFn>();
    const surface = {
      viewport: { x: 0, y: 0, zoom: 1 },
      boundsOf: (item: string) => boxes[item.split("/")[1] ?? ""],
      setIndicator: mock(),
    };
    const canvas = { getBoundingClientRect: () => ({ left: 0, top: 0 }) };
    const h = insertDropHandlers({
      surface: () => surface as never,
      canvas: () => canvas as never,
      index,
      model,
      edit,
      screenOf,
      canEdit: true,
      descriptors: catalogue(),
    });
    const ev = {
      clientX: 80,
      clientY: 20,
      preventDefault: mock(),
      dataTransfer: { types: ["application/x-plux-widget"], getData: () => "Text" },
    };
    h.onDragOver(ev as never);
    expect(surface.setIndicator).toHaveBeenCalled();
    h.onDrop(ev as never);
    expect(edit).toHaveBeenCalledTimes(1);
    // [AST-002] An image dragged from the Assets tab lands as an Image of that asset.
    const image = {
      ...ev,
      dataTransfer: {
        types: ["application/x-plux-asset"],
        getData: (t: string) => (t === "application/x-plux-asset" ? "logo" : ""),
      },
    };
    h.onDrop(image as never);
    expect(edit).toHaveBeenCalledTimes(2);
    const root = {
      id: "r",
      type: "Column",
      children: [{ id: "row", type: "Row", children: [{ id: "t1" }, { id: "t2" }] }],
    };
    const recipe = edit.mock.calls[1]?.[1] as ((d: unknown) => void) | undefined;
    recipe?.(root);
    expect(JSON.stringify(root)).toContain('"source":{"asset":{"$asset":"logo"}}');
  });

  test("layer reorder uses reparent indices after removal", () => {
    expect(layerDrop(model, index, "t2", "t1", "before")).toEqual({ parent: "row", index: 0 });
    expect(layerDrop(model, index, "t1", "t2", "after")).toEqual({ parent: "r", index: 2 });
  });

  test("a palette click fills the slot whose row was clicked in Layers, until another layer is chosen", async () => {
    const bar: Node = { id: "bar", type: "AppBar", slots: { title: { id: "t", type: "Text" } } } as unknown as Node;
    const edit = mock((_: string, recipe: (draft: unknown) => void) => {
      const draft = structuredClone(bar);
      recipe(draft);
      slots.push(Object.keys(draft.slots ?? {}).filter((k) => k !== "title"));
    });
    const slots: string[][] = [];
    dock(true, emptySelection, mock(), edit as unknown as EditFn, bar);
    const layer = async (id: string) => {
      fireEvent.click(await screen.findByRole("tab", { name: "Layers" }));
      const rows = await screen.findAllByRole("treeitem");
      fireEvent.click(rows.find((r) => r.getAttribute("data-item-id")?.endsWith(id) === true) as HTMLElement);
    };
    const insertText = async () => {
      fireEvent.click(await screen.findByRole("tab", { name: "Insert" }));
      fireEvent.change(await screen.findByPlaceholderText("Search widgets"), { target: { value: "Text" } });
      fireEvent.click((await screen.findAllByLabelText("Insert Text"))[0] as HTMLElement);
    };
    await layer(":actions");
    await insertText();
    await layer("bar");
    await insertText();
    expect(slots).toEqual([["actions"], ["leading"]]);
  });

  test("a palette click with a full slot chosen says so and fills no other slot (E-A-w2-14) [STU-061]", async () => {
    const bar: Node = { id: "bar", type: "AppBar", slots: { title: { id: "t", type: "Text" } } } as unknown as Node;
    const edit = mock<EditFn>();
    dock(true, emptySelection, mock(), edit, bar);
    fireEvent.click(await screen.findByRole("tab", { name: "Layers" }));
    const rows = await screen.findAllByRole("treeitem");
    fireEvent.click(rows.find((r) => r.getAttribute("data-item-id")?.endsWith(":title") === true) as HTMLElement);
    fireEvent.click(await screen.findByRole("tab", { name: "Insert" }));
    fireEvent.change(await screen.findByPlaceholderText("Search widgets"), { target: { value: "Text" } });
    fireEvent.click((await screen.findAllByLabelText("Insert Text"))[0] as HTMLElement);
    expect(await screen.findByText(/› title is full/)).toBeDefined();
    expect(edit).not.toHaveBeenCalled();
  });

  test("read-only: Insert is disabled and no write reaches edit", async () => {
    const edit = mock<EditFn>();
    dock(false, emptySelection, mock(), edit);
    await screen.findByRole("group", { name: "Categories" });
    openSection("Content");
    const button = await screen.findByRole("button", { name: "Insert Text" });
    expect(button.hasAttribute("disabled") || button.getAttribute("aria-disabled") === "true").toBe(true);
    fireEvent.click(button);
    const d = widget("Text");
    if (d === undefined) {
      throw new Error("no Text descriptor");
    }
    expect(insertWidget(d, { parent: "r", index: 0, slot: null }, edit, () => "pg", false)).toBeNull();
    expect(moveLayer(model, index, "t2", "t1", "before", edit, () => "pg", false)).toBe(false);
    expect(edit).not.toHaveBeenCalled();
  });
});
