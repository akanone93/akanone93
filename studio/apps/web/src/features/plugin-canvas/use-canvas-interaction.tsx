// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { overflowId, type ScreenStyle } from "@plux/canvas";
import { widget } from "@plux/schema";
import { type ReactNode, type RefObject, useCallback, useMemo, useRef, useState } from "react";
import { type Command, useScopedCommands } from "../../lib/commands/index.ts";
import { useKeptList } from "../../lib/steady.ts";
import { useCanvasKeys } from "../app-canvas/use-canvas-keys.ts";
import { metaOf } from "../panels/studio-meta.ts";
import type { NodeProblem } from "../problems/problem-nodes.ts";
import type { BindingMark } from "./binding-marks.ts";
import { CanvasMenu, type MenuAt } from "./canvas-menu.tsx";
import { removeRecipe } from "./clipboard/use-clipboard.tsx";
import type { A11yMarks, InstancesOverlay, ProposalOverlay } from "./interaction-overlay.tsx";
import { InteractionOverlay, type OverlayNodes } from "./interaction-overlay.tsx";
import type { L10nOverlay } from "./l10n-marks.ts";
import type { pluginCanvasMessages } from "./plugin-canvas.messages.ts";
import type { Node } from "./plugin-model.ts";
import type { Point } from "./positions.ts";
import type { HandlerStep } from "./quick-actions.ts";
import type { SizesOverlay } from "./responsive.ts";
import { type PlacedScreen, screenDocuments } from "./scene.ts";
import type { CostsOverlay } from "./screen-costs.ts";
import { type HeaderAction, type HeaderPointer, type HeaderScreen, ScreenHeaders } from "./screen-header.tsx";
import type { ScreenRequest } from "./screens-controller.tsx";
import type { EditFn } from "./select/edits.ts";
import { findNode } from "./select/edits.ts";
import type { Box } from "./select/geometry.ts";
import type { OverlayStore } from "./select/overlay-store.ts";
import * as sel from "./select/selection.ts";
import type { SelectionStore } from "./select/store.ts";
import { childNodes, type NodeIndex } from "./select/tree.ts";
import { boxItemOf, type PointerTool, type TargetPlaces, useCanvasPointer } from "./select/use-canvas-pointer.ts";
import type { CanvasSurface } from "./surface.ts";
import type { ScreenPositions } from "./use-screen-positions.ts";

type Messages = ReturnType<typeof pluginCanvasMessages>;

