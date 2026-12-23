// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { afterEach, describe, expect, test } from "bun:test";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { cases as buttonCases } from "./button.cases.tsx";
import { Button } from "./button.tsx";
import { allCases } from "./cases.ts";
import { cases as dialogCases } from "./dialog.cases.tsx";
import { cases as fieldCases } from "./field.cases.tsx";
import { FileDrop } from "./file-drop.tsx";
import { cases as iconCases } from "./icon.cases.tsx";
import { Icon } from "./icon.tsx";
import { iconMirrors, mirroredIcons } from "./icon-mirrors.ts";
import { iconNames, icons } from "./icons.ts";
import { type LayerNode, LayerTree, layerFolders, layerMatches, layerStep } from "./layer-tree.tsx";
import { cases as menuCases } from "./menu.cases.tsx";
import { Menu } from "./menu.tsx";
import { cases as popoverCases } from "./popover.cases.tsx";
import { cases as selectCases } from "./select.cases.tsx";
import { cases as tabsCases } from "./tabs.cases.tsx";
import { cases as toastCases } from "./toast.cases.tsx";
import { cases as tooltipCases } from "./tooltip.cases.tsx";
import { Tooltip, tooltipDelayMs } from "./tooltip.tsx";
import { TypeTag } from "./type-tag.tsx";

afterEach(cleanup);

describe("[STU-010] Icon component and set", () => {
  test("every icon name resolves to a lucide icon", () => {
    for (const name of iconNames) {
      expect(icons[name]).toBeDefined();
    }
  });

  test("the mirror list only names icons of the set", () => {
    for (const name of mirroredIcons) {
      expect(iconNames).toContain(name);
    }
    expect(iconMirrors("arrow-left")).toBe(true);
    expect(iconMirrors("play")).toBe(false);
  });

  test("decorative icons are aria-hidden, labelled icons are images", () => {
    const { container } = render(
      <>
        <Icon name="gear" />
        <Icon name="info" label="Details" />
      </>,
    );
    const svgs = container.querySelectorAll("svg");
    expect(svgs[0]?.getAttribute("aria-hidden")).toBe("true");
    expect(screen.getByRole("img", { name: "Details" })).toBeTruthy();
  });

  test("direction-carrying icons mirror under RTL, others never", () => {
    const { container } = render(
      <>
        <Icon name="arrow-left" />
        <Icon name="play" />
      </>,
    );
    const [back, play] = Array.from(container.querySelectorAll("svg"));
    expect(back?.getAttribute("class")).toContain("rtl:-scale-x-100");
    expect(back?.getAttribute("data-mirrors")).toBe("true");
    expect(play?.getAttribute("class")).not.toContain("rtl:");
  });

  test("icon cases render", () => {
    for (const c of iconCases) {
      const { container } = render(c.element);
      expect(container.querySelector("svg")).toBeTruthy();
      cleanup();
    }
  });
});

