// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { timestampDate } from "@bufbuild/protobuf/wkt";
import { createClient } from "@connectrpc/connect";
import { useLingui } from "@lingui/react";
import { AppService, PluginService, type PluginSummary, ReleaseService } from "@plux/api";
import type { ArrowPick, NavigateEdge } from "@plux/canvas";
import { limitDefault } from "@plux/schema";
import { Icon } from "@plux/ui";
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@plux/ui/components/empty";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useNavigate, useParams, useRouteContext } from "@tanstack/react-router";
import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { canvasViewKey, rememberedView, rememberView } from "../../lib/canvas-view-memory.ts";
import { useApp } from "../../lib/use-app.tsx";
import { useCurrentUser } from "../../lib/use-current-user.ts";
import type { RouterContext } from "../../router.tsx";
import { aiMessages } from "../ai/index.ts";
import { DevLinkBar, DevLinkProvider } from "../devices/dev-link.tsx";
import { tabEditorSession } from "../editor/document-transport.ts";
import { EditorProvider, useEditor, useEditSession } from "../editor/editor-provider.tsx";
import { SaveStateChip } from "../editor/save-state.tsx";
import { useCan } from "../library/use-library.ts";
import { useDeviceFonts } from "../plugin-canvas/device-fonts.ts";
import { useHostFonts } from "../plugin-canvas/host-fonts.ts";
import { uuidv7 } from "../plugin-canvas/screens.ts";
import { useScriptFonts } from "../plugin-canvas/script-fonts.ts";
import { browserSurface, type CanvasSurface } from "../plugin-canvas/surface.ts";
import { declaredNativeRoutes, useNativeRoutes } from "../plugin-canvas/use-native-widgets.ts";
import { useAppDocuments, usePluginDocuments } from "../plugin-canvas/use-plugin-documents.ts";
import { type ChangeSet, type LoadedDoc, loadedDocs, type PageInfo, useChangeSets } from "../safety/index.ts";
import { appCanvasMessages } from "./app-canvas.messages.ts";

type Messages = ReturnType<typeof appCanvasMessages>;

import { UndoCommands } from "../editor/undo-commands.tsx";
import { UndoManager } from "../editor/undo-stack.ts";
import {
  APP_CANVAS_PATH,
  BOX,
  type BoxLink,
  canvasDocument,
  canvasRecipe,
  changeFrame,
  type Frame,
  type FrameChange,
  fitViewport,
  openingViewport,
  type PlacedBox,
  type Point,
  placeBoxes,
  readSavedCanvas,
  type SavedCanvas,
  select,
} from "./app-canvas.model.ts";
import {
  type AppLink,
  appEntryRoute,
  appGraph,
  badgesOf,
  entryPluginOf,
  missingBox,
  nativeBox,
  pluginEntryRoute,
  redirectLink,
  removeLink,
  type SceneBox,
} from "./app-canvas.scene.ts";
import { AppConsole } from "./app-console.tsx";
import { AppDock } from "./app-dock.tsx";
import { useFunctionsPane } from "./app-functions.tsx";
import { useAppLockHolder } from "./app-lock.ts";
import { type AppOverlay, AppOverlays } from "./app-overlays.tsx";
import { AppPreview } from "./app-preview.tsx";
import {
  type AppProblem,
  draftsRevision,
  firstErrorOf,
  type ProblemTarget,
  problemSearch,
  useProblemReveal,
  useProblemsPane,
} from "./app-problems.tsx";
import { useQualityPane } from "./app-quality.tsx";
import { AppReleases } from "./app-releases.tsx";
import { type RouteScreen, useRoutesPane } from "./app-routes.tsx";
import { useSearchPane } from "./app-search.tsx";
import { BoxList, DetailCard, type LastPublished, MoveToDialog } from "./box-list.tsx";
import {
  AppBar,
  CanvasStatus,
  CanvasToolbar,
  FollowedZoomControls,
  Panel,
  PluginActions,
  PluginContextMenu,
} from "./canvas-chrome.tsx";
import { FrameTools } from "./frame-tools.tsx";
import { LaneMenu } from "./lane-menu.tsx";
import { latestPublisher } from "./latest-publisher.ts";
import { MoveScreenDialog } from "./move-screen.tsx";
import { PluginBulk } from "./plugin-bulk.tsx";
import { type Dialogue, PluginDialogs } from "./plugin-dialogs.tsx";
import { miniMapOf } from "./plugin-minimap.ts";
import { PluginSafety, type SafetyMode } from "./plugin-safety.tsx";
import { usePluginTransfer } from "./plugin-transfer.tsx";
import { useSceneTheme } from "./scene-theme.ts";
import { TrashDialog } from "./trash-dialog.tsx";
import { useAppScene } from "./use-app-scene.ts";
import { type CanvasTool, useCanvasGestures, ZOOM_MAX, ZOOM_MIN } from "./use-canvas-gestures.ts";
import { useCanvasKeys } from "./use-canvas-keys.ts";
import { useZoom } from "./use-zoom.ts";
import "./app-canvas.css";
import { CanvasLoading, useFirstLoad } from "../../components/canvas-loading.tsx";
import { withReason } from "../../components/refusal.tsx";
import { AppAssets } from "../assets/app-assets.tsx";
import { assetsMessages } from "../panels/assets.messages.ts";
import { useTeams } from "./use-teams.ts";
import { type MapItem, ViewMap } from "./view-map.tsx";

export { PluginBoxCard } from "./box-list.tsx";
export { PluginDialogs } from "./plugin-dialogs.tsx";

const decoder = new TextDecoder();

function parseJson(bytes: Uint8Array): unknown {
  try {
    return JSON.parse(decoder.decode(bytes));
  } catch {
    return undefined;
  }
}