export interface InteractionInput {
  readonly surface: () => CanvasSurface | null;
  readonly canvas: RefObject<HTMLCanvasElement | null>;
  readonly store: SelectionStore;
  readonly selection: sel.Selection;
  readonly index: NodeIndex;
  readonly screenOf: ReadonlyMap<string, string>;
  readonly edit: EditFn;
  readonly canEdit: boolean;
  readonly locked: ReadonlySet<string>;
  /** The screens as placed, and as the canvas shows them (the preview's documents and style). */
  readonly screens: readonly PlacedScreen[];
  readonly shown: readonly PlacedScreen[];
  readonly styled: ScreenStyle;
  /** The plugin's entry screen, marked Entry on its header (PC-11, MR-2). */
  readonly entry?: string | undefined;
  /** A screen's header asks for its page settings or the device matrix, once it has selected the screen (MR-2). */
  readonly onScreenView?: (view: "matrix") => void;
  readonly positions: ScreenPositions;
  /** The boxes of the screens and routes the plugin links to, which can be dragged (#228). */
  readonly targets?: TargetPlaces | undefined;
  readonly onPick: (hits: readonly string[]) => boolean;
  /** The view moved: the URL and the ghosts follow it. */
  readonly onView: () => void;
  readonly fit: () => void;
  readonly zoomBy: (factor: number) => void;
  readonly resetZoom: () => void;
  readonly requestScreen: (kind: ScreenRequest["kind"], screen: string, title?: string) => void;
  readonly messages: Messages;
  /** The overlay's state: the page makes it, so its surface can route the indicator to it (`indicatorToOverlay`). */
  readonly overlay: OverlayStore;
  /** With the Interact tool, a click on the screens (PC-15). */
  readonly onInteract?: (world: Point, hits: readonly string[]) => void;
  /** What is under the resting pointer, topmost first; true when an arrow took it and expanded (STU-044). */
  readonly onHover?: (hits: readonly string[]) => boolean;
  /** The screens shown at a dragged place: their arrows re-route live, before the drop saves it (STU-045). */
  readonly onScreensMoved?: (moved: ReadonlyMap<string, Point>) => void;
  /** The problems pinned to each widget, drawn as dots (PC-16). */
  readonly problems?: ReadonlyMap<string, readonly NodeProblem[]>;
  /** The bound props of each widget, drawn as badges (PC-23). */
  readonly bindings?: ReadonlyMap<string, readonly BindingMark[]>;
  /** The steps each widget's events run, drawn as badges (PC-27). */
  readonly events?: ReadonlyMap<string, readonly HandlerStep[]>;
  /** The widgets of other screens that share a widget's hero tag (PC-29). */
  readonly heroes?: (id: string) => readonly string[];
  /** The Accessibility view's marks, when it is on (PC-31). */
  readonly a11y?: A11yMarks | undefined;
  /** The Localisation view's marks, when it is on (PC-32). */
  readonly l10n?: L10nOverlay | undefined;
  /** The widgets an AI proposal changes (AI-005). */
  readonly proposal?: ProposalOverlay | undefined;
  /** The Rows, Columns and other flexes cut at their box's edge, by node (build log row 423). */
  readonly cuts?: OverlayNodes["cuts"] | undefined;
  /** The Size classes view's marks, when it is on (PC-33). */
  readonly sizes?: SizesOverlay | undefined;
  /** What each screen costs (PC-34). */
  readonly costs?: CostsOverlay | undefined;
  /** The component instances (PC-37). */
  readonly instances?: InstancesOverlay | undefined;
  /** Every widget's event, binding and component badges, not only the hovered and selected one's (#216). */
  readonly allBadges?: boolean | undefined;
  /** A double-click that reaches a text edits it in place (PC-17). */
  readonly onEditText?: (id: string) => void;
  /** A resized width or height snapped to a dimension token near it (PC-18). */
  readonly snapSize?: (value: number) => number;
  /** The tool, when the page holds it. */
  readonly tool?: PointerTool;
  readonly setTool?: (tool: PointerTool) => void;
}

/** Widgets whose space around their child is padding; an `Align` or a `Center` has free space instead (PC-16). */
const PADDED: ReadonlySet<string> = new Set([
  "Padding",
  "AnimatedPadding",
  "SafeArea",
  "Container",
  "AnimatedContainer",
  "Card",
  "SingleChildScrollView",
  "ListView",
  "GridView",
]);

/**
 * Whether node `id` of screen `screen` repeats an item template (PC-24): the canvas draws its items there, so the space
 * around its first item is not padding.
 */
function repeats(screens: readonly PlacedScreen[], screen: string | undefined, id: string): boolean {
  const root = screens.find((s) => s.id === screen)?.root;
  const node =
    root === undefined ? undefined : (findNode(root, id)?.node as { slots?: Record<string, unknown> } | undefined);
  return node?.slots?.["item"] !== undefined;
}

/** The layer names of every node of `roots`, by id; nodes without one are left out. */
function layerNames(roots: readonly (Node | undefined)[]): ReadonlyMap<string, string> {
  const out = new Map<string, string>();
  const visit = (n: Node) => {
    const name = metaOf(n).name;
    if (name !== undefined) {
      out.set(n.id, name);
    }
    for (const k of childNodes(n)) {
      visit(k);
    }
  };
  for (const r of roots) {
    if (r !== undefined) {
      visit(r);
    }
  }
  return out;
}