describe("[STU-011] accessible components", () => {
  test("every catalogue case renders", () => {
    for (const [name, list] of Object.entries(allCases)) {
      expect(list.length, name).toBeGreaterThan(0);
      for (const c of list) {
        render(c.element);
        cleanup();
      }
    }
  });

  test("Button: roles, loading and disabled stay focusable", () => {
    render(buttonCases.map((c) => <div key={c.name}>{c.element}</div>));
    const loading = screen.getByRole("button", { name: /Saving/ });
    expect(loading.getAttribute("aria-busy")).toBe("true");
    expect(loading.getAttribute("aria-disabled")).toBe("true");
    const close = screen.getByRole("button", { name: "Close" });
    expect(close.getAttribute("aria-busy")).toBeNull();
  });

  test("Button: a disabled button stays focusable and looks disabled", () => {
    render(
      <Button disabled className="extra">
        Approve
      </Button>,
    );
    const b = screen.getByRole("button", { name: "Approve" });
    // Base UI keeps it focusable with aria-disabled, so the dimmed look must key on that, not on :disabled.
    expect(b.getAttribute("aria-disabled")).toBe("true");
    expect(b.hasAttribute("disabled")).toBe(false);
    expect(b.className).toContain("aria-disabled:opacity-50");
    expect(b.className).toContain("extra");
  });

  test("Button: variant is exposed and click works", () => {
    let clicks = 0;
    render(
      <Button variant="danger" onClick={() => clicks++}>
        Go
      </Button>,
    );
    const b = screen.getByRole("button", { name: "Go" });
    b.click();
    expect(clicks).toBe(1);
    expect(b.getAttribute("data-variant")).toBe("danger");
  });

  test("Field: label names the control, error is linked and marks it invalid", () => {
    render(fieldCases.map((c) => <div key={c.name}>{c.element}</div>));
    const inputs = screen.getAllByRole("textbox", { name: "Name" });
    expect(inputs.length).toBeGreaterThan(0);
    const invalid = inputs.find((i) => i.getAttribute("aria-invalid") === "true");
    expect(invalid).toBeTruthy();
    expect(screen.getByText("A name is required.")).toBeTruthy();
    expect(screen.getByRole("textbox", { name: "Details" }).tagName).toBe("TEXTAREA");
  });

  test("Select: trigger is a combobox with a name", () => {
    render(selectCases[0]?.element ?? <div />);
    const trigger = screen.getByRole("combobox", { name: "Choose a language" });
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
  });

  test("Dialog: open dialog has a name and a close control; alert dialog has its role", () => {
    render(dialogCases[1]?.element ?? <div />);
    expect(screen.getByRole("dialog", { name: "Details" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Close" })).toBeTruthy();
    cleanup();
    render(dialogCases[3]?.element ?? <div />);
    expect(screen.getByRole("alertdialog", { name: "Delete this page?" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
  });

  test("Popover: trigger announces its popup", () => {
    render(popoverCases[0]?.element ?? <div />);
    const t = screen.getByRole("button", { name: "Details" });
    expect(t.getAttribute("aria-expanded")).toBe("false");
  });

  test("Menu: open menu exposes menuitems, the disabled one is marked", () => {
    render(menuCases[1]?.element ?? <div />);
    expect(screen.getByRole("menu")).toBeTruthy();
    expect(screen.getAllByRole("menuitem").length).toBe(3);
    expect(screen.getByRole("menuitem", { name: "Duplicate" }).getAttribute("aria-disabled")).toBe("true");
  });

  test("Menu: an item's icon is drawn before its label and leaves its name to the label", () => {
    render(
      <Menu
        open
        trigger={<button type="button">More</button>}
        entries={[{ kind: "item", id: "copy", label: "Duplicate", icon: "copy", onSelect: () => {} }]}
      />,
    );
    const item = screen.getByRole("menuitem", { name: "Duplicate" });
    expect(item.querySelector("[data-icon-name='copy']")?.getAttribute("aria-hidden")).toBe("true");
  });

  test("Tabs: tablist, selected tab and panel", () => {
    render(tabsCases[1]?.element ?? <div />);
    expect(screen.getByRole("tablist")).toBeTruthy();
    expect(screen.getByRole("tab", { name: "Actions" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByRole("tab", { name: "Pages" }).getAttribute("aria-selected")).toBe("false");
    expect(screen.getByRole("tabpanel")).toBeTruthy();
  });

  test("Tooltip: the trigger renders as the child element; behaviour is covered by Playwright", () => {
    expect(tooltipDelayMs).toBe(400);
    expect(tooltipCases.length).toBe(1);
    render(
      <Tooltip content="Add a page">
        <button type="button">Add</button>
      </Tooltip>,
    );
    expect(screen.getByRole("button", { name: "Add" })).toBeTruthy();
  });

  test("Toast: the region and triggers render", () => {
    render(toastCases[0]?.element ?? <div />);
    expect(screen.getByRole("button", { name: "Save" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Delete" })).toBeTruthy();
  });

  test("FileDrop: the input is named, a change and a drop hand over the files, one unless multiple", () => {
    const got: string[][] = [];
    render(<FileDrop label="Archive file" hint=".plux" onFiles={(f) => got.push(f.map((x) => x.name))} />);
    const input = screen.getByLabelText("Archive file");
    fireEvent.change(input, { target: { files: [new File(["a"], "a.plux")] } });
    const zone = input.closest("[data-slot='file-drop']");
    if (zone === null) {
      throw new Error("no zone");
    }
    const files = [new File(["b"], "b.plux"), new File(["c"], "c.plux")];
    fireEvent.drop(zone, { dataTransfer: { files, types: ["Files"] } });
    expect(got).toEqual([["a.plux"], ["b.plux"]]);
  });
});

describe("[STU-061] layer tree", () => {
  const nodes: Record<string, LayerNode> = {
    root: { id: "root", name: "", type: "", children: ["s1"] },
    s1: { id: "s1", name: "Home", type: "Scaffold", badge: "Entry", children: ["col"] },
    col: { id: "col", name: "Column", type: "Column", children: ["t1", "b1"] },
    t1: { id: "t1", name: "Text", type: "Text", preview: "Hello" },
    b1: { id: "b1", name: "Button", type: "Button", preview: "Pay" },
  };

  test("a filter keeps the matches and their ancestors; folders are the rows with children", () => {
    expect([...(layerMatches(nodes, "root", "pay") ?? [])].sort()).toEqual(["b1", "col", "s1"]);
    expect(layerMatches(nodes, "root", " ")).toBeNull();
    expect(layerFolders(nodes, "root").sort()).toEqual(["col", "s1"]);
  });

  test("rows show name, preview and mark; the caret folds without selecting, the row selects", () => {
    const picked: string[] = [];
    let open: readonly string[] = ["s1", "col"];
    const view = (o: readonly string[]) => (
      <LayerTree
        nodes={nodes}
        rootId="root"
        label="Layers"
        selected={["t1"]}
        onSelect={(id) => picked.push(id)}
        expanded={o}
        onExpandedChange={(next) => (open = next)}
      />
    );
    const { rerender } = render(view(open));
    expect(screen.getByText("Hello")).toBeTruthy();
    expect(screen.getByText("Entry")).toBeTruthy();
    const row = (id: string) => document.querySelector(`[data-item-id="${id}"]`);
    expect(row("t1")?.getAttribute("aria-selected")).toBe("true");
    const caret = row("col")?.querySelector("[data-caret]");
    if (caret === null || caret === undefined) {
      throw new Error("no caret");
    }
    fireEvent.click(caret);
    expect(open).toEqual(["s1"]);
    expect(picked).toEqual([]);
    rerender(view(open));
    expect(row("t1")).toBeNull();
    fireEvent.click(row("col") as Element);
    expect(picked).toEqual(["col"]);
  });

  test("[STU-061] the arrow keys act on the row last chosen, not the one the tree first had in focus (#218)", () => {
    let open: readonly string[] = ["s1"];
    const view = (o: readonly string[]) => (
      <LayerTree
        nodes={nodes}
        rootId="root"
        label="Layers"
        selected={[]}
        onSelect={() => undefined}
        expanded={o}
        onExpandedChange={(next) => (open = next)}
      />
    );
    const { rerender } = render(view(open));
    const row = (id: string) => document.querySelector(`[data-item-id="${id}"]`) as HTMLElement;
    fireEvent.click(row("col"));
    fireEvent.keyDown(row("col"), { key: "ArrowRight", code: "ArrowRight" });
    expect(open).toEqual(["s1", "col"]);
    rerender(view(open));
    expect(row("t1")).not.toBeNull();
  });

  test("[STU-061] a deep tree narrows its indent instead of running off the side (#218)", () => {
    expect(layerStep(0)).toBe("20px");
    expect(layerStep(12)).toBe("clamp(4px, calc(45cqi / 12), 20px)");
    const deep: Record<string, LayerNode> = { root: { id: "root", name: "", type: "", children: ["n0"] } };
    for (let i = 0; i < 13; i++) {
      deep[`n${i}`] = { id: `n${i}`, name: `Node ${i}`, type: "Column", children: i < 12 ? [`n${i + 1}`] : [] };
    }
    const open = Array.from({ length: 12 }, (_, i) => `n${i}`);
    render(
      <LayerTree
        nodes={deep}
        rootId="root"
        label="Layers"
        selected={["n12"]}
        onSelect={() => undefined}
        expanded={open}
      />,
    );
    const tree = document.querySelector("[role='tree']") as HTMLElement;
    // One indent for every row, from the deepest row open; each row has a guide per ancestor.
    expect(tree.style.getPropertyValue("--layer-step")).toBe(layerStep(12));
    const guides = (id: string) => document.querySelector(`[data-item-id="${id}"] [data-guides]`)?.children.length ?? 0;
    expect(guides("n0")).toBe(0);
    expect(guides("n12")).toBe(12);
  });

  test("[STU-061] a tree of thousands of open rows draws only the rows in view, small trees every row (#218)", () => {
    const wide: Record<string, LayerNode> = { root: { id: "root", name: "", type: "", children: ["s"] } };
    const kids = Array.from({ length: 3000 }, (_, i) => `t${i}`);
    wide["s"] = { id: "s", name: "Home", type: "Scaffold", children: kids };
    for (const k of kids) {
      wide[k] = { id: k, name: k, type: "Text" };
    }
    // The test document has no layout: the pane is given 400 pixels and each row 28.
    const proto = HTMLElement.prototype;
    const saved = ["clientHeight", "offsetHeight"].map((k) => [k, Object.getOwnPropertyDescriptor(proto, k)] as const);
    Object.defineProperty(proto, "clientHeight", {
      configurable: true,
      get(this: HTMLElement) {
        return this.dataset["pane"] === undefined ? 0 : 400;
      },
    });
    Object.defineProperty(proto, "offsetHeight", {
      configurable: true,
      get(this: HTMLElement) {
        return this.getAttribute("role") === "treeitem" ? 28 : 0;
      },
    });
    try {
      render(
        <div data-pane="" style={{ overflowY: "auto", height: "400px" }}>
          <LayerTree
            nodes={wide}
            rootId="root"
            label="Layers"
            selected={[]}
            onSelect={() => undefined}
            expanded={["s"]}
          />
        </div>,
      );
      const drawn = document.querySelectorAll("[role='treeitem']");
      expect(drawn.length).toBeGreaterThan(10);
      expect(drawn.length).toBeLessThan(100);
      // Each drawn row still tells assistive technology where it stands in the whole list.
      expect(drawn[1]?.getAttribute("aria-setsize")).toBe("3000");
      cleanup();
      render(
        <div data-pane="" style={{ overflowY: "auto", height: "400px" }}>
          <LayerTree
            nodes={nodes}
            rootId="root"
            label="Layers"
            selected={[]}
            onSelect={() => undefined}
            expanded={["s1", "col"]}
          />
        </div>,
      );
      expect(document.querySelectorAll("[role='treeitem']").length).toBe(4);
    } finally {
      for (const [k, d] of saved) {
        if (d === undefined) {
          delete (proto as unknown as Record<string, unknown>)[k];
        } else {
          Object.defineProperty(proto, k, d);
        }
      }
    }
  });

  test("[STU-061] a row deleted or added with the same rows open is dropped or shown, never read when gone", () => {
    const open: readonly string[] = ["s1", "col"];
    const view = (n: Record<string, LayerNode>, selected: readonly string[]) => (
      <LayerTree
        nodes={n}
        rootId="root"
        label="Layers"
        selected={selected}
        onSelect={() => undefined}
        expanded={open}
      />
    );
    const { rerender } = render(view(nodes, ["b1"]));
    const row = (id: string) => document.querySelector(`[data-item-id="${id}"]`);
    expect(row("b1") === null).toBe(false);
    // The selected button is deleted: its row goes, and nothing reads it ("sync dataLoader returned undefined").
    const { b1: _gone, ...rest } = nodes;
    const without = { ...rest, col: { ...nodes["col"], children: ["t1"] } } as Record<string, LayerNode>;
    rerender(view(without, []));
    expect(row("b1") === null).toBe(true);
    expect(row("t1") === null).toBe(false);
    // A widget inserted shows at once, with the same rows open.
    const added = {
      ...without,
      col: { ...nodes["col"], children: ["t1", "t2"] },
      t2: { id: "t2", name: "Text", type: "Text", preview: "New" },
    } as Record<string, LayerNode>;
    rerender(view(added, []));
    expect(screen.getByText("New")).toBeTruthy();
  });

  test("a filter shows only the matching rows with their ancestors", () => {
    render(
      <LayerTree nodes={nodes} rootId="root" label="Layers" selected={[]} onSelect={() => undefined} filter="hello" />,
    );
    expect(screen.getByText("Hello")).toBeTruthy();
    expect(screen.queryByText("Pay")).toBeNull();
  });

  test("a row renames on F2, and its eye and lock toggle through the caller", () => {
    const calls: string[] = [];
    const actions = {
      labels: {
        name: "Layer name",
        hide: "Hide",
        show: "Show",
        lock: "Lock",
        unlock: "Unlock",
        hidden: "hidden",
        locked: "locked",
      },
      onRename: (id: string, name: string) => calls.push(`rename ${id} ${name}`),
      onHidden: (id: string, on: boolean) => calls.push(`hidden ${id} ${on}`),
      onLocked: (id: string, on: boolean) => calls.push(`locked ${id} ${on}`),
    };
    const lockedNodes = { ...nodes, t1: { ...nodes["t1"], locked: true } as LayerNode };
    render(
      <LayerTree
        nodes={lockedNodes}
        rootId="root"
        label="Layers"
        selected={[]}
        onSelect={() => undefined}
        expanded={["s1", "col"]}
        actions={actions}
      />,
    );
    const row = document.querySelector('[data-item-id="t1"]') as HTMLElement;
    expect(row.textContent).toContain("locked");
    fireEvent.click(row.querySelector('[data-act="hide"]') as Element);
    fireEvent.click(row.querySelector('[data-act="lock"]') as Element);
    fireEvent.keyDown(row, { key: "h", ctrlKey: true, shiftKey: true });
    fireEvent.keyDown(row, { key: "F2" });
    const field = screen.getByLabelText("Layer name");
    fireEvent.change(field, { target: { value: "Greeting" } });
    fireEvent.keyDown(field, { key: "Enter" });
    expect(calls).toEqual(["hidden t1 true", "locked t1 false", "hidden t1 true", "rename t1 Greeting"]);
  });

  test("a type tag shows its whole word: a problem's code, a data source's kind (U10)", () => {
    render(<TypeTag>PLX-1170</TypeTag>);
    const tag = screen.getByText("PLX-1170");
    expect(tag.classList.contains("truncate")).toBe(false);
    expect(tag.classList.contains("min-w-6")).toBe(true);
  });
});