export function AppCanvasPage(): ReactNode {
  const params = useParams({ strict: false }) as { app?: string };
  const appId = params.app ?? "";
  const docs = usePluginDocuments(appId, "");
  // The app's link with its devices starts with the app (ADR-0104): a signed-in phone joins from here as well as from
  // any plugin, and the bar at the bottom shows the number to pick and whether a device is live.
  const canStart = useCan("devsession.create");
  // The app's own documents have an undo stack of their own (""), so a frame, the entry route, a JSON edit or a
  // restored snapshot can be undone with mod+z, as on a plugin canvas (#267).
  const canEdit = useRef(true);
  const [undo] = useState(
    () =>
      new UndoManager({
        depth: limitDefault("studio.undoDepth"),
        blocked: () => (canEdit.current ? undefined : "read-only"),
      }),
  );
  // The app's documents are written with app.manage (GOV-002): without it the editor is read-only, as the plugin
  // canvas is without plugin.edit. While the user loads, nothing is withheld; the server checks every write.
  const user = useCurrentUser();
  const mayEdit = user.data === undefined || user.data.permissions.includes("app.manage");
  return (
    <DevLinkProvider appId={appId} enabled={canStart}>
      <EditorProvider appId={appId} pluginId="" documents={docs.data} undo={undo} canEdit={mayEdit}>
        <UndoCommands undo={undo} stack="" canEdit={canEdit} scope="app-undo" permission="app.manage" />
        <AppCanvasView appId={appId} documents={docs.data} />
      </EditorProvider>
    </DevLinkProvider>
  );
}

interface ViewProps {
  readonly appId: string;
  readonly documents: ReturnType<typeof usePluginDocuments>["data"];
}

/**
 * The canvas fills the page: the surface follows a change of the page's size (the first report is the size `initial`
 * it has). The page is measured, not the canvas, which the host sizes itself with a margin around the view.
 */
function followSize(page: HTMLElement, surface: CanvasSurface, initial: string): ResizeObserver | undefined {
  if (typeof ResizeObserver === "undefined") {
    return undefined;
  }
  let size = initial;
  const observer = new ResizeObserver(() => {
    const next = `${page.clientWidth}x${page.clientHeight}`;
    if (page.clientWidth > 0 && page.clientHeight > 0 && next !== size) {
      size = next;
      surface.resize?.(page.clientWidth, page.clientHeight, window.devicePixelRatio || 1);
    }
  });
  observer.observe(page);
  return observer;
}

/**
 * The screens, figures, release chip and owner of a plugin's box (STU-030): its screens and links, `v3` or `Draft`, and
 * the owning team after its key.
 */
function boxFacts(
  s: PluginSummary | undefined,
  m: ReturnType<typeof appCanvasMessages>,
  teamName: (id: string) => string | undefined,
): Pick<SceneBox, "screens" | "figures" | "release" | "subtitle"> {
  if (s === undefined) {
    return {};
  }
  const owner = teamName(s.plugin?.owningTeamId || s.ownerTeamId);
  const screens = Number(s.screens);
  const versions = Number(s.versions);
  const latest = s.plugin?.latestVersion ?? 0n;
  return {
    screens,
    figures: [m.screens(screens), m.linkCount(s.linksOut.length + s.linksIn.length)],
    release: versions === 0 ? m.releaseDraft : m.releaseVersion(String(latest > 0n ? latest : BigInt(versions))),
    ...(owner === undefined || s.plugin === undefined ? {} : { subtitle: m.keyAndOwner(s.plugin.key, owner) }),
  };
}

/**
 * The room the plugins dock takes from the view, in view pixels: `cut` from its width, and `left` the offset of the
 * free room from the view's physical origin (the dock's width in an LTR page; none in an RTL one).
 */
function dockRoom(view: HTMLElement): { readonly left: number; readonly cut: number } {
  const dock = view.querySelector(".app-dock")?.getBoundingClientRect();
  const r = view.getBoundingClientRect();
  if (dock === undefined || dock.width === 0) {
    return { left: 0, cut: 0 };
  }
  const cut = dock.left - r.left < r.width / 2 ? Math.max(0, dock.right - r.left) : Math.max(0, r.right - dock.left);
  return { left: dock.left - r.left < r.width / 2 ? cut : 0, cut };
}

/** Top end: what the canvas reports, the save state, the validation errors over every plugin and the theme switch. */
function AppStatus({
  text,
  errors,
  messages: m,
}: {
  readonly text: string;
  readonly errors: number;
  readonly messages: ReturnType<typeof appCanvasMessages>;
}): ReactNode {
  return (
    <CanvasStatus>
      <output aria-live="polite" className="canvas-status-text">
        {text}
      </output>
      <SaveStateChip />
      <span
        className="problem-count"
        data-tone={errors > 0 ? "error" : undefined}
        role="img"
        aria-label={m.problemTotals(errors)}
      >
        <Icon name="x-circle" size="pill" />
        {errors}
      </span>
    </CanvasStatus>
  );
}

/** The marquee being drawn, in view pixels (screen space has no writing direction); nothing when none is. */
function Marquee({ rect }: { readonly rect: { l: number; t: number; r: number; b: number } | null }): ReactNode {
  if (rect === null) {
    return null;
  }
  const style = { "--x": rect.l, "--y": rect.t, "--w": rect.r - rect.l, "--h": rect.b - rect.t } as React.CSSProperties;
  return <div aria-hidden="true" className="canvas-marquee" style={style} />;
}

/** The size of the view in CSS pixels, the window's while the page is not laid out yet, and the pixel ratio. */
function viewSize(view: HTMLElement): { width: number; height: number; dpr: number } {
  return {
    width: view.clientWidth || window.innerWidth,
    height: view.clientHeight || window.innerHeight,
    dpr: window.devicePixelRatio || 1,
  };
}

/** The selection's positions moved by `delta`; every other box keeps its place. */
function moved(boxes: readonly SceneBox[], ids: ReadonlySet<string>, delta: Point): Map<string, Point> {
  return new Map(boxes.map((b) => [b.id, ids.has(b.id) ? { x: b.x + delta.x, y: b.y + delta.y } : { x: b.x, y: b.y }]));
}

/**
 * Saves the canvas document: created by the first change and edited by every later one. Whether it exists is the edit
 * session's to say: the loaded document list is not refreshed by the creation, so the second change used to create it
 * again, which the session refuses ("The change could not be saved"). A change made while the creation is in flight
 * is applied once it lands. `settled` follows each change once the session holds it (or the creation failed, after
 * `failed`).
 */