/** A node's type can be resized on the canvas: its descriptor has `width` and `height`. */
function sizedType(type: string | undefined): boolean {
  const names = type === undefined ? [] : (widget(type)?.props.map((p) => p.name) ?? []);
  return names.includes("width") && names.includes("height");
}

/**
 * The world box of node `id`: its own item's, or — for a node that lays out no box of its own, a parent-data wrapper
 * such as `Positioned`, `Expanded` or `Flexible` — the box around its children's. Undefined while nothing is laid out.
 */
export function nodeBox(
  id: string,
  index: NodeIndex,
  own: (id: string) => Box | undefined,
  depth = 0,
): Box | undefined {
  const box = own(id);
  if (box !== undefined || depth > 8) {
    return box;
  }
  return unionOf((index.children.get(id) ?? []).flatMap((k) => nodeBox(k, index, own, depth + 1) ?? []));
}

/** The smallest box around `boxes`, or undefined for none. */
function unionOf(boxes: readonly Box[]): Box | undefined {
  if (boxes.length === 0) {
    return undefined;
  }
  return {
    l: Math.min(...boxes.map((b) => b.l)),
    t: Math.min(...boxes.map((b) => b.t)),
    r: Math.max(...boxes.map((b) => b.r)),
    b: Math.max(...boxes.map((b) => b.b)),
  };
}

/** Shows the screens at their dragged places while a drag runs: one layout in flight, the latest place waiting. */
function useScreenPreview(input: InteractionInput, overlay: OverlayStore) {
  const latest = useRef(input);
  latest.current = input;
  const state = useRef<{ busy: boolean; next: ReadonlyMap<string, Point> | null }>({ busy: false, next: null });
  return useCallback(
    (moved: ReadonlyMap<string, Point>) => {
      const s = state.current;
      s.next = moved;
      const send = () => {
        const surface = latest.current.surface();
        const at = s.next;
        s.next = null;
        if (surface === null || at === null) {
          s.busy = false;
          return;
        }
        s.busy = true;
        latest.current.onScreensMoved?.(at);
        const placed = latest.current.shown.map((x) => {
          const p = at.get(x.id);
          return p === undefined ? x : { ...x, at: p };
        });
        void surface.layoutScreens(screenDocuments(placed), latest.current.styled).then(() => {
          overlay.viewChanged();
          send();
        });
      };
      if (!s.busy) {
        send();
      }
    },
    [overlay],
  );
}

/**
 * The screens' header bars (MR-2): each grips its screen through the canvas's own pointer handlers, renames it in place
 * and runs its actions, selecting the screen first so the inspector and the screen commands follow it.
 */
function useScreenHeaders(
  input: InteractionInput,
  pointer: ReturnType<typeof useCanvasPointer>,
  zoomToSelection: () => void,
  boxOf: (id: string) => Box | undefined,
): ReactNode {
  const { screens, store, selection, requestScreen, onScreenView, entry } = input;
  const listed = useMemo<readonly HeaderScreen[]>(
    () =>
      screens.flatMap((s) =>
        s.root === undefined
          ? []
          : [
              {
                id: s.id,
                root: s.root.id,
                title: s.title,
                route: s.route,
                kind: s.kind ?? "screen",
                entry: s.id === entry,
              },
            ],
      ),
    [screens, entry],
  );
  // A header shows none of what an edit inside its screen changes.
  const headers = useKeptList(listed);
  const select = useCallback(
    (h: HeaderScreen) => {
      const now = store.get();
      if (now.ids.length !== 1 || now.ids[0] !== h.root) {
        store.set({ ids: [h.root], anchor: h.root, scope: null });
      }
    },
    [store],
  );
  const act = useCallback(
    (action: HeaderAction, h: HeaderScreen) => {
      select(h);
      if (action === "zoom") {
        zoomToSelection();
      } else if (action === "matrix") {
        onScreenView?.(action);
      } else {
        requestScreen(action, h.id);
      }
    },
    [select, zoomToSelection, onScreenView, requestScreen],
  );
  const rename = useCallback(
    (h: HeaderScreen, title: string) => {
      select(h);
      requestScreen("rename", h.id, title);
    },
    [select, requestScreen],
  );
  const headerPointer = useMemo<HeaderPointer>(
    () => ({
      down: pointer.onPointerDown,
      move: pointer.onPointerMove,
      up: pointer.onPointerUp,
      cancel: pointer.onPointerCancel,
      lost: pointer.onLostPointerCapture,
      menu: pointer.onContextMenu,
    }),
    [pointer],
  );
  const selected = useMemo(() => new Set(selection.ids), [selection.ids]);
  return (
    <ScreenHeaders
      screens={headers}
      store={input.overlay}
      surface={input.surface}
      boxOf={boxOf}
      selected={selected}
      canEdit={input.canEdit}
      pointer={headerPointer}
      onSelect={select}
      onAction={act}
      onRename={rename}
    />
  );
}

/** Delete: the selected widgets are removed as one undo step and their parent selected; a selected screen asks first. */
function useDeleteCommand(input: InteractionInput): () => void {
  const { store, index, screenOf, edit, canEdit, requestScreen, messages: m } = input;
  const remove = useCallback(() => {
    const ids = store.get().ids;
    const root = ids.find((id) => (index.depth.get(id) ?? 1) === 0);
    if (root !== undefined) {
      const screen = screenOf.get(root);
      if (screen !== undefined) {
        requestScreen("delete", screen);
      }
      return;
    }
    const group = `delete-${ids.join(",")}`;
    for (const id of ids) {
      const doc = screenOf.get(id);
      if (doc !== undefined && !input.locked.has(id)) {
        edit(doc, removeRecipe(id), { group });
      }
    }
    store.set(sel.toParent(index, store.get()));
  }, [store, index, screenOf, edit, requestScreen, input.locked]);
  const commands = useMemo<readonly Command[]>(
    () => [
      {
        id: "edit.delete",
        title: m.deleteSelection,
        group: "edit",
        shortcut: "delete",
        permission: "plugin.edit",
        ...(canEdit ? {} : { disabledReason: "read-only" }),
        run: remove,
      },
    ],
    [m.deleteSelection, canEdit, remove],
  );
  useScopedCommands("plugin-delete", commands);
  return remove;
}

/**
 * The plugin canvas's interaction (STU-050, STU-061, STU-067): the pointer and its tools, the overlay that shows the
 * selection, hover, marquee, indicator and drops, the screens' drag with its live preview and saved places, the context
 * menu, the tool and view keys (V, H, Space, +, −, Shift+1, Shift+2, Ctrl+0) and Delete. The page renders `element`
 * over its canvas and spreads `handlers` on it.
 */
/** The badges and the views' marks the overlay draws, each only when the canvas gives it (PC-23 to PC-33). */
type MarkKey =
  | "problems"
  | "bindings"
  | "events"
  | "heroes"
  | "a11y"
  | "l10n"
  | "proposal"
  | "cuts"
  | "sizes"
  | "costs"
  | "instances"
  | "allBadges";

function marksOf(
  input: { readonly [K in MarkKey]: InteractionInput[K] | undefined } & Pick<InteractionInput, "messages">,
): Partial<OverlayNodes> {
  return {
    ...(input.problems === undefined ? {} : { problems: input.problems }),
    ...(input.bindings === undefined ? {} : { bindings: input.bindings }),
    ...(input.events === undefined ? {} : { events: input.events }),
    ...(input.heroes === undefined ? {} : { heroes: input.heroes }),
    ...(input.a11y === undefined
      ? {}
      : { a11y: input.a11y, a11yText: { target: input.messages.a11yTarget, contrast: input.messages.a11yContrast } }),
    ...(input.l10n === undefined ? {} : { l10n: input.l10n }),
    ...(input.proposal === undefined ? {} : { proposal: input.proposal }),
    ...(input.cuts === undefined ? {} : { cuts: input.cuts }),
    ...(input.sizes === undefined ? {} : { sizes: input.sizes }),
    ...(input.costs === undefined ? {} : { costs: input.costs }),
    ...(input.instances === undefined ? {} : { instances: input.instances }),
    ...(input.allBadges === true ? { allBadges: true } : {}),
  };
}