function useCanvasPersist(
  edit: ReturnType<typeof useEditSession>,
  failed: () => void,
  settled: () => void,
): (next: SavedCanvas, group?: string) => void {
  const creating = useRef(false);
  const waiting = useRef<{ readonly next: SavedCanvas; readonly group: string } | null>(null);
  const done = useRef({ failed, settled });
  done.current = { failed, settled };
  return useCallback(
    (next: SavedCanvas, group = "canvas") => {
      if (edit.store.getState().docs[APP_CANVAS_PATH] !== undefined) {
        edit.edit(APP_CANVAS_PATH, canvasRecipe(next), { group });
        done.current.settled();
      } else if (creating.current) {
        waiting.current = { next, group };
      } else {
        creating.current = true;
        // An upsert: when the document exists already (another tab made it, or this session's document list predates
        // it), the change is applied to the server's copy instead of failing on every drop.
        void edit
          .upsert(APP_CANVAS_PATH, () => canvasDocument(uuidv7(), next), canvasRecipe(next), { group })
          .then((ok) => {
            creating.current = false;
            const later = waiting.current;
            waiting.current = null;
            if (!ok) {
              done.current.failed();
            } else if (later !== null) {
              edit.edit(APP_CANVAS_PATH, canvasRecipe(later.next), { group: later.group });
            }
            done.current.settled();
          });
      }
    },
    [edit],
  );
}

/**
 * The plugins' positions and the frames on the canvas. What is saved is the edit session's own copy of the canvas
 * document, pending edits included, so the server confirming an earlier save, or a refetch of the document list,
 * cannot move a box back while a later change is on its way (a box used to jump back and return after a drop). The
 * view runs ahead of it only while a drag moves boxes and until the session holds a change.
 */
function useCanvasLayout(documents: ViewProps["documents"], failed: () => void) {
  const edit = useEditSession();
  const local = useEditor((s) => s.docs[APP_CANVAS_PATH]?.content);
  const saved = useMemo(() => {
    if (local !== undefined) {
      return readSavedCanvas(local);
    }
    const doc = documents?.find((d) => d.path === APP_CANVAS_PATH);
    return readSavedCanvas(doc === undefined ? undefined : parseJson(doc.content));
  }, [local, documents]);
  const [ahead, setAhead] = useState<SavedCanvas | null>(null);
  const latest = useRef(saved);
  latest.current = saved;
  const persist = useCanvasPersist(edit, failed, () => setAhead(null));
  /** Live positions while a drag runs; nothing is saved until `commit`. */
  const setLive = useCallback(
    (update: (prev: ReadonlyMap<string, Point>) => ReadonlyMap<string, Point>) =>
      setAhead((prev) => ({
        positions: update(prev?.positions ?? latest.current.positions),
        frames: prev?.frames ?? latest.current.frames,
      })),
    [],
  );
  const commit = useCallback(
    (next: SavedCanvas, group?: string) => {
      setAhead(next);
      persist(next, group);
    },
    [persist],
  );
  return { positions: ahead?.positions ?? saved.positions, frames: ahead?.frames ?? saved.frames, setLive, commit };
}

/** The app's entry plugin's key: the plugin `entryRoute` opens in, else the app's default plugin (#248). */
function useEntryKey(
  list: readonly PluginSummary[],
  loaded: readonly LoadedDoc[],
  pages: ReadonlyMap<string, PageInfo>,
  defaultKey: string | undefined,
): string {
  return useMemo(() => {
    const id = entryPluginOf(loaded, pages);
    return list.find((s) => s.plugin?.id === id)?.plugin?.key ?? defaultKey ?? "";
  }, [list, loaded, pages, defaultKey]);
}

/** The plugins of the selection (#264), every plugin key of the app, and the app's key. */
function useSelection(
  selected: ReadonlySet<string>,
  summaryOf: ReadonlyMap<string, PluginSummary>,
  list: readonly PluginSummary[],
  app: { readonly key: string } | undefined,
) {
  // Two or more plugins selected are acted on together; native and missing boxes are no plugins.
  const bulk = useMemo(() => [...selected].flatMap((id) => summaryOf.get(id)?.plugin ?? []), [selected, summaryOf]);
  const pluginKeys = useMemo(() => new Set(list.flatMap((s) => s.plugin?.key ?? [])), [list]);
  const pluginList = useMemo(
    () => list.flatMap((s) => (s.plugin === undefined ? [] : [{ id: s.plugin.id, name: s.plugin.name }])),
    [list],
  );
  return { bulk, pluginKeys, appKey: app?.key ?? "", pluginList };
}

/**
 * The box of a route that is no plugin's, saying so in its chip where a plugin shows its release: a native target
 * (STU-033), or a route nothing has, which broken links point at (#259).
 */
function routeBox(b: PlacedBox, missing: boolean, m: Messages): SceneBox {
  const base = { ...b, title: b.key, native: true, archived: false };
  return missing
    ? { ...base, missing: true, badges: [{ status: "danger", label: m.noScreen }], release: m.noScreen }
    : { ...base, badges: [], release: m.native };
}

/** The detail panel's first error of a plugin and the way to all of them (#259); nothing when it has none. */
function detailProblems(
  problems: readonly AppProblem[],
  key: string,
  show: (key: string) => void,
): { firstError?: { message: string; code: string; count: number }; onShowProblems?: () => void } {
  const found = firstErrorOf(problems, key);
  return found === undefined
    ? {}
    : {
        firstError: { message: found.first.message, code: found.first.code, count: found.count },
        onShowProblems: () => show(key),
      };
}

/** The route a plugin, named by its key, opens at (#248). */
function entryRouteOfKey(
  list: readonly PluginSummary[],
  loaded: readonly LoadedDoc[],
  pages: ReadonlyMap<string, PageInfo>,
  key: string,
): string | undefined {
  const id = list.find((s) => s.plugin?.key === key)?.plugin?.id;
  return id === undefined ? undefined : pluginEntryRoute(loaded, pages, id);
}