export function useCanvasInteraction(input: InteractionInput) {
  const { overlay } = input;
  const [ownTool, setOwnTool] = useState<PointerTool>("select");
  // The page may hold the tool, so the screens' style can follow the Interact tool (PC-15).
  const tool = input.tool ?? ownTool;
  const setTool = input.setTool ?? setOwnTool;
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const space = useRef(false);
  const { index, screenOf, screens, store, selection, surface } = input;
  const roots = useMemo(
    () => new Map(screens.flatMap((s) => (s.root === undefined ? [] : [[s.id, s.root.id]]))),
    [screens],
  );
  const names = useMemo(() => layerNames(screens.map((s) => s.root)), [screens]);
  const titles = useMemo(() => new Map(screens.map((s) => [s.id, s.title])), [screens]);
  const boxOf = useCallback(
    (id: string): Box | undefined =>
      nodeBox(id, index, (n) => {
        const item = boxItemOf(index, screenOf, n);
        return item === undefined ? undefined : surface()?.boundsOf?.(item);
      }),
    [index, screenOf, surface],
  );
  const isScreen = useCallback((id: string) => (index.depth.get(id) ?? 1) === 0, [index]);
  const resizable = useCallback(
    (id: string) => input.canEdit && !input.locked.has(id) && sizedType(index.type.get(id)),
    [input.canEdit, input.locked, index],
  );
  const { problems, bindings, events, heroes, a11y, l10n, cuts, sizes, costs, instances, allBadges, messages } = input;
  const { proposal } = input;
  const marks = useMemo(
    () =>
      marksOf({
        problems,
        bindings,
        events,
        heroes,
        a11y,
        l10n,
        proposal,
        cuts,
        sizes,
        costs,
        instances,
        allBadges,
        messages,
      }),
    [problems, bindings, events, heroes, a11y, l10n, proposal, cuts, sizes, costs, instances, allBadges, messages],
  );
  const nodes: OverlayNodes = useMemo(
    () => ({
      boxOf,
      isScreen,
      screenTopOf: (id) => {
        const root = roots.get(screenOf.get(id) ?? "");
        return root === undefined ? undefined : boxOf(root)?.t;
      },
      resizable,
      scope: selection.scope,
      ...(input.styled.chrome === undefined ? {} : { frameRadius: input.styled.chrome.radius }),
      childrenOf: (id) => index.children.get(id) ?? [],
      overflowBottom: (root) => {
        const screen = screenOf.get(root);
        return screen === undefined ? undefined : surface()?.boundsOf?.(overflowId(screen))?.b;
      },
      padded: (id) => PADDED.has(index.type.get(id) ?? "") && !repeats(screens, screenOf.get(id), id),
      dropText: {
        refused: (r, parent) => messages.dropRefused(r.reason, r.type, parent),
        notice: messages.dropNotice,
      },
      ...marks,
      nameOf: (id) =>
        isScreen(id)
          ? (titles.get(screenOf.get(id) ?? "") ?? id)
          : (names.get(id) ?? index.type.get(id) ?? instances?.marks.get(id)?.name ?? id),
    }),
    [
      boxOf,
      surface,
      isScreen,
      roots,
      resizable,
      selection.scope,
      titles,
      screenOf,
      names,
      index,
      input.styled.chrome,
      marks,
      screens,
      instances,
      messages,
    ],
  );
  const preview = useScreenPreview(input, overlay);
  const view = input.onView;

  const zoomToSelection = useCallback(() => {
    const s = surface();
    const canvas = input.canvas.current;
    const box = unionOf(store.get().ids.flatMap((id) => boxOf(id) ?? []));
    if (s === null || canvas === null || box === undefined) {
      return;
    }
    const width = canvas.clientWidth || window.innerWidth;
    const height = canvas.clientHeight || window.innerHeight;
    const zoom = Math.min(
      4,
      Math.max(0.1, Math.min(width / ((box.r - box.l) * 1.4), height / ((box.b - box.t) * 1.4))),
    );
    s.setViewport((box.l + box.r) / 2 - width / 2 / zoom, (box.t + box.b) / 2 - height / 2 / zoom, zoom);
    view();
  }, [surface, input.canvas, store, boxOf, view]);

  const remove = useDeleteCommand(input);
  const handlers = useCanvasPointer({
    surface,
    canvas: () => input.canvas.current,
    store,
    index,
    edit: input.edit,
    screenOf,
    rootOf: (screen) => roots.get(screen),
    boxOf,
    locked: input.locked,
    canEdit: input.canEdit,
    resizable,
    overlay,
    tool,
    spaceHeld: () => space.current,
    screens: {
      all: () => new Map(screens.map((s) => [s.id, s.at])),
      preview,
      commit: (positions) => {
        if (!input.positions.commit(positions)) {
          preview(new Map(screens.map((s) => [s.id, s.at])));
        }
      },
    },
    ...(input.targets === undefined ? {} : { targets: input.targets }),
    onPick: input.onPick,
    onView: view,
    onContextMenu: (at, target) => setMenu({ x: at.x, y: at.y, target }),
    onRenameScreen: (screen) => {
      const root = roots.get(screen);
      if (root !== undefined) {
        store.set({ ids: [root], anchor: root, scope: null });
      }
      input.requestScreen("rename", screen);
    },
    ...(input.onInteract === undefined ? {} : { onInteract: input.onInteract }),
    ...(input.onHover === undefined ? {} : { onHover: input.onHover }),
    ...(input.onEditText === undefined ? {} : { onEditText: input.onEditText }),
    ...(input.snapSize === undefined ? {} : { snapSize: input.snapSize }),
  });

  const headers = useScreenHeaders(input, handlers, zoomToSelection, boxOf);

  useCanvasKeys({
    canvas: input.canvas,
    space,
    fit: input.fit,
    zoomBy: input.zoomBy,
    resetZoom: input.resetZoom,
    setTool,
    interact: () => setTool("interact"),
    // Escape on the canvas walks up the selection (its own keys); elsewhere it clears. It leaves Interact first.
    clear: () => {
      if (tool === "interact") {
        setTool("select");
      } else if (document.activeElement !== input.canvas.current) {
        store.set(sel.emptySelection);
      }
    },
    fitSelection: zoomToSelection,
  });

  const m = input.messages;
  const element: ReactNode = (
    <>
      {input.positions.failed && (
        <p role="alert" className="absolute inset-x-0 bottom-20 text-center text-body">
          {m.positionsFailed}
        </p>
      )}
      <InteractionOverlay store={overlay} surface={surface} selection={selection} nodes={nodes} />
      {headers}
      <CanvasMenu
        at={menu}
        label={m.canvasMenu}
        text={{
          selectParent: m.selectParent,
          selectChildren: m.selectChildren,
          zoomToSelection: m.zoomToSelection,
          zoomToScreen: m.zoomToScreen,
          fitAll: m.fitAll,
        }}
        actions={{
          selectParent: () => store.set(sel.toParent(index, store.get())),
          selectChildren: () => store.set(sel.enter(index, store.get())),
          zoomToSelection,
          fitAll: input.fit,
        }}
        onClose={() => setMenu(null)}
      />
    </>
  );
  const selectedScreen = selection.anchor === null ? undefined : screenOf.get(selection.anchor);
  return { handlers, element, tool, setTool, overlay, remove, selectedScreen, boxOf };
}

/** Routes a surface's insertion indicator to the overlay too, so every drag (inserting from the panel included) shows it. */
export function indicatorToOverlay(surface: CanvasSurface, overlay: OverlayStore): CanvasSurface {
  const own = surface.setIndicator?.bind(surface);
  surface.setIndicator = (indicator: Box | null) => {
    overlay.set({ indicator });
    own?.(indicator);
  };
  return surface;
}