/** C1: the app canvas (STU-030 to STU-035), drawn by Plux Canvas with bundled arrows (STU-040 to STU-048). */
function AppCanvasView({ appId, documents }: ViewProps): ReactNode {
  const { i18n } = useLingui();
  const m = appCanvasMessages(i18n);
  const { session } = useApp();
  const navigate = useNavigate();
  const params = useParams({ strict: false }) as { org?: string };
  const orgKey = params.org ?? "";
  const { createSurface = browserSurface } = useRouteContext({ strict: false }) as Pick<RouterContext, "createSurface">;
  const hostFonts = useHostFonts(appId);
  const deviceFonts = useDeviceFonts(appId);
  const scriptFonts = useScriptFonts(appId);
  const queryClient = useQueryClient();
  const plugins = useMemo(() => createClient(PluginService, session.transport), [session]);
  const apps = useMemo(() => createClient(AppService, session.transport), [session]);

  // One bounded call per app (plan §4.3 #14); refreshed when the window regains focus, because the
  // events stream carries no plugin-level events yet.
  const summaries = useQuery({
    queryKey: ["plugin-summaries", appId],
    queryFn: async () => (await plugins.listPluginSummaries({ appId })).summaries,
    refetchOnWindowFocus: true,
  });
  const app = useQuery({ queryKey: ["app", appId], queryFn: async () => (await apps.getApp({ id: appId })).app });
  const list = summaries.data ?? [];

  // The navigate links of every page, for the arrows and their lane fixes (STU-040, STU-046).
  const project = useAppDocuments(appId);
  const declared = useMemo(() => declaredNativeRoutes(project.data ?? []), [project.data]);
  const nativeRoutes = useNativeRoutes(appId, declared);
  const loaded = useMemo(() => loadedDocs(project.data ?? []), [project.data]);
  const graph = useMemo(() => appGraph(loaded, nativeRoutes), [loaded, nativeRoutes]);
  // The entry plugin is the one the app opens in, its `entryRoute`'s, as on a device; the app's default plugin when
  // the route names no single screen (#248).
  const entryKey = useEntryKey(list, loaded, graph.pages, app.data?.defaultPluginKey);

  const [message, setMessage] = useState<string | null>(null);
  const layout = useCanvasLayout(documents, () => setMessage(m.failed));
  const { positions, frames } = layout;
  const links = useMemo<BoxLink[]>(() => {
    const idOf = new Map(list.map((s) => [s.plugin?.key ?? "", s.plugin?.id ?? ""]));
    const between = list.flatMap((s) =>
      s.linksOut.flatMap((to) => {
        const target = idOf.get(to);
        return target === undefined || s.plugin === undefined ? [] : [{ from: s.plugin.id, to: target }];
      }),
    );
    // The links the arrows are drawn from, plugin to plugin and to native targets: the layout follows the same graph
    // the canvas shows, so linked plugins sit near each other (#205); the summaries' links add what is not loaded yet.
    const drawn = graph.links.flatMap((l) =>
      l.targetPage === undefined
        ? [{ from: l.sourcePlugin, to: l.edge.target }]
        : l.targetPlugin !== undefined && l.targetPlugin !== l.sourcePlugin
          ? [{ from: l.sourcePlugin, to: l.targetPlugin }]
          : [],
    );
    const seen = new Set<string>();
    return [...between, ...drawn].filter((l) => {
      const key = `${l.from}>${l.to}`;
      return !seen.has(key) && Boolean(seen.add(key));
    });
  }, [list, graph]);
  const summaryOf = useMemo(() => new Map(list.map((s) => [s.plugin?.id ?? "", s])), [list]);
  const teams = useTeams();
  const teamName = useCallback((id: string) => teams.find((t) => t.id === id)?.name, [teams]);
  const boxes = useMemo<SceneBox[]>(() => {
    const nodes = [
      ...list.flatMap((s) => (s.plugin === undefined ? [] : [{ id: s.plugin.id, key: s.plugin.key }])),
      ...graph.natives.map((r) => ({ id: nativeBox(r), key: r })),
      ...graph.missing.map((r) => ({ id: missingBox(r), key: r })),
    ];
    const entry = nodes.find((n) => n.key === entryKey)?.id;
    return placeBoxes(nodes, positions, links, entry).map((b) => {
      const s = summaryOf.get(b.id);
      if (s === undefined && (b.id === nativeBox(b.key) || b.id === missingBox(b.key))) {
        return routeBox(b, b.id === missingBox(b.key), m);
      }
      return {
        ...b,
        title: s?.plugin?.name ?? b.key,
        native: false,
        archived: s?.plugin?.archived === true,
        badges: badgesOf(s, b.key === entryKey, m),
        ...boxFacts(s, m, teamName),
      };
    });
  }, [list, graph.natives, graph.missing, positions, links, summaryOf, entryKey, m, teamName]);

  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [hover, setHover] = useState<string | undefined>();
  const [focused, setFocused] = useState<string | undefined>();
  const [dialogue, setDialogue] = useState<Dialogue>(null);
  const [safety, setSafety] = useState<SafetyMode | null>(null);
  const [trashOpen, setTrashOpen] = useState(false);
  // The app's own documents' overlays: the JSON editor, the State designer, the history (#260, #283, #267).
  const [overlay, setOverlay] = useState<AppOverlay | undefined>();
  // Who holds the app's own lock (#267).
  const appLockHolder = useAppLockHolder(appId);
  const [movingBox, setMovingBox] = useState<SceneBox | undefined>();
  const [lane, setLane] = useState<AppLink | undefined>();

  // The surface: Plux Canvas on a worker; the main thread keeps input, the hit index and the DOM layer. Its colours
  // follow the page's theme; a change of theme makes the surface again on the new background.
  const theme = useSceneTheme();
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const sectionRef = useRef<HTMLElement>(null);
  const surfaceRef = useRef<CanvasSurface | null>(null);
  const [generation, setGeneration] = useState(0);
  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas === null) {
      return undefined;
    }
    const page = sectionRef.current ?? canvas;
    const { width, height, dpr } = viewSize(page);
    const surface = createSurface(canvas, {
      width,
      height,
      dpr,
      background: theme.background,
      grid: theme.grid,
      // A few hundred cards draw within a frame: the worker draws the whole view on every frame it changes, crisp and
      // in one piece, and text stays text at every zoom (studio-development §9.8).
      present: "direct",
      detail: "full",
      hostFonts,
      deviceFonts,
      scriptFonts,
    });
    surfaceRef.current = surface;
    setGeneration((g) => g + 1);
    const observer = followSize(page, surface, `${width}x${height}`);
    return () => {
      observer?.disconnect();
      surface.dispose();
      surfaceRef.current = null;
    };
  }, [createSurface, hostFonts, deviceFonts, scriptFonts, theme.background, theme.grid]);
  const surface = useCallback(() => surfaceRef.current, []);
  /** The element whose box is the view: the page, or the canvas before the page is laid out. */
  const viewOf = useCallback(() => sectionRef.current ?? canvasRef.current, []);
  const scene = useAppScene({
    surface,
    generation,
    boxes,
    frames,
    selected,
    hovered: hover,
    focused,
    graph,
    style: theme.style,
    arrowStyle: theme.arrows,
  });

  // The view is kept per tab as it changes, and the canvas opens where it was left (#249).
  const viewKey = canvasViewKey(orgKey, appId);
  const remember = useCallback(() => {
    const target = surfaceRef.current;
    const view = viewOf();
    if (target === null || view === null) {
      return;
    }
    const v = target.viewport;
    rememberView(viewKey, {
      x: v.x + view.clientWidth / 2 / v.zoom,
      y: v.y + view.clientHeight / 2 / v.zoom,
      zoom: v.zoom,
    });
  }, [viewKey, viewOf]);
  const { zoom, setZoom, viewChanged, zoomBy, resetZoom } = useZoom(surface, viewOf, scene.zoomed, remember);
  // The view map draws the plugin boxes and the frames around them (C5).
  const mapItems = useMemo<MapItem[]>(
    () => [
      ...frames.map((f) => ({ id: f.id, kind: "frame" as const, l: f.x, t: f.y, r: f.x + f.width, b: f.y + f.height })),
      ...boxes.map((b) => ({ id: b.id, l: b.x, t: b.y, r: b.x + BOX.width, b: b.y + BOX.height })),
    ],
    [frames, boxes],
  );

  const commitLayout = layout.commit;
  const commit = useCallback(
    (nextPositions: ReadonlyMap<string, Point>, nextFrames: readonly Frame[], group?: string) =>
      commitLayout({ positions: nextPositions, frames: nextFrames }, group),
    [commitLayout],
  );
  // A frame rename or resize is its own undo step through the editing core (D20, STU-035).
  const changeFrameOf = useCallback(
    (id: string, change: FrameChange) => commit(positions, changeFrame(frames, id, change), `frame-${uuidv7()}`),
    [commit, positions, frames],
  );

  const place = useCallback(
    (how: typeof fitViewport) => {
      const target = surfaceRef.current;
      const view = viewOf();
      if (target === null || view === null) {
        return;
      }
      // The boxes go in the room the plugins dock leaves, not under it.
      const { left, cut } = dockRoom(view);
      const v = how(boxes, { width: view.clientWidth - cut, height: view.clientHeight });
      target.setViewport(v.x - left / v.z, v.y, v.z);
      scene.zoomed(v.z);
      setZoom(v.z);
      remember();
    },
    [boxes, scene, viewOf, setZoom, remember],
  );
  // The view this tab left the canvas at, centred again in the view as it is now.
  const restore = useCallback(() => {
    const target = surfaceRef.current;
    const view = viewOf();
    const left = rememberedView(viewKey);
    if (target === null || view === null || left === undefined) {
      return false;
    }
    const z = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, left.zoom));
    target.setViewport(left.x - view.clientWidth / 2 / z, left.y - view.clientHeight / 2 / z, z);
    scene.zoomed(z);
    setZoom(z);
    return true;
  }, [viewKey, viewOf, scene, setZoom]);
  const fit = useCallback(() => place(fitViewport), [place]);
  // The opening view shows every plugin when they fit at a readable zoom, else as many as fit, centred (#205). It
  // waits for the app's documents: until their links are in, the automatic layout is not the one the canvas keeps.
  const laidOut = !project.isPending;
  // The first load on this page lasts until the plugins are laid out with their links (or there are none) (#211).
  const firstLoad = useFirstLoad({
    failed: summaries.isError,
    loaded: summaries.isSuccess,
    items: list.length,
    drawn: boxes.length > 0,
    linked: laidOut,
  });
  // A canvas the tab left before opens where it was left, also after a change of theme makes the surface again (#249).
  const opened = useRef(0);
  useEffect(() => {
    if (laidOut && opened.current !== generation && boxes.length > 0 && surfaceRef.current !== null) {
      opened.current = generation;
      if (!restore()) {
        place(openingViewport);
      }
    }
  }, [boxes, place, restore, generation, laidOut]);

  const arrange = useCallback(() => {
    const laid = placeBoxes(
      boxes.map((b) => ({ id: b.id, key: b.key })),
      new Map(),
      links,
      boxes.find((b) => b.key === entryKey)?.id,
    );
    commit(new Map(laid.map((b) => [b.id, { x: b.x, y: b.y }])), frames);
  }, [boxes, links, frames, commit, entryKey]);

  const open = (b: SceneBox) => {
    if (!b.native) {
      void navigate({
        to: "/o/$org/apps/$app/plugins/$plugin",
        params: { org: orgKey, app: appId, plugin: b.id },
      });
    }
  };
  // The whole app's problems, checked again whenever a stored draft changed (#258); a plugin's card shows its first
  // error and opens the tab at it (#259).
  const drafts = useMemo(() => draftsRevision(project.data), [project.data]);
  const problemReveal = useProblemReveal();
  const problemsPane = useProblemsPane(
    appId,
    drafts,
    list,
    loaded,
    (t: ProblemTarget) =>
      navigate({
        to: "/o/$org/apps/$app/plugins/$plugin",
        params: { org: orgKey, app: appId, plugin: t.pluginId },
        search: problemSearch(t),
      }),
    problemReveal.focus,
  );
  // Every route of the app, each opening its screen (#268).
  const entryRoute = useMemo(
    () => appEntryRoute(loaded) ?? entryRouteOfKey(list, loaded, graph.pages, entryKey),
    [loaded, list, graph.pages, entryKey],
  );
  const pluginName = useCallback((id: string) => summaryOf.get(id)?.plugin?.name ?? id, [summaryOf]);
  // A screen moves to another plugin from the Routes tab (#287).
  const [movingScreen, setMovingScreen] = useState<RouteScreen | undefined>();
  const routesPane = useRoutesPane(
    graph,
    nativeRoutes,
    entryRoute,
    pluginName,
    (s: RouteScreen) =>
      navigate({
        to: "/o/$org/apps/$app/plugins/$plugin",
        params: { org: orgKey, app: appId, plugin: s.pluginId },
        search: { focus: s.pageId },
      }),
    setMovingScreen,
  );
  // Per plugin, the screens to look at for contrast or their widget budget (#288).
  const qualityPane = useQualityPane(project.data, loaded, graph.pages, pluginName, (plugin, page) =>
    navigate({
      to: "/o/$org/apps/$app/plugins/$plugin",
      params: { org: orgKey, app: appId, plugin },
      search: { focus: page },
    }),
  );
  // One search across the app, with where each thing is used (#265).
  const searchPane = useSearchPane(loaded, list, {
    onPlugin: (id) => {
      const b = boxes.find((x) => x.id === id);
      if (b !== undefined) {
        showBox(b, false);
      }
    },
    onScreen: (plugin, page) =>
      void navigate({
        to: "/o/$org/apps/$app/plugins/$plugin",
        params: { org: orgKey, app: appId, plugin },
        search: page === undefined ? {} : { focus: page },
      }),
    pluginName,
  });
  // Which plugin calls which function, with its deployment (#266); a caller is shown on the canvas.
  const functionsPane = useFunctionsPane(orgKey, appId, list, (id: string) => {
    const b = boxes.find((x) => x.id === id);
    if (b !== undefined) {
      showBox(b, false);
    }
  });
  const openScreen = (plugin: string, page: string) =>
    void navigate({
      to: "/o/$org/apps/$app/plugins/$plugin",
      params: { org: orgKey, app: appId, plugin },
      search: { focus: page },
    });
  const linkOf = useMemo(() => new Map(graph.links.map((l) => [l.edge.id, l])), [graph]);
  const openLane = (edge: NavigateEdge | undefined) => setLane(edge === undefined ? undefined : linkOf.get(edge.id));

  const [tool, setTool] = useState<CanvasTool>("select");
  const [marquee, setMarquee] = useState<{ l: number; t: number; r: number; b: number } | null>(null);
  const space = useRef(false);
  const errorTotal = list.reduce((n, x) => n + Number(x.validationErrors), 0);
  const [menuAt, setMenuAt] = useState<{ readonly box: SceneBox; readonly x: number; readonly y: number } | null>(null);

  const gestures = useCanvasGestures({
    tool,
    frame: sectionRef,
    onMarquee: setMarquee,
    spaceHeld: () => space.current,
    element: generation,
    surface,
    canvas: canvasRef,
    boxes,
    selected,
    setSelected,
    setPositions: layout.setLive,
    commit: (next) => commit(next, frames),
    setHover,
    expand: scene.expand,
    hoverArrow: scene.hoverArrow,
    pick: scene.pick,
    onLane: (p: ArrowPick) => openLane(p.link),
    onOpen: open,
    onContextMenu: (box, at) => setMenuAt({ box, x: at.x, y: at.y }),
    onView: viewChanged,
  });

  const nudge = (box: SceneBox, delta: Point) => {
    const ids = selected.has(box.id) ? selected : new Set([box.id]);
    commit(moved(boxes, ids, delta), frames);
    setMessage(m.moved(box.title, Math.round(box.x + delta.x), Math.round(box.y + delta.y)));
  };
  const moveTo = (box: SceneBox, to: Point) => {
    commit(moved(boxes, new Set([box.id]), { x: to.x - box.x, y: to.y - box.y }), frames);
    setMessage(m.moved(box.title, Math.round(to.x), Math.round(to.y)));
    setMovingBox(undefined);
  };
  /** Keyboard focus on a box: the ring is drawn, and the view follows when the box is out of sight. */
  const focusBox = (id: string | undefined) => {
    setFocused(id);
    setHover(id);
    const b = boxes.find((x) => x.id === id);
    const target = surfaceRef.current;
    const canvas = canvasRef.current;
    if (b === undefined || target === null || canvas === null) {
      return;
    }
    const v = target.viewport;
    const view = viewOf() ?? canvas;
    const w = view.clientWidth / v.zoom;
    const h = view.clientHeight / v.zoom;
    if (b.x < v.x || b.y < v.y || b.x + BOX.width > v.x + w || b.y + BOX.height > v.y + h) {
      target.setViewport(b.x + BOX.width / 2 - w / 2, b.y + BOX.height / 2 - h / 2, v.zoom);
    }
  };

  const refresh = () => queryClient.invalidateQueries({ queryKey: ["plugin-summaries", appId] });
  const transfer = usePluginTransfer({
    appId,
    taken: new Set(list.map((s) => s.plugin?.key ?? "")),
    onImported: () => Promise.all([refresh(), queryClient.invalidateQueries({ queryKey: ["app", appId] })]),
    onMessage: setMessage,
  });
  const mutation = useMutation({
    mutationFn: async (run: () => Promise<unknown>) => run(),
    onSuccess: async () => {
      setMessage(null);
      setDialogue(null);
      await Promise.all([refresh(), queryClient.invalidateQueries({ queryKey: ["app", appId] })]);
    },
    // An open dialog says why itself: it covers the page's message.
    onError: (error) => setMessage(dialogue === null ? withReason(m.failed, error) : null),
  });
  const appEdit = useEditSession();
  // "Make entry plugin" opens the app there on devices too: `entryRoute` names the plugin's entry screen, and the app
  // record's default plugin follows (#248).
  const makeEntry = useCallback(
    (key: string) => {
      const route = entryRouteOfKey(list, loaded, graph.pages, key);
      if (route !== undefined && appEdit.store.getState().docs["app.json"] !== undefined) {
        appEdit.edit("app.json", (draft) => Object.assign(draft, { entryRoute: route }), { group: "entry" });
      }
      mutation.mutate(() => apps.updateApp({ id: appId, name: app.data?.name ?? "", defaultPluginKey: key }));
    },
    [list, loaded, graph.pages, appEdit, mutation, apps, appId, app.data?.name],
  );
  const [editorSession] = useState(() => tabEditorSession(undefined));
  const applyChanges = useChangeSets(appId, editorSession, undefined);
  const applyLane = (changeSet: ChangeSet) => {
    setLane(undefined);
    void applyChanges(changeSet).then(async (result) => {
      setMessage(result.ok ? null : withReason(m.changeRefused, result.error));
      await queryClient.invalidateQueries({ queryKey: ["project-documents", appId] });
    });
  };

  const one = selected.size === 1 ? summaryOf.get([...selected][0] ?? "") : undefined;
  const { bulk, pluginKeys, appKey, pluginList } = useSelection(selected, summaryOf, list, app.data);
  // The pointer's plugin, else the one selected: several selected show their joint actions instead (#264).
  const detail = summaryOf.get(hover ?? one?.plugin?.id ?? "");

  const detailPlugin = detail?.plugin;
  const publisher = useQuery({
    queryKey: ["plugin-last-published", detailPlugin?.id, detail?.versions?.toString()],
    enabled: detailPlugin !== undefined && (detail?.versions ?? 0n) > 0n,
    queryFn: async () => latestPublisher(createClient(ReleaseService, session.transport), detailPlugin?.id ?? ""),
  });
  const published = useMemo<LastPublished | undefined>(() => {
    const at =
      publisher.data?.at ?? (detail?.publishedAt === undefined ? undefined : timestampDate(detail.publishedAt));
    if (at === undefined) {
      return undefined;
    }
    return { by: publisher.data?.by ?? "", at: i18n.date(at, { dateStyle: "medium", timeStyle: "short" }) };
  }, [publisher.data, detail?.publishedAt, i18n]);
  const miniMap = useMemo(() => miniMapOf(graph, detailPlugin?.id ?? ""), [graph, detailPlugin?.id]);

  /** 100% about the middle of the canvas. */
  /** A row of the plugins panel: selects its plugin and brings it into view. */
  const showBox = (b: SceneBox, additive: boolean) => {
    setSelected(select(selected, b.id, additive));
    const target = surfaceRef.current;
    const canvas = viewOf();
    if (target === null || canvas === null) {
      return;
    }
    const v = target.viewport;
    target.setViewport(
      b.x + BOX.width / 2 - canvas.clientWidth / v.zoom / 2,
      b.y + BOX.height / 2 - canvas.clientHeight / v.zoom / 2,
      v.zoom,
    );
  };

  useCanvasKeys({ canvas: canvasRef, space, fit, zoomBy, resetZoom, setTool, clear: () => setSelected(new Set()) });

  const archiveOrRestore = () => {
    const p = one?.plugin;
    if (p?.archived === true) {
      mutation.mutate(() => plugins.archivePlugin({ id: p.id, archived: false }));
    } else if (p !== undefined) {
      setSafety("archive");
    }
  };
  // The selected plugin's actions, in its detail panel when the panel shows it.
  const selectedBox = boxes.find((b) => b.id === one?.plugin?.id);
  const actions = (
    <PluginActions
      selectedId={selectedBox?.id}
      shownId={detail?.plugin?.id}
      messages={m}
      archived={one?.plugin?.archived === true}
      onOpen={() => selectedBox !== undefined && open(selectedBox)}
      onDialogue={(kind) => setDialogue({ kind })}
      onExport={() => selectedBox !== undefined && transfer.exportPlugin(selectedBox.id)}
      onMove={() => setMovingBox(selectedBox)}
      onArchive={archiveOrRestore}
      onDelete={() => setSafety("delete")}
    />
  );

  return (
    <section
      ref={sectionRef}
      aria-label={m.title}
      className="app-canvas canvas-stage relative h-full w-full overflow-clip"
      data-tool={tool}
    >
      {/* A canvas hands its drawing to the worker once: a new theme gets a new element, and a new surface on it. */}
      <canvas
        key={theme.background}
        ref={canvasRef}
        className="absolute inset-0 size-full touch-none"
        {...gestures.handlers}
      />
      <Marquee rect={marquee} />
      <BoxList
        boxes={boxes}
        bundles={scene.bundles}
        frames={frames}
        selected={selected}
        messages={m}
        onPointerDown={(e, b) => gestures.pressBox(b, e.shiftKey || e.metaKey || e.ctrlKey)}
        onSelect={(b, additive) => setSelected(select(selected, b.id, additive))}
        onOpen={open}
        onFocusBox={focusBox}
        onNudge={nudge}
        onFocusBundle={scene.expand}
        onLane={openLane}
      />
      {/* The chrome floats over the scene; only the panels take the pointer, the canvas runs on beneath them. */}
      <div className="canvas-chrome pointer-events-none absolute inset-0 grid p-3">
        <div className="canvas-top flex items-start justify-between gap-3">
          <AppBar org={orgKey} app={app.data} plugins={list.length} messages={m} />
          <CanvasToolbar
            tool={tool}
            onTool={setTool}
            messages={m}
            selected={selected.size}
            onNew={() => setDialogue({ kind: "new" })}
            onImport={transfer.openImport}
            onFrame={() => setDialogue({ kind: "frame" })}
            onArrange={arrange}
            onTrash={() => setTrashOpen(true)}
            preview={<AppPreview appId={appId} project={project.data} />}
          />
          <AppStatus text={message ?? m.selected(selected.size)} errors={errorTotal} messages={m} />
        </div>
        <div className="canvas-middle flex min-h-0 items-start justify-between gap-3">
          <AppDock
            appName={app.data?.name}
            boxes={boxes}
            frames={frames}
            selected={selected}
            summaries={summaryOf}
            entryKey={entryKey}
            messages={m}
            onShow={showBox}
            onOpen={open}
            frameTools={<FrameTools frames={frames} messages={m} onChange={changeFrameOf} />}
            assets={{ label: assetsMessages(i18n).tab, panel: <AppAssets appId={appId} documents={documents} /> }}
            problems={problemsPane}
            routes={routesPane}
            functions={functionsPane}
            search={searchPane}
            quality={qualityPane}
            releases={<AppReleases org={orgKey} appId={appId} />}
            onEditJson={() => setOverlay("json")}
            onHistory={() => setOverlay("history")}
            onState={() => setOverlay("state")}
            onLogic={() => setOverlay("logic")}
            onVariables={() => setOverlay("variables")}
            onNavigation={() => setOverlay("navigation")}
            onTypes={() => setOverlay("types")}
            onHostEvents={() => setOverlay("hostEvents")}
            appLockHolder={appLockHolder}
            reveal={problemReveal.reveal}
          />
          <PluginBulk
            appId={appId}
            appKey={appKey}
            plugins={bulk}
            keys={pluginKeys}
            hidden={hover !== undefined}
            onDone={() => void refresh()}
            onFailed={setMessage}
          />
          {detail?.plugin === undefined ? null : (
            <DetailCard
              summary={detail}
              badges={boxes.find((b) => b.id === detail.plugin?.id)?.badges ?? []}
              messages={m}
              miniMap={miniMap}
              published={published}
              actions={actions}
              {...detailProblems(problemsPane.problems, detail.plugin.key, problemReveal.show)}
            />
          )}
        </div>
        <div className="canvas-bottom flex items-end justify-between gap-3">
          <div className="flex flex-col items-start gap-2">
            <ViewMap
              surface={surface}
              canvas={viewOf}
              items={mapItems}
              labels={{ label: m.viewMap, hide: m.viewMapHide, show: m.viewMapShow }}
              onView={viewChanged}
            />
            <FollowedZoomControls
              surface={surface}
              zoom={zoom}
              messages={m}
              onZoomIn={() => zoomBy(1.25)}
              onZoomOut={() => zoomBy(0.8)}
              onReset={resetZoom}
              onFit={fit}
            />
          </div>
          <AppConsole appId={appId} route={entryRoute} problems={problemsPane} />
          <DevLinkBar route={entryRoute} />
          <AppOverlays
            open={overlay}
            appId={appId}
            documents={documents}
            project={project.data}
            editorSessionId={editorSession}
            onOpen={setOverlay}
            onClose={() => setOverlay(undefined)}
          />
          <MoveScreenDialog
            screen={movingScreen}
            docs={loaded}
            plugins={pluginList}
            apply={(changeSet) => {
              applyLane(changeSet);
              void refresh();
            }}
            onRefused={setMessage}
            onClose={() => setMovingScreen(undefined)}
          />
          <Panel className="canvas-bar canvas-hint hidden px-4 text-xs text-muted-foreground lg:flex">{m.hint}</Panel>
        </div>
      </div>
      <CanvasLoading label={m.loading} shown={firstLoad} />
      {list.length === 0 && summaries.isSuccess ? (
        <div className="pointer-events-none absolute inset-0 grid place-items-center p-6">
          <Panel className="max-w-sm">
            <Empty>
              <EmptyHeader>
                <EmptyMedia variant="icon">
                  <Icon name="puzzle-piece" />
                </EmptyMedia>
                <EmptyTitle>{m.empty}</EmptyTitle>
                <EmptyDescription>{m.emptyHint}</EmptyDescription>
              </EmptyHeader>
            </Empty>
          </Panel>
        </div>
      ) : null}
      <PluginContextMenu
        at={menuAt}
        messages={m}
        onClose={() => setMenuAt(null)}
        onOpen={open}
        onDialogue={(kind) => setDialogue({ kind })}
        onExport={(box) => transfer.exportPlugin(box.id)}
        onMove={setMovingBox}
        onArchive={archiveOrRestore}
        onDelete={() => setSafety("delete")}
      />
      <MoveToDialog
        box={movingBox}
        messages={m}
        onMove={(to) => movingBox !== undefined && moveTo(movingBox, to)}
        onClose={() => setMovingBox(undefined)}
      />
      <LaneMenu
        key={lane?.edge.id}
        link={lane}
        pages={graph.pages}
        messages={m}
        onOpenScreen={openScreen}
        onRedirect={(l, route) => applyLane(redirectLink(loaded, l, route))}
        onRemove={(l) => applyLane(removeLink(loaded, l))}
        onClose={() => setLane(undefined)}
      />
      {safety !== null && one?.plugin !== undefined && (
        <PluginSafety
          appId={appId}
          plugin={one.plugin}
          mode={safety}
          onClose={() => setSafety(null)}
          onDone={() => {
            setSafety(null);
            setMessage(null);
            setSelected(new Set());
            void refresh();
          }}
          onFailed={(text) => {
            setSafety(null);
            setMessage(text);
          }}
        />
      )}
      {transfer.ui}
      {trashOpen && <TrashDialog appId={appId} onClose={() => setTrashOpen(false)} onRestored={() => void refresh()} />}
      <PluginDialogs
        dialogue={dialogue}
        messages={m}
        fromPrompt={aiMessages(i18n).fromPrompt}
        summary={one}
        taken={new Set(list.map((s) => s.plugin?.key ?? ""))}
        selectedBoxes={boxes.filter((b) => selected.has(b.id))}
        teams={teams}
        close={() => {
          mutation.reset();
          setDialogue(null);
        }}
        saving={mutation.isPending}
        refusal={mutation.isError ? withReason(m.failed, mutation.error) : undefined}
        onCreate={(name, key, describe) =>
          mutation.mutate(async () => {
            const { plugin } = await plugins.createPlugin({ appId, key, name, starter: true });
            if (describe && plugin !== undefined) {
              await navigate({
                to: "/o/$org/apps/$app/plugins/$plugin",
                params: { org: orgKey, app: appId, plugin: plugin.id },
                search: { ask: "screens" },
              });
            }
          })
        }
        onSettings={(id, name, description, tags, owningTeamId) =>
          mutation.mutate(() =>
            plugins.updatePlugin({ id, name, metadata: { description, setTags: true, tags, owningTeamId } }),
          )
        }
        onDuplicate={(id, name, key) =>
          mutation.mutate(() => plugins.duplicatePlugin({ id, name, key, session: uuidv7() }))
        }
        onEntry={makeEntry}
        onFrame={(label) => {
          const sel = boxes.filter((b) => selected.has(b.id));
          const minX = Math.min(...sel.map((b) => b.x)) - 24;
          const minY = Math.min(...sel.map((b) => b.y)) - 40;
          const maxX = Math.max(...sel.map((b) => b.x + BOX.width)) + 24;
          const maxY = Math.max(...sel.map((b) => b.y + BOX.height)) + 24;
          commit(new Map(boxes.map((b) => [b.id, { x: b.x, y: b.y }])), [
            ...frames,
            { id: uuidv7(), label, x: minX, y: minY, width: maxX - minX, height: maxY - minY },
          ]);
          setDialogue(null);
        }}
      />
    </section>
  );
}
