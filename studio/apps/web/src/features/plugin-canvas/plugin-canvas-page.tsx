// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { createClient } from "@connectrpc/connect";
import { useLingui } from "@lingui/react";
import { FunctionAdminService } from "@plux/api";
import { frameId, overflowId, type ScreenHeight } from "@plux/canvas";
import { limitDefault } from "@plux/schema";
import { Icon } from "@plux/ui";
import { useNavigate, useParams, useRouteContext, useSearch } from "@tanstack/react-router";
import { memo, type ReactElement, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";
import { shallow } from "zustand/shallow";
import { CanvasLoading, useFirstLoad } from "../../components/canvas-loading.tsx";
import { canvasViewKey, rememberedView, rememberView } from "../../lib/canvas-view-memory.ts";
import { useScopedCommands } from "../../lib/commands/index.ts";
import { useApp } from "../../lib/use-app.tsx";
import type { RouterContext } from "../../router.tsx";
import { ActionGraphHost, ComponentsSection, declaredEvents, FlowsSection } from "../action-graph/index.ts";
import {
  AssistantProvider,
  useAskAssistant,
  useAssistantState,
  useCanvasAssistant,
  useShownDocuments,
} from "../ai/index.ts";
import { useSceneTheme } from "../app-canvas/scene-theme.ts";
import { useScreenImages } from "./screen-images.ts";
import "./plugin-editor.css";
import { sizeClassOf } from "@plux/layout";
import type { Problem } from "@plux/validator";
import { useHandler, useHeldWhile, useKept, useKeptList, useMessages } from "../../lib/steady.ts";
import { useCurrentUser } from "../../lib/use-current-user.ts";
import { appCanvasMessages } from "../app-canvas/app-canvas.messages.ts";
import { CanvasStatus } from "../app-canvas/canvas-chrome.tsx";
import { GestureTracker } from "../app-canvas/use-canvas-gestures.ts";
import { type MapItem, ViewMap } from "../app-canvas/view-map.tsx";
import { DesignersHost } from "../designers/designers-host.tsx";
import type { DrawerTab } from "../devices/drawer-model.ts";
import { screenMocks } from "../devices/screen-params.ts";
import { tabEditorSession } from "../editor/document-transport.ts";
import type { EditSession } from "../editor/edit-session.ts";
import { EditorProvider, useCanEdit, useContents, useEditor, useEditSession } from "../editor/editor-provider.tsx";
import { SaveStateChip } from "../editor/save-state.tsx";
import { UndoCommands } from "../editor/undo-commands.tsx";
import { UndoManager } from "../editor/undo-stack.ts";
import { JsonEditorHost } from "../json-editor/index.ts";
import { useLibraryActions } from "../library/canvas/use-library-actions.tsx";
import { useCan } from "../library/use-library.ts";
import { L10nSessionsProvider, useAppSession, useL10nSessions } from "../localisation/index.ts";
import { readLocales } from "../localisation/l10n-model.ts";
import { useOverlayHost } from "../overlay/index.ts";
import { catalogue } from "../panels/catalogue.ts";
import { type BranchPreview, BranchPreviewContext } from "../panels/condition-panel.tsx";
import { useStoredFlag } from "../panels/dock-tabs.tsx";
import { validatorTexts } from "../panels/forms.messages.ts";
import type { FormMode } from "../panels/forms-model.ts";
import { FormPreviewContext, type FormPreviewControl } from "../panels/forms-section.tsx";
import { instanceCardMessages } from "../panels/instance-card.messages.ts";
import { type InstancePreview, InstancePreviewContext } from "../panels/instance-card.tsx";
import { LeftDock, reveal } from "../panels/left-dock.tsx";
import { listMessages } from "../panels/list-panel.messages.ts";
import { type ListPreview, ListPreviewContext } from "../panels/list-panel.tsx";
import { LocalePreviewContext } from "../panels/locale-tools.tsx";
import { modelOf } from "../panels/model.ts";
import { MotionPreviewContext } from "../panels/motion-panel.tsx";
import { panelsMessages, starterTexts } from "../panels/panels.messages.ts";
import { RightDock } from "../panels/right-dock.tsx";
import { selectIds } from "../panels/selection-model.ts";
import { StatePreviewContext } from "../panels/state-editors.tsx";
import { lockedIds } from "../panels/studio-meta.ts";
import { styleMessages } from "../panels/style.messages.ts";
import { PaintThemeContext, RuntimePinContext } from "../panels/style-editors.tsx";
import { type ThemeRoundTrip, ThemeRoundTripContext } from "../panels/theme-card.tsx";
import { TimelineOpenContext } from "../panels/timelines-section.tsx";
import { insertDropHandlers } from "../panels/use-insert-drop.ts";
import { usePendingSelect } from "../panels/use-pending-select.ts";
import { MatrixOverlay, usePreviewBar } from "../preview/preview-bar.tsx";
import { deviceProblems, wordsOnScreen } from "../problems/device-problems.ts";
import { problemNode, problemsByNode } from "../problems/problem-nodes.ts";
import { problemsMessages } from "../problems/problems.messages.ts";
import { ProblemCounts } from "../problems/problems-panel.tsx";
import { useDeviceReports } from "../problems/use-device-reports.ts";
import { usePageChecks } from "../problems/use-page-checks.ts";
import { useFunctionList, useValidation, type Validation } from "../problems/use-validation.ts";
import { browserValidator } from "../problems/validator-client.ts";
import { RustEditorHost } from "../rust-editor/index.ts";
import { SimulatorHost } from "../simulator/index.ts";
import { useStateTarget } from "../state-designer/index.ts";
import { TypesSection } from "../types/index.ts";
import { a11yMarksOf } from "./a11y-marks.ts";
import { assetUses, replaceAssetRecipe } from "./asset-uses.ts";
import { bindingMarks } from "./binding-marks.ts";
import {
  cutEdgesOf,
  flexOverflowKeyOf,
  flexOverflowProblems,
  unbuiltKeyOf,
  unbuiltProblems,
  withProblems,
} from "./canvas-problems.ts";
import { targetHas, useClipboard } from "./clipboard/use-clipboard.tsx";
import { useCopyOver } from "./clipboard/use-copy-over.ts";
import { componentsOf, type InstanceMark, instanceMarks, instanceRef } from "./component-instances.ts";
import { evaluateCondition } from "./conditions.ts";
import { ContextToolbar } from "./context-toolbar.tsx";
import { designScopes, formKey } from "./design-scope.ts";
import { DeviceBayHost } from "./device-bay-host.tsx";
import { useDeviceFonts } from "./device-fonts.ts";
import { DropThrough } from "./drop-through.tsx";
import { assetIdsByKey, dynamicAssetsOf } from "./dynamic-assets.ts";
import { ExtraOverlays } from "./extra-overlays.tsx";
import { GhostLeaveDialog } from "./ghost-dialog.tsx";
import {
  type GhostTarget,
  ghostOfHit,
  ghostStyleOf,
  placeGhosts,
  pulseSteps,
  readAppScreens,
  targetKey,
} from "./ghosts.ts";
import { useHostFonts } from "./host-fonts.ts";
import { type InlineEdit, InlineTextHost } from "./inline-text.tsx";
import type { A11yMarks, InstancesOverlay } from "./interaction-overlay.tsx";
import { overflowKeyOf } from "./l10n-marks.ts";
import { LaneDialog, type LaneTarget, useLane } from "./lane-dialog.tsx";
import { LinkLayer } from "./link-layer.tsx";
import { redirectRecipe, removeLinkRecipe } from "./links.ts";
import type { ListState } from "./list-preview.ts";
import { emptyLive, type LiveState } from "./live.ts";
import { useLiveSurface } from "./live-surface.ts";
import { dataSourcesOf, jsonOf, messagesFor, namedMocks, titledScreens } from "./look.ts";
import { animationOf, heroMatches } from "./motion.ts";
import { useMotionPlayer } from "./motion-player.ts";
import { navigationMessages } from "./navigation.messages.ts";
import { declaredParams, linkParams, setLinkParamRecipe, setTransitionRecipe, transitionOf } from "./navigation.ts";
import { resolveNodeParam } from "./node-path.ts";
import { PagePartsHost, useShownDrawers } from "./page-parts.tsx";
import { useBrands } from "./paint-theme.ts";
import { placeModel } from "./place-model.ts";
import { pluginCanvasMessages } from "./plugin-canvas.messages.ts";
import { type CanvasSearch, MAX_ZOOM_PERCENT, MIN_ZOOM_PERCENT } from "./plugin-canvas.schema.ts";
import { PluginIdentity } from "./plugin-identity.tsx";
import { documentJson, type Node as PluxNode, pageStates, readPlugin } from "./plugin-model.ts";
import { arrangeScreens, type Point } from "./positions.ts";
import type { PageSource } from "./pxl-preview.ts";
import { eventMarks, snackbarOf } from "./quick-actions.ts";
import { deviceRoot } from "./responsive.ts";
import {
  contentBounds,
  type deviceOf,
  firstViewTarget,
  fitAfterLayout,
  ghostStyle,
  type Heights,
  heightsById,
  type PlacedScreen,
  pastFrameKey,
  screenDocuments,
} from "./scene.ts";
import { type CostsOverlay, costWords, screenCosts } from "./screen-costs.ts";
import type { ScreenRequest } from "./screens-controller.tsx";
import { ScreensController } from "./screens-controller.tsx";
import { useScriptFonts } from "./script-fonts.ts";
import { canvasCommands, type StructureKind } from "./select/canvas-commands.ts";
import { type EditFn, type EditPageFn, findNode } from "./select/edits.ts";
import type { Box } from "./select/geometry.ts";
import { structureEdit } from "./select/gesture.ts";
import { handleKey } from "./select/keys.ts";
import { announce } from "./select/live-region.ts";
import { createOverlayStore } from "./select/overlay-store.ts";
import * as sel from "./select/selection.ts";
import { useSelectionStore } from "./select/store.ts";
import { indexNodes, itemIdOf, type NodeIndex, sameIndex, screenOfItem } from "./select/tree.ts";
import type { PointerTool, TargetPlaces } from "./select/use-canvas-pointer.ts";
import { useWithSessionDocs } from "./session-docs.ts";
import { snapSize } from "./spacing-handles.ts";
import { SpacingHandles } from "./spacing-handles.tsx";
import { useStatePreview, withStates } from "./state-preview.ts";
import { type CopiedStyle, styleCommands } from "./style-clipboard.ts";
import { browserSurface, type CanvasSurface, canvasPoint } from "./surface.ts";
import { TargetLabels } from "./target-labels.tsx";
import { addTokenRecipe, setTokenRecipe, tokenUsers } from "./theme-round-trip.ts";
import { TimelineStrip } from "./timeline-strip.tsx";
import {
  currentValue,
  drivenMs,
  putKeyframeRecipe,
  removeKeyframeRecipe,
  scrollViewsOf,
  setTimelineRecipe,
  type Timeline,
  timelinesOf,
} from "./timelines.ts";
import { useAssetElsewhere, useAssetNames, useProblemFixes } from "./use-asset-facts.ts";
import { useAssetsTab } from "./use-assets-tab.ts";
import { indicatorToOverlay, useCanvasInteraction } from "./use-canvas-interaction.tsx";
import { type DeviceRange, deviceRangeProblems, useDeviceRange } from "./use-device-range.ts";
import { useGhostLayer } from "./use-ghost-layer.ts";
import { useLocalePreview, usePluralSamples } from "./use-locale-preview.ts";
import { declaredNativeRoutes, useNativeRoutes, useNativeWidgets } from "./use-native-widgets.ts";
import { useAppDocuments, usePluginDocuments } from "./use-plugin-documents.ts";
import { type DesignEvaluation, usePreviewScene } from "./use-preview-scene.ts";
import { useScreenPositions } from "./use-screen-positions.ts";
import { useSizesView } from "./use-sizes-view.ts";
import { pageVariantsOf } from "./variants.ts";

/**
 * The design-time evaluation over the plugin's pages as drawn (ADR-0112): each page's file and document by page id, and
 * each component's, the app's and the plugin's, by component id, whose own expressions it evaluates too.
 */
function designEvaluation(
  evaluate: (request: string) => Promise<unknown>,
  live: readonly { readonly path: string; readonly parsed: unknown }[],
  app: readonly { readonly path: string; readonly content: Uint8Array }[] | undefined,
): DesignEvaluation {
  const pages = new Map<string, PageSource>();
  const components = new Map<string, PageSource>();
  const add = (path: string, doc: unknown) => {
    const { kind, id } = typeof doc === "object" && doc !== null ? (doc as { kind?: unknown; id?: unknown }) : {};
    if (typeof id === "string" && (kind === "page" || kind === "component")) {
      (kind === "page" ? pages : components).set(id, { file: path, doc: doc as object });
    }
  };
  for (const d of app ?? []) {
    if (d.path.endsWith(".component.json")) {
      add(d.path, documentJson(d));
    }
  }
  for (const d of live) {
    add(d.path, d.parsed);
  }
  return { evaluate, pages, components };
}

/** The screens' style: live with the Interact tool (PC-15). */
function liveStyle<T extends object>(style: T, tool: PointerTool): T {
  return tool === "interact" ? { ...style, live: true } : style;
}

/** Pulses a screen's frame for two seconds, as a screen a link opened (PC-15). */
function pulseScreen(
  surface: CanvasSurface | null,
  target: PlacedScreen | undefined,
  height: number,
  width: number,
  timers: ReturnType<typeof setTimeout>[],
): void {
  if (surface === null || target === undefined) {
    return;
  }
  const rect = { l: target.at.x, t: target.at.y, r: target.at.x + width, b: target.at.y + height };
  for (const step of pulseSteps(`pulse:${frameId(target.id)}`, rect, ghostStyle.pulse)) {
    timers.push(setTimeout(() => surface.patch?.(step.ops), step.at));
  }
}

const NO_DIMENSIONS: Readonly<Record<string, number>> = Object.freeze({});

/** The theme's dimension tokens in pixels (`space.md`), as the canvas paints with them. */
const dimensionsOf = (paint: { readonly dimensions?: Readonly<Record<string, number>> }) =>
  paint.dimensions ?? NO_DIMENSIONS;

/** A resize snaps to a dimension token within 4 screen pixels, else to a whole pixel (PC-18). */
function sizeSnapper(
  paint: { readonly dimensions?: Readonly<Record<string, number>> },
  surface: () => CanvasSurface | null,
): (value: number) => number {
  return (v) => snapSize(v, dimensionsOf(paint), 4 / (surface()?.viewport.zoom ?? 1));
}

/** The next request to show a pane of the inspector: a new number, so the same pane opens again. */
const tabRequest = (tab: string, r: { readonly n: number } | undefined) => ({ tab, n: (r?.n ?? 0) + 1 });

/** The node `id` of the screen that holds it. */
function nodeIn(
  screens: readonly PlacedScreen[],
  screenOf: ReadonlyMap<string, string>,
  id: string,
): PluxNode | undefined {
  const root = screens.find((s) => s.id === screenOf.get(id))?.root;
  const found = root === undefined ? null : findNode(root, id);
  return found === null ? undefined : (found.node as unknown as PluxNode);
}

/** The id of a parsed page document. */
const pageIdOf = (parsed: unknown): string | undefined =>
  typeof parsed === "object" && parsed !== null && typeof (parsed as { id?: unknown }).id === "string"
    ? (parsed as { id: string }).id
    : undefined;

/** The selected widget, when one widget of `page` is selected, for a new keyframe (PC-30). */
function timelineSelection(
  ids: readonly string[],
  screens: readonly PlacedScreen[],
  page: string,
): { id: string; type?: string; props: Record<string, unknown> } | undefined {
  const root = screens.find((s) => s.id === page)?.root;
  const [id] = ids;
  const node = id === undefined || ids.length > 1 || root === undefined ? undefined : findNode(root, id)?.node;
  if (node === undefined || id === undefined) {
    return undefined;
  }
  const n = node as { type?: unknown; props?: unknown };
  const props = typeof n.props === "object" && n.props !== null ? (n.props as Record<string, unknown>) : {};
  return { id, ...(typeof n.type === "string" ? { type: n.type } : {}), props };
}

/** The open timeline's strip over the canvas (PC-30), editing its page; nothing while none is open. */
function CanvasTimeline(p: {
  readonly timeline: Timeline | undefined;
  readonly page: { readonly path: string } | undefined;
  readonly scrubbed: { readonly page: string; readonly ms: number } | undefined;
  readonly setMs: (ms: number) => void;
  readonly canEdit: boolean;
  readonly names: ReadonlyMap<string, string>;
  readonly selection: readonly string[];
  readonly screens: readonly PlacedScreen[];
  readonly edit: (path: string, recipe: (page: Record<string, unknown>) => void) => void;
  readonly onClose: () => void;
}): ReactElement | null {
  const { timeline, page, scrubbed } = p;
  if (timeline === undefined || page === undefined || scrubbed === undefined) {
    return null;
  }
  const root = p.screens.find((x) => x.id === scrubbed.page)?.root;
  return (
    <TimelineStrip
      timeline={timeline}
      ms={scrubbed.ms}
      setMs={p.setMs}
      canEdit={p.canEdit}
      nameOf={(id) => p.names.get(id) ?? id}
      selected={timelineSelection(p.selection, p.screens, scrubbed.page)}
      scrollViews={scrollViewsOf(root)}
      set={(key, value) => p.edit(page.path, setTimelineRecipe(timeline.id, key, value))}
      putKeyframe={(node, prop, value) =>
        p.edit(
          page.path,
          putKeyframeRecipe(timeline.id, node, prop, Math.round(scrubbed.ms), value, currentValue(root, node, prop)),
        )
      }
      removeKeyframe={(node, prop, at) => p.edit(page.path, removeKeyframeRecipe(timeline.id, node, prop, at))}
      onClose={p.onClose}
    />
  );
}

/** Node `id` of whichever screen holds it. */
function nodeAcross(screens: readonly PlacedScreen[], id: string): unknown {
  for (const s of screens) {
    const found = s.root === undefined ? null : findNode(s.root, id);
    if (found !== null) {
      return found.node;
    }
  }
  return undefined;
}

/** The hint shown while the Interact tool is on. */
function LiveHint({ on, text }: { readonly on: boolean; readonly text: string }) {
  return on ? (
    <output className="pc-live-hint">
      <Icon name="play" />
      {text}
    </output>
  ) : null;
}

/** The size of the device frame the screens are drawn in. */
type Device = ReturnType<typeof deviceOf>;

/** The zoom factor of a wheel step with Ctrl or Cmd, kept within the zoom range (10–400 %). */
function wheelFactor(zoom: number, deltaY: number): number {
  const next = Math.min(MAX_ZOOM_PERCENT / 100, Math.max(MIN_ZOOM_PERCENT / 100, zoom * Math.exp(-deltaY / 200)));
  return next / zoom;
}

/**
 * One wheel step: with Ctrl or Cmd (a trackpad pinch) a zoom about the pointer, else a pan — a mouse wheel with Shift
 * scrolls sideways, a trackpad gives both deltas itself. A burst of steps is one gesture for the worker (M-12).
 */
function wheelStep(surface: CanvasSurface, tracker: GestureTracker, canvas: HTMLCanvasElement, e: WheelEvent): void {
  if (e.ctrlKey || e.metaKey) {
    tracker.wheel(surface, "zoom");
    const p = canvasPoint(canvas.getBoundingClientRect(), e.clientX, e.clientY);
    surface.zoomAbout(wheelFactor(surface.viewport.zoom, e.deltaY), p.x, p.y);
    return;
  }
  tracker.wheel(surface, "pan");
  const sideways = e.shiftKey && e.deltaX === 0;
  surface.pan(sideways ? -e.deltaY : -e.deltaX, sideways ? 0 : -e.deltaY);
}

/** The part of the canvas the docks and the top bar leave free, in canvas pixels. */
function freeArea(canvas: HTMLCanvasElement, width: number, height: number) {
  const r = canvas.getBoundingClientRect();
  const stage = canvas.parentElement;
  const docks = [".plugin-dock-start", ".plugin-dock-end"].flatMap((q) => {
    const d = stage?.querySelector(q)?.getBoundingClientRect();
    return d === undefined || d.width === 0 ? [] : [d];
  });
  const middle = r.left + width / 2;
  const left = Math.max(0, ...docks.filter((d) => d.right <= middle).map((d) => d.right - r.left));
  const right = Math.min(width, ...docks.filter((d) => d.left >= middle).map((d) => d.left - r.left));
  const top = Math.max(0, ...docks.map((d) => d.top - r.top));
  // The console bar along the foot covers the canvas under it: the screens' room ends where it starts.
  const bar = stage?.querySelector(".dev-console-bar")?.getBoundingClientRect();
  const bottom = bar === undefined || bar.height === 0 ? height : Math.min(height, bar.top - r.top);
  // Canvas pixels, which the canvas never mirrors: its free room is measured by physical side.
  const [end, foot] = [right > left ? right : width, bottom > height / 2 ? bottom : height];
  return { left, right: end, top: top < height / 2 ? top : 0, bottom: foot };
}

/** Room left under a screen for the line the canvas draws below it (its node count). */
const CAPTION_ROOM = 28;

/** The least zoom the first view goes down to: the screens' frames and titles still read as screens (#223). */
const COMFORT_ZOOM = 0.15;

/**
 * The first view (STU-067, #223, ADR-0103 as amended 2026-11-22): every screen's frame in the room the docks leave,
 * at most 100 %; when they would need less than `COMFORT_ZOOM`, as many as fit at that zoom, centred on the screens'
 * middle. A screen's content running on below its frame does not count, so a long page does not shrink the view. The
 * URL's view wins when it names one; Fit fits everything on demand.
 */
function fitView(
  surface: CanvasSurface,
  canvas: HTMLCanvasElement,
  screens: readonly PlacedScreen[],
  laidOut: Heights,
  s: { x?: number; y?: number; z?: number },
  device: Device,
  targets: TargetsAt,
): void {
  const width = canvas.clientWidth || window.innerWidth;
  const height = canvas.clientHeight || window.innerHeight;
  const b = contentBounds(screens, laidOut, device);
  const zoom = s.z !== undefined ? s.z / 100 : 1;
  if (s.x !== undefined || s.y !== undefined) {
    const cx = s.x ?? (b.l + b.r) / 2;
    const cy = s.y ?? (b.t + b.b) / 2;
    surface.setViewport(cx - width / 2 / zoom, cy - height / 2 / zoom, zoom);
    return;
  }
  const free = freeArea(canvas, width, height);
  const frames = withTargets(contentBounds(screens, new Map(), device), targets);
  const roomW = free.right - free.left - 2 * FIRST_MARGIN;
  const roomH = free.bottom - free.top - CAPTION_ROOM - 2 * FIRST_MARGIN;
  const fits = Math.min(roomW / (frames.r - frames.l), roomH / (frames.b - frames.t));
  const first = s.z !== undefined ? zoom : Math.min(1, Math.max(COMFORT_ZOOM, Number.isFinite(fits) ? fits : 1));
  const x = (frames.l + frames.r) / 2 - (free.left + (free.right - free.left) / 2) / first;
  const y = (frames.t + frames.b) / 2 - (free.top + (free.bottom - free.top - CAPTION_ROOM) / 2) / first;
  surface.setViewport(x, y, first);
}

/** The key under which this tab keeps the plugin canvas's view (#249). */
function pluginViewKey(params: { readonly org?: string; readonly app?: string; readonly plugin?: string }): string {
  return canvasViewKey(params.org ?? "", params.app ?? "", params.plugin ?? "");
}

/** Room left around the screens in the first view, in CSS pixels. */
const FIRST_MARGIN = 48;

/**
 * The last finished check of the plugin, standing while the next one runs, as the problem counts keep it: otherwise
 * every edit blinked the widgets' problem marks and the overview's counts to nothing until the new result came.
 * Another plugin opened in the same page starts with nothing rather than the last plugin's result.
 */
function useLastCheck<V extends { readonly state: string }>(
  validation: V,
  plugin: string | undefined,
): Extract<V, { state: "done" }> | undefined {
  const last = useRef<{ plugin: string | undefined; done: Extract<V, { state: "done" }> } | undefined>(undefined);
  if (validation.state === "done") {
    last.current = { plugin, done: validation as Extract<V, { state: "done" }> };
  }
  return last.current?.plugin === plugin ? last.current?.done : undefined;
}

/** Brings a screen into view at the current zoom, when it is picked in the top bar. */
function centreOn(
  surface: CanvasSurface | null,
  canvas: HTMLCanvasElement | null,
  target: PlacedScreen | undefined,
  laidOut: Heights,
  device: Device,
): void {
  if (surface === null || canvas === null || target === undefined) {
    return;
  }
  const z = surface.viewport.zoom;
  const h = Math.max(device.height, laidOut.get(target.id) ?? 0);
  surface.setViewport(
    target.at.x + device.width / 2 - canvas.clientWidth / 2 / z,
    target.at.y + h / 2 - canvas.clientHeight / 2 / z,
    z,
  );
}

/** The screen being worked on: the selection's, else the entry screen, else the first. */
function workedOn(
  shown: readonly PlacedScreen[],
  selected: string | undefined,
  entry: string | undefined,
): PlacedScreen | undefined {
  return shown.find((s) => s.id === selected) ?? shown.find((s) => s.id === entry) ?? shown[0];
}

/** How wide the canvas draws a screen to compare it with a device screenshot (PC-38). */
const COMPARE_WIDTH = 720;
/** How long a comparison waits for the canvas to lay its screens out again after the look changed, in milliseconds. */
const COMPARE_SETTLE_MS = 400;

/** How long the view must rest before its place is written to the URL and remembered (#214). */
const VIEW_SETTLE_MS = 200;

/** No findings, as one list: a new one per render would render what shows them. */
const NO_PROBLEMS: readonly Problem[] = [];

/** The same document of the plugin saying the same, whatever its saved copy is. */
const sameDocument = (
  a: { readonly path: string; readonly kind: string; readonly parsed: unknown },
  b: { readonly path: string; readonly kind: string; readonly parsed: unknown },
): boolean => a.path === b.path && a.kind === b.kind && a.parsed === b.parsed;

/** The same screen at the same place with the same content. */
const sameScreen = (a: PlacedScreen, b: PlacedScreen): boolean =>
  a.at.x === b.at.x && a.at.y === b.at.y && shallow({ ...a, at: null }, { ...b, at: null });

/** The same instances marked the same. */
const sameMarks = (a: ReadonlyMap<string, InstanceMark>, b: ReadonlyMap<string, InstanceMark>): boolean =>
  a.size === b.size && [...a].every(([id, mark]) => shallow(mark, b.get(id)));

const sameEvents = (a: ReadonlyMap<string, readonly string[]>, b: ReadonlyMap<string, readonly string[]>): boolean =>
  a.size === b.size && [...a].every(([id, events]) => shallow(events, b.get(id)));

/** The next request to open the console on Problems: a new number, so the same tab opens again. */
const problemsRequest = (r: { readonly n: number } | undefined) => ({ tab: "problems" as const, n: (r?.n ?? 0) + 1 });

/** The end of the plugin canvas's top bar: the selection, the save state, the problem counts and the theme switch. */
const PluginStatus = memo(function PluginStatus(props: {
  readonly ids: readonly string[];
  readonly index: NodeIndex;
  readonly validation: Validation;
  readonly onProblems: () => void;
}) {
  const { i18n } = useLingui();
  // A component instance has no widget type: it is named after its component (PC-37).
  const instances = useContext(InstancePreviewContext);
  const nameOf = (id: string) => props.index.type.get(id) ?? instances?.markOf(id)?.name ?? "";
  return (
    <CanvasStatus>
      <output aria-live="polite" className="canvas-status-text">
        {selectionText(props.ids, nameOf, pluginCanvasMessages(i18n), panelsMessages(i18n))}
      </output>
      <SaveStateChip />
      <ProblemCounts validation={props.validation} onOpen={props.onProblems} />
    </CanvasStatus>
  );
});

/** The top bar's line about the selection: nothing, one widget by its type, or how many. */
function selectionText(
  ids: readonly string[],
  nameOf: (id: string) => string,
  m: ReturnType<typeof pluginCanvasMessages>,
  pm: ReturnType<typeof panelsMessages>,
): string {
  if (ids.length === 0) {
    return m.nothingSelected;
  }
  return ids.length === 1 ? m.oneSelected(nameOf(ids[0] ?? "")) : pm.selectedCount(ids.length);
}

/**
 * The box under the pointer whose arrows light up (#240): the screen of the topmost item that belongs to one — its
 * frame, title or a widget in it (`<screen>/<node>`) — or a target box; none over the empty canvas.
 */
function boxUnder(hits: readonly string[], ghosts: readonly GhostTarget[]): string | null {
  const ghost = ghostOfHit(hits, ghosts);
  if (ghost !== undefined) {
    return ghost.id;
  }
  for (const hit of hits) {
    const framed = screenOfItem(hit);
    if (framed !== undefined) {
      return framed;
    }
    const slash = hit.indexOf("/");
    if (slash > 0 && !hit.startsWith("ghost-node/") && !hit.startsWith("arrow:")) {
      return hit.slice(0, slash);
    }
  }
  return null;
}

/**
 * The screens as the canvas draws them while a text is edited in place (#242): that text in a transparent colour, so it
 * keeps its place and size in the layout but the field over it is the only copy the person sees.
 */
export function withTextHidden(screens: readonly PlacedScreen[], editing: InlineEdit | null): readonly PlacedScreen[] {
  if (editing === null) {
    return screens;
  }
  return screens.map((s) =>
    s.id !== editing.screen || s.root === undefined ? s : { ...s, root: transparentText(s.root, editing.id) },
  );
}

/** `node` with the text `id` drawn transparent; untouched branches keep their identity. */
function transparentText(node: PluxNode, id: string): PluxNode {
  if (node.id === id) {
    const props = (node.props ?? {}) as Record<string, unknown>;
    const style = typeof props["style"] === "object" && props["style"] !== null ? props["style"] : {};
    // The node type names only `data`; a widget's props hold its style beside it.
    const hidden: Record<string, unknown> = { ...props, style: { ...style, color: "#00000000" } };
    return { ...node, props: hidden };
  }
  let changed = false;
  const children = node.children?.map((c) => {
    const next = transparentText(c, id);
    changed ||= next !== c;
    return next;
  });
  const slots =
    node.slots === undefined
      ? undefined
      : Object.fromEntries(
          Object.entries(node.slots).map(([k, c]) => {
            const next = transparentText(c, id);
            changed ||= next !== c;
            return [k, next];
          }),
        );
  return changed
    ? { ...node, ...(children === undefined ? {} : { children }), ...(slots === undefined ? {} : { slots }) }
    : node;
}

/**
 * The places of the boxes of the screens and routes the plugin links to (#228): a drag moves one, its drop saves it;
 * and every save of the screens' places keeps the current targets' saved places (`placeTargets`), which a save of the
 * screens alone would drop. A target's drop saves only the places already saved, so screens without one stay arranged.
 */
function useTargetPlaces(
  ghostLayer: ReturnType<typeof useGhostLayer>,
  positions: ReturnType<typeof useScreenPositions>,
  screens: readonly PlacedScreen[],
  canEdit: boolean,
): { placeTargets: ReturnType<typeof useScreenPositions>; targetPlaces: TargetPlaces | undefined } {
  const keys = useMemo(() => new Set(ghostLayer.graph.targets.map(targetKey)), [ghostLayer.graph.targets]);
  const own = useMemo(() => new Set(screens.map((x) => x.id)), [screens]);
  const kept = useCallback(
    (keep: (key: string) => boolean) => new Map([...(positions.positions ?? new Map())].filter(([k]) => keep(k))),
    [positions.positions],
  );
  const placeTargets = useMemo(
    () => ({
      ...positions,
      commit: (moved: ReadonlyMap<string, Point>) => positions.commit(new Map([...kept((k) => keys.has(k)), ...moved])),
    }),
    [positions, kept, keys],
  );
  const { placed, previewTarget } = ghostLayer;
  const targetPlaces = useMemo<TargetPlaces | undefined>(
    () =>
      canEdit
        ? {
            under: (hits) => {
              const g = ghostOfHit(hits, placed);
              const at = g === undefined ? undefined : placed.find((p) => p.id === g.id);
              return at === undefined ? undefined : { key: targetKey(at), at: { x: at.x, y: at.y } };
            },
            preview: previewTarget,
            commit: (key, at) => {
              positions.commit(new Map([...kept((k) => own.has(k) || keys.has(k)), [key, at]]));
            },
          }
        : undefined,
    [canEdit, placed, previewTarget, positions, kept, own, keys],
  );
  return { placeTargets, targetPlaces };
}

/** The heights a plugin's unsaved screens are arranged with on a device, kept from its first layout (#241). */
function useArrangedHeights(
  plugin: string | undefined,
  device: { readonly width: number; readonly height: number },
): { key: string; heights: Heights | undefined; keep: (key: string, heights: Heights) => void } {
  const [arranged, setArranged] = useState<{ readonly key: string; readonly heights: Heights } | null>(null);
  const key = `${plugin ?? ""}:${device.width}x${device.height}`;
  const keep = useCallback((k: string, heights: Heights) => setArranged({ key: k, heights }), []);
  return { key, heights: arranged?.key === key ? arranged.heights : undefined, keep };
}

/**
 * The screens' bounds grown by the boxes of the screens and routes they link to outside the plugin (#224), placed
 * beside them as the ghost layer places them: fitting everything frames where the arrows go too.
 */
/** The targets of the plugin's links, and the canvas document's saved places (theirs among them, #228). */
interface TargetsAt {
  readonly list: readonly GhostTarget[];
  readonly saved: ReadonlyMap<string, Point> | undefined;
}

function withTargets(b: ReturnType<typeof contentBounds>, targets: TargetsAt): ReturnType<typeof contentBounds> {
  const out = { ...b };
  for (const g of placeGhosts(targets.list, b.r, b.t, targets.saved)) {
    out.l = Math.min(out.l, g.x);
    out.t = Math.min(out.t, g.y);
    out.r = Math.max(out.r, g.x + g.w);
    out.b = Math.max(out.b, g.y + g.h);
  }
  return out;
}

/** Fit: every laid-out screen, and the targets of its links, in view, at most 100 % (STU-067). */
function fitAll(
  surface: CanvasSurface,
  canvas: HTMLCanvasElement,
  screens: readonly PlacedScreen[],
  laidOut: Heights,
  device: Device,
  targets: TargetsAt,
): void {
  const width = canvas.clientWidth || window.innerWidth;
  const height = canvas.clientHeight || window.innerHeight;
  const b = withTargets(contentBounds(screens, laidOut, device), targets);
  // In the room the docks and the console leave, as the first view: under a dock the targets would be out of sight.
  const free = freeArea(canvas, width, height);
  const roomW = free.right - free.left;
  const roomH = free.bottom - free.top;
  const zoom = Math.min(
    1,
    Math.max(MIN_ZOOM_PERCENT / 100, Math.min(roomW / (b.r - b.l + 160), roomH / (b.b - b.t + 160))),
  );
  const x = (b.l + b.r) / 2 - (free.left + roomW / 2) / zoom;
  const y = (b.t + b.b) / 2 - (free.top + roomH / 2) / zoom;
  surface.setViewport(x, y, zoom);
}

/** C2: the plugin canvas with selection (S2.5); edits stay blocked until the editor reports \`canEdit\` (S2.3). */
/** The tab's sessionStorage, or undefined where the browser blocks it. It holds only the editor-session ID. */
function tabStorage(): Storage | undefined {
  try {
    return globalThis.sessionStorage;
  } catch {
    return undefined;
  }
}

/** Hands the plugin's edit pipeline to an observer (tests); renders nothing. */
function ObserveEditor({ observe }: { readonly observe: (edit: EditSession) => void }): null {
  const edit = useEditSession();
  useEffect(() => {
    observe(edit);
  }, [observe, edit]);
  return null;
}

/** Follows a change of the page's size: the surface draws the view at the page's size (the canvas element is the view). */
function followPage(page: HTMLElement, surface: CanvasSurface): ResizeObserver | undefined {
  if (typeof ResizeObserver === "undefined") {
    return undefined;
  }
  let size = `${page.clientWidth}x${page.clientHeight}`;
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

export function PluginCanvasPage() {
  const params = useParams({ strict: false }) as { app?: string; plugin?: string };
  const docs = usePluginDocuments(params.app ?? "", params.plugin ?? "");
  const { observeEditor } = useRouteContext({ strict: false }) as Pick<RouterContext, "observeEditor">;
  const stack = params.plugin ?? "";
  const appDocs = useAppDocuments(params.app ?? "");
  // One undo stack per plugin (F3); edit.undo and edit.redo act on it while this page is open.
  // Undo is blocked while the editor is read-only or lost its lock (F3); UndoCommands keeps this current.
  const canEdit = useRef(true);
  const [undo] = useState(
    () =>
      new UndoManager({
        depth: limitDefault("studio.undoDepth"),
        blocked: () => (canEdit.current ? undefined : "read-only"),
      }),
  );
  const [editorSessionId] = useState(() => tabEditorSession(tabStorage()));
  // Without plugin.edit the editor is read-only, as its undo and screen commands are (GOV-002, build log row 343);
  // while the person is read, the server's answer to a save decides.
  const user = useCurrentUser();
  const mayEdit = user.data === undefined || user.data.permissions.includes("plugin.edit");
  return (
    <EditorProvider
      appId={params.app ?? ""}
      pluginId={stack}
      canEdit={mayEdit}
      documents={docs.data}
      undo={undo}
      editorSessionId={editorSessionId}
    >
      {observeEditor !== undefined && <ObserveEditor observe={observeEditor} />}
      {/* Around all that shows or edits the documents: while it shows proposed changes, nothing is edited (AI-005). */}
      <AssistantProvider appId={params.app ?? ""} pluginId={stack}>
        <UndoCommands undo={undo} stack={stack} canEdit={canEdit} scope="plugin-undo" permission="plugin.edit" />
        <L10nSessionsProvider appId={params.app ?? ""} documents={appDocs.data}>
          <PluginCanvasView docs={docs} editorSessionId={editorSessionId} />
        </L10nSessionsProvider>
      </AssistantProvider>
    </EditorProvider>
  );
}

function PluginCanvasView({
  docs,
  editorSessionId,
}: {
  docs: ReturnType<typeof usePluginDocuments>;
  editorSessionId: string;
}) {
  const { i18n } = useLingui();
  const m = useMessages(pluginCanvasMessages);
  const params = useParams({ strict: false }) as { org?: string; app?: string; plugin?: string };
  const { app: appId = "", plugin: pluginId = "" } = params;
  const assets = useAssetsTab(editorSessionId);
  const search = useSearch({ strict: false }) as {
    x?: number;
    y?: number;
    z?: number;
    focus?: string;
    node?: string;
    ask?: NonNullable<CanvasSearch["ask"]>;
  };
  const navigate = useNavigate();
  const { createSurface = browserSurface, createValidator = browserValidator } = useRouteContext({
    strict: false,
  }) as Pick<RouterContext, "createSurface" | "createValidator">;
  const appDocs = useAppDocuments(appId);
  // The documents as the canvas shows them: with the assistant's changes while they are previewed (AI-005, AI-006).
  const shownDocs = useShownDocuments(docs.data, pluginId);
  const shownAppDocs = useShownDocuments(appDocs.data);
  const { session: app } = useApp();
  const hostFonts = useHostFonts(params.app);
  const deviceFonts = useDeviceFonts(params.app);
  const scriptFonts = useScriptFonts(params.app);
  const tests = useMemo(() => createClient(FunctionAdminService, app.transport), [app.transport]);
  const nativeWidgets = useNativeWidgets(appId);
  const assetNames = useAssetNames(params.app);
  const functionList = useFunctionList();
  // A page the assistant is still writing is checked once it is written.
  const writing = useAssistantState((s) => s.phase === "running");
  const checkedAppDocs = useHeldWhile(writing, shownAppDocs);
  const checkedDocs = useHeldWhile(writing, shownDocs);
  const loaded = useValidation(createValidator, checkedAppDocs, checkedDocs, assetNames, functionList);
  const stateTarget = useStateTarget(shownDocs, shownAppDocs);
  const contents = useContents();
  const parsed = useMemo(() => (shownDocs ?? []).map((d) => ({ ...d, parsed: documentJson(d) })), [shownDocs]);
  // The editor's documents, unsaved edits included, over the server's (STU-121); untouched documents keep
  // their parsed objects, so the canvas lays out again only the screens whose root changed. A save that lands changes
  // the server's copies and not what is drawn: the list stays the same, and nothing is worked out again for it.
  const live = useKeptList(
    useMemo(
      () => parsed.map((d) => (contents[d.path] === undefined ? d : { ...d, parsed: contents[d.path] })),
      [parsed, contents],
    ),
    sameDocument,
  );
  // Each page checked in full — semantic and policy checks, budgets, expensive animations — and again after an edit:
  // the counts, the Problems panel and the problems pinned to widgets show them (PC-34, SCH-040).
  const pageChecks = usePageChecks(loaded, useHeldWhile(writing, live));
  // And what the canvas's own layout found: the widgets it could not draw as a device does (#80), and the Rows and
  // Columns it cut at their box's edge in the frame it laid them out in (build log row 423).
  const [unbuiltKey, setUnbuiltKey] = useState("");
  const [cut, setCut] = useState<{ readonly key: string; readonly width: number; readonly height: number }>({
    key: "",
    width: 0,
    height: 0,
  });
  // The Rows and Columns cut across the device range (build log row 453): one problem per widget and side, naming the
  // devices and text scales it happens on, in place of the frame's own once the first check has answered.
  const [range, setRange] = useState<DeviceRange | null>(null);
  // And what a paired device reported of the same (build log row 423): one per node, the latest, for the session and
  // the page's draft they were made on.
  const devices = useDeviceReports(live);
  const validation = useMemo(() => {
    const m = pluginCanvasMessages(i18n);
    const pm = problemsMessages(i18n);
    const cutWords = (widget: string, side: string, pixels: number) =>
      m.flexOverflow(widget, side, pixels, cut.width, cut.height);
    return withProblems(pageChecks, [
      ...unbuiltProblems(unbuiltKey, live, m.unbuiltWidget, {
        failsInDebug: m.unboundedFlex,
        unsized: m.unsizedWidget,
      }),
      ...(range === null ? flexOverflowProblems(cut.key, live, cutWords) : deviceRangeProblems(range, live, i18n)),
      ...deviceProblems(
        devices.reports,
        devices.names,
        wordsOnScreen(
          { placed: pm.deviceOverflow, unplaced: pm.deviceOverflowUnplaced },
          { placed: pm.deviceOverflowOn, unplaced: pm.deviceOverflowUnplacedOn },
          i18n.locale,
        ),
      ),
    ]);
  }, [pageChecks, unbuiltKey, cut, range, devices.reports, devices.names, live, i18n]);
  const cuts = useMemo(() => cutEdgesOf(cut.key), [cut.key]);
  const checked = useLastCheck(validation, params.plugin);
  const problems = useKeptList(checked?.problems ?? NO_PROBLEMS);
  // The PXL engine evaluates the screens' expressions with design-time values (ADR-0112), on the documents as drawn.
  const evaluate = loaded.state === "done" ? loaded.evaluate : undefined;
  const evaluation = useMemo(
    () => (evaluate === undefined ? undefined : designEvaluation(evaluate, live, shownAppDocs)),
    [evaluate, live, shownAppDocs],
  );
  const sources = useMemo(() => dataSourcesOf(shownDocs ?? []), [shownDocs]);
  const brands = useBrands(shownAppDocs);
  // The screens are drawn with the translations as the localisation session holds them, unsaved edits included.
  // The app's theme and settings as the canvas's own theme editors leave them, unsaved edits included (PC-35).
  const appSession = useAppSession();
  const l10nSessions = useL10nSessions();
  const drawnAppDocs = useWithSessionDocs(
    useWithSessionDocs(shownAppDocs, l10nSessions?.messages),
    appSession?.session,
  );
  // The Properties pickers offer the app's theme tokens and translation keys, a key added on this canvas included.
  const pickerDocs = useWithSessionDocs(drawnAppDocs, l10nSessions?.keys);
  const sourceIds = useMemo(() => sources.map((x) => x.id), [sources]);
  const sourceNames = useMemo(() => Object.fromEntries(sources.map((x) => [x.id, x.name])), [sources]);
  // The screens are previewed in the app's own locales (I18N-002, PC-32).
  const appLocales = useMemo(() => readLocales(jsonOf(shownAppDocs ?? [], "app")[0])?.supported ?? [], [shownAppDocs]);
  // The app's oldest runtime: the editors write only what it understands (WGT-004).
  const runtimePin = useMemo(() => {
    const pin = jsonOf(shownAppDocs ?? [], "app")[0]?.["minRuntimeVersion"];
    return typeof pin === "string" ? pin : undefined;
  }, [shownAppDocs]);
  const { look, bar, switcher, matrix, closeMatrix, openMatrix, matchDevice } = usePreviewBar(
    params.app,
    sourceIds,
    brands,
    sourceNames,
    appLocales,
  );
  // The device the screens are drawn in (STU-057, PC-11): the frame chosen in the action bar, in its orientation.
  const device = useMemo<Device>(
    () => ({ width: look.device.width, height: look.device.height }),
    [look.device.width, look.device.height],
  );
  // A translated title reads in the previewed locale, as the screen itself does.
  const screenPositions = useScreenPositions(shownDocs, useCanEdit());
  // Screens without a saved place are arranged once with the heights of the first layout (#241), so a screen taller
  // than the device does not overlap the one below, and they stay put while the screens' content changes.
  const { key: arrangeKey, heights: arrangedHeights, keep: setArranged } = useArrangedHeights(params.plugin, device);
  const placed = useMemo(
    () =>
      shownDocs === undefined
        ? []
        : placeModel(live, screenPositions.positions, { width: device.width, height: device.height }, arrangedHeights),
    [shownDocs, live, screenPositions.positions, device.width, device.height, arrangedHeights],
  );
  const placeInputs = useRef({ live, positions: screenPositions.positions, arrangeKey });
  placeInputs.current = { live, positions: screenPositions.positions, arrangeKey };
  const titleMessages = useMemo(
    () => messagesFor([...(drawnAppDocs ?? []), ...(shownDocs ?? [])], look),
    [drawnAppDocs, shownDocs, look],
  );
  // A screen an edit did not touch stays the same object, so its header and what lists it are not rendered again.
  const screens = useKeptList(
    useMemo(() => titledScreens(placed, titleMessages), [placed, titleMessages]),
    sameScreen,
  );
  // A page experiment's variant pages keep their page's title; the picker names them by their experiment (row 329).
  const pageVariants = useMemo(() => pageVariantsOf(shownAppDocs), [shownAppDocs]);
  // Each screen's header bar marks the plugin's entry (PC-11, MR-2).
  const entryId = useMemo(() => (shownDocs === undefined ? undefined : readPlugin(shownDocs).entryPage), [shownDocs]);
  // The tool is the page's: with Interact the screens are live (PC-15), and their live values are drawn.
  const [tool, setTool] = useState<PointerTool>("select");
  const [liveValues, setLive] = useState<LiveState>(emptyLive);
  const [inlineEdit, setInlineEdit] = useState<InlineEdit | null>(null);
  const [dockTab, setDockTab] = useState<{ readonly tab: string; readonly n: number } | undefined>();
  const openAssistant = useCallback(() => setDockTab((r) => tabRequest("assistant", r)), []);
  const askAi = useAskAssistant(openAssistant);
  // A drawer is drawn open when the user shows it or the selection is inside it (PC-12).
  const picked = useEditor((st) => st.selection);
  const shownRoots = useMemo(() => screens.map((s) => s.root), [screens]);
  const { drawers: openDrawers, toggle } = useShownDrawers(shownRoots, picked.ids);
  const drawers = useKept(openDrawers);
  const toggleDrawer = useHandler(toggle);
  // The state the inspector edits is drawn on the selection (PC-21).
  const statePreview = useStatePreview(picked.ids);
  const drawnLive = useMemo(
    () => withStates(liveValues, picked.ids, statePreview.state),
    [liveValues, picked.ids, statePreview.state],
  );
  // The Accessibility view (PC-31): focus order, small touch targets and low-contrast texts marked on the screens.
  // The canvas's views a person keeps from one visit to the next (#216): the accessibility marks and every widget's
  // badges, both off at first.
  const [a11yView, setA11yView] = useStoredFlag("plux.canvas.a11y", false);
  const [allBadges, setAllBadges] = useStoredFlag("plux.canvas.badges", false);
  // The Localisation view (PC-32): missing, untranslated and overflowing texts marked; plural samples by node.
  const [l10nView, setL10nView] = useState(false);
  // The Size classes view (PC-33): each screen's size class, and the widgets that change with it or cross a fold.
  const [sizesView, setSizesView] = useState(false);
  const [overflowKey, setOverflowKey] = useState("");
  const pluralSamples = usePluralSamples();
  // A widget's enter or exit transition played on the canvas (PC-29).
  const motion = useMotionPlayer();
  // A page's timeline open on the canvas, and its playhead (PC-30).
  const [openTimeline, setOpenTimeline] = useState<{ readonly page: string; readonly id: string } | undefined>();
  const [timelineMs, setTimelineMs] = useState(0);
  const timelinePage = useMemo(
    () =>
      openTimeline === undefined
        ? undefined
        : live.find((d) => d.kind === "page" && pageIdOf(d.parsed) === openTimeline.page),
    [openTimeline, live],
  );
  const timeline = useMemo(
    () => timelinesOf(timelinePage?.parsed).find((t) => t.id === openTimeline?.id),
    [timelinePage, openTimeline],
  );
  // A timeline driven by a scroll view follows its live scroll offset (ANI-006).
  const scrubbed = useMemo(() => {
    if (timeline === undefined || openTimeline === undefined) {
      return undefined;
    }
    const offset = timeline.driver === undefined ? undefined : liveValues.scroll.get(timeline.driver.node);
    return { page: openTimeline.page, timeline, ms: offset === undefined ? timelineMs : drivenMs(timeline, offset) };
  }, [timeline, openTimeline, timelineMs, liveValues.scroll]);
  const openTimelineOn = useCallback((page: string, id: string) => {
    setTimelineMs(0);
    setOpenTimeline({ page, id });
  }, []);
  // A selected widget that shows a snackbar draws it on its screen (PC-27).
  const snackOwner = useMemo(() => {
    const [id] = picked.ids;
    const node = id === undefined || picked.ids.length > 1 ? undefined : nodeAcross(screens, id);
    return node !== undefined && snackbarOf(node) !== undefined ? id : undefined;
  }, [picked.ids, screens]);
  // The state picked for each list in the inspector (PC-24), and the words of a list's default views.
  const [listStates, setListStates] = useState<ReadonlyMap<string, ListState>>(new Map());
  const listPreview = useMemo<ListPreview>(
    () => ({
      stateOf: (id) => listStates.get(id),
      show: (id, state) =>
        setListStates((prev) => {
          const next = new Map(prev);
          if (state === undefined) {
            next.delete(id);
          } else {
            next.set(id, state);
          }
          return next;
        }),
    }),
    [listStates],
  );
  // The branch picked for each condition in the inspector (PC-25).
  const [branchPicks, setBranchPicks] = useState<ReadonlyMap<string, string>>(new Map());
  const branchPreview = useMemo<BranchPreview>(
    () => ({
      pickOf: (id) => branchPicks.get(id),
      pick: (id, pick) =>
        setBranchPicks((prev) => {
          const next = new Map(prev);
          if (pick === undefined) {
            next.delete(id);
          } else {
            next.set(id, pick);
          }
          return next;
        }),
    }),
    [branchPicks],
  );
  // The state each form is previewed in (PC-26), by page and form.
  const [formModes, setFormModes] = useState<ReadonlyMap<string, FormMode>>(new Map());
  const formPreview = useMemo<FormPreviewControl>(
    () => ({
      modeOf: (page, form) => formModes.get(formKey(page, form)),
      set: (page, form, mode) =>
        setFormModes((prev) => {
          const next = new Map(prev);
          if (mode === undefined) {
            next.delete(formKey(page, form));
          } else {
            next.set(formKey(page, form), mode);
          }
          return next;
        }),
    }),
    [formModes],
  );
  const listText = useMemo(() => {
    const lm = listMessages(i18n);
    return { empty: lm.defaultEmpty, error: lm.defaultError };
  }, [i18n]);
  const design = useMemo(
    () => ({
      lists: listStates,
      branches: branchPicks,
      listText,
      forms: { modes: formModes, text: validatorTexts(i18n) },
      samples: pluralSamples.samples,
    }),
    [listStates, branchPicks, listText, formModes, i18n, pluralSamples.samples],
  );
  const {
    shown,
    styled: designStyled,
    paint,
  } = usePreviewScene(
    screens,
    drawnAppDocs,
    shownDocs,
    look,
    drawers,
    drawnLive,
    design,
    snackOwner,
    motion.playing,
    scrubbed,
    evaluation,
  );
  const styled = useMemo(() => liveStyle(designStyled, tool), [designStyled, tool]);
  // Checked as designed, its texts shown, on the reference devices after each layout settles (build log row 453).
  const scheduleRange = useDeviceRange(screens, shown, designStyled, look.device, drawnAppDocs, setRange);
  // A text edited in place is left out of what the canvas draws (#242): the field over it is its only copy.
  const drawnShown = useMemo(() => withTextHidden(shown, inlineEdit), [shown, inlineEdit]);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const surfaceRef = useRef<CanvasSurface | null>(null);
  const liveHeights = useRef<((heights: readonly ScreenHeight[]) => void) | undefined>(undefined);
  const liveWheel = useRef<((e: WheelEvent) => boolean) | undefined>(undefined);
  const boxRef = useRef<((id: string) => Box | undefined) | undefined>(undefined);
  const [overlay] = useState(createOverlayStore);
  const fittedRef = useRef<CanvasSurface | null>(null);
  const fittedDevice = useRef("");
  // Each layout's heights, a new map per layout for what is drawn again after one; `heights` stays the same while the
  // screens' heights do, as after most edits of a property.
  const [laidOut, setLaidOut] = useState<Heights>(new Map());
  const heights = useKept(laidOut);
  // The screens with content below their frame, which the screen list names for assistive technology.
  const [pastKey, setPastKey] = useState("");
  const pastFrame = useMemo(() => new Set(pastKey === "" ? [] : pastKey.split("\n")), [pastKey]);
  // The first load on this page lasts until the screens are laid out once (or there are none, or they failed) (#211).
  const firstLoad = useFirstLoad({
    failed: docs.isError,
    loaded: docs.isSuccess,
    items: screens.length,
    drawn: heights.size > 0,
  });
  const declared = useMemo(() => declaredNativeRoutes(shownAppDocs ?? []), [shownAppDocs]);
  const nativeRoutes = useNativeRoutes(appId, declared);
  const appScreens = useMemo(
    () => titledScreens(readAppScreens(shownAppDocs ?? []), titleMessages),
    [shownAppDocs, titleMessages],
  );
  // Lane titles name the screens as they show (a translated title in the previewed locale).
  const own = useMemo(
    () => (shownDocs === undefined ? [] : titledScreens(readPlugin(live).screens, titleMessages)),
    [shownDocs, live, titleMessages],
  );
  const [leaving, setLeaving] = useState<GhostTarget | null>(null);
  const [focusNote, setFocusNote] = useState("");
  const session = useEditSession();
  const canEdit = useCanEdit();
  const canSend = useCan("devsession.create");
  const canPublish = useCan("release.publish");
  const store = useSelectionStore();
  const selection = useEditor((st) => st.selection);
  const pagePaths = useMemo(() => {
    const out = new Map<string, string>();
    for (const d of shownDocs ?? []) {
      try {
        const id = (JSON.parse(new TextDecoder().decode(d.content)) as { id?: unknown }).id;
        if (typeof id === "string") {
          out.set(id, d.path);
        }
      } catch {
        // Not JSON: not a page document.
      }
    }
    return out;
  }, [shownDocs]);
  const pathOf = useKept(pagePaths);
  const editPage = useCallback<EditPageFn>(
    (docId, recipe, options) => {
      const path = pathOf.get(docId);
      if (canEdit && path !== undefined) {
        session.edit(path, (draft) => recipe(draft as Record<string, unknown>), options);
      }
    },
    [canEdit, pathOf, session],
  );
  const edit = useCallback<EditFn>(
    (docId, recipe, options) => editPage(docId, (page) => recipe(page["root"]), options),
    [editPage],
  );
  const editTimeline = useCallback(
    (path: string, recipe: (page: Record<string, unknown>) => void) => {
      if (canEdit) {
        session.edit(path, (d) => recipe(d as Record<string, unknown>), { group: `timeline:${Date.now()}` });
      }
    },
    [canEdit, session],
  );
  // The theme's colours, for the surface below and for the arrows and target boxes (#224).
  const theme = useSceneTheme();
  const ghostTheme = useMemo(() => ghostStyleOf(theme.style), [theme.style]);
  // A new surface gives a new getter, so a part that reads the surface while it renders draws again on the new one.
  const drawnOn = surfaceRef.current;
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new surface renews the getter
  const surface = useCallback(() => surfaceRef.current, [drawnOn]);
  const canvas = useCallback(() => canvasRef.current, []);
  const ghostLayer = useGhostLayer({
    appId,
    pluginId,
    appLock: appSession?.lock,
    canEdit,
    surface,
    screens,
    own,
    heights,
    laidOut,
    appScreens,
    nativeRoutes,
    device,
    arrowStyle: theme.arrows,
    ghostStyle: ghostTheme,
    saved: screenPositions.positions,
  });
  const { placeTargets, targetPlaces } = useTargetPlaces(ghostLayer, screenPositions, screens, canEdit);
  const targetsRef = useRef<TargetsAt>({ list: ghostLayer.graph.targets, saved: screenPositions.positions });
  targetsRef.current = { list: ghostLayer.graph.targets, saved: screenPositions.positions };
  // The view map draws the screens at their full height and the ghost screens beside them (C5).
  const mapItems = useMemo<MapItem[]>(
    () => [
      ...screens.map((s) => ({
        id: s.id,
        l: s.at.x,
        t: s.at.y,
        r: s.at.x + device.width,
        b: s.at.y + Math.max(device.height, heights.get(s.id) ?? 0),
      })),
      ...ghostLayer.placed.map((g) => ({
        id: g.id,
        kind: "ghost" as const,
        l: g.x,
        t: g.y,
        r: g.x + g.w,
        b: g.y + g.h,
      })),
    ],
    [screens, device, heights, ghostLayer.placed],
  );
  const zoomText = useMessages(appCanvasMessages);
  const roots = useMemo(() => screens.map((s) => s.root), [screens]);
  // The images the plugin's expressions may name as `asset:<key>`, which the preview draws (AST-004).
  const listedImages = useMemo(
    () => [...dynamicAssetsOf(shownDocs ?? [], shownAppDocs ?? []).values()],
    [shownDocs, shownAppDocs],
  );
  useScreenImages(params.app, surface, roots, heights.size, listedImages);
  // What an edit of a property leaves as it is: which nodes there are, where each stands, and which are locked.
  const index = useKept(
    useMemo(() => indexNodes(roots), [roots]),
    sameIndex,
  );
  const locked = useKept(useMemo(() => lockedIds(screens.map((s) => s.root)), [screens]));
  const nodeScreens = useMemo(() => {
    const out = new Map<string, string>();
    for (const sc of screens) {
      for (const id of indexNodes([sc.root]).parent.keys()) {
        out.set(id, sc.id);
      }
    }
    return out;
  }, [screens]);
  const screenOf = useKept(nodeScreens);
  const announcement = announce(
    { none: () => m.selectionNone, one: m.selectionOne, many: m.selectionMany },
    selection,
    // Announced by what it is, not by its id (WCAG 4.1.3).
    (id) => index.type.get(id) ?? id,
  );
  useEffect(() => {
    store.set(sel.prune(index, store.get()));
  }, [index, store]);
  useEffect(() => {
    surfaceRef.current?.setSelection?.(
      selection.ids.flatMap((id) => {
        const screen = screenOf.get(id);
        return screen === undefined ? [] : [itemIdOf(screen, id)];
      }),
    );
  }, [selection, screenOf]);
  // Selects a node and brings it into view; undefined for one that is not on this canvas.
  const nodeAction = useCallback(
    (id: string): (() => void) | undefined =>
      !index.parent.has(id)
        ? undefined
        : () => {
            store.set(selectIds(index, store.get(), id, false));
            reveal(surfaceRef.current, canvasRef.current, screenOf.get(id), id);
          },
    [index, store, screenOf],
  );
  // A finding in a page selects its widget, or the page's screen, and brings it into view (build log row 423).
  const selectProblem = useCallback(
    (p: Problem): (() => void) | undefined => {
      const pages = new Map(live.map((d) => [d.path, d.parsed]));
      const id = problemNode(p, pages, (n) => index.parent.has(n));
      return id === undefined ? undefined : nodeAction(id);
    },
    [live, index, nodeAction],
  );
  const structure = useCallback(
    (kind: StructureKind) =>
      structureEdit(
        { index, edit, docOf: (id) => screenOf.get(id), boxOf: () => undefined, typeOf: (id) => index.type.get(id) },
        kind,
        store.get().ids,
        () => crypto.randomUUID(),
      ),
    [index, edit, screenOf, store],
  );
  const canvasCommandList = useMemo(
    () =>
      canvasCommands(
        {
          wrap: m.wrapCommand,
          unwrap: m.unwrapCommand,
          duplicate: m.duplicateCommand,
          experiment: m.experimentCommand,
        },
        structure,
        () => {
          const ids = store.get().ids;
          if (ids.length > 0) {
            void navigate({
              to: "/o/$org/apps/$app/experiments/new",
              params: { org: params.org ?? "", app: appId },
              search: { target: ids.join(","), plugin: params.plugin },
            } as never);
          }
        },
      ),
    [
      m.wrapCommand,
      m.unwrapCommand,
      m.duplicateCommand,
      m.experimentCommand,
      structure,
      store,
      navigate,
      params.org,
      params.plugin,
      appId,
    ],
  );
  useScopedCommands("plugin-canvas", canvasCommandList);
  // Copy style and Paste style (PC-21): the held style lives with the page, not in a module.
  const [heldStyle, setHeldStyle] = useState<CopiedStyle | undefined>();
  const styleText = useMemo(() => styleMessages(i18n), [i18n]);
  const styleCommandList = useMemo(
    () =>
      styleCommands({
        selected: () => store.get().ids,
        nodeOf: (id) => nodeIn(screens, screenOf, id),
        docOf: (id) => screenOf.get(id),
        edit,
        held: () => heldStyle,
        hold: setHeldStyle,
        note: setFocusNote,
        text: {
          copy: styleText.copyStyle,
          paste: styleText.pasteStyle,
          copied: styleText.styleCopied,
          pasted: styleText.stylePasted,
          none: styleText.styleNotTaken,
        },
      }),
    [store, screens, screenOf, edit, heldStyle, styleText],
  );
  useScopedCommands("plugin-style", styleCommandList);
  // Arrange by flow (PC-28): a column per step from the entry screen, each screen at its laid-out height.
  const navText = useMemo(() => navigationMessages(i18n), [i18n]);
  // The same in the top bar, as the app canvas's Arrange (#241); screens at their laid-out heights.
  const arrangeFlow = useCallback(() => {
    const model = readPlugin(live);
    const ids = model.screens.map((s) => s.id);
    const size = (id: string) => ({ w: device.width, h: Math.max(device.height, heights.get(id) ?? 0) });
    if (screenPositions.commit(arrangeScreens(ids, model.entryPage ?? ids[0], model.edges, size))) {
      setFocusNote(navText.arranged);
    }
  }, [navText, live, device.width, device.height, heights, screenPositions]);
  const flowCommands = useMemo(
    () => [
      {
        id: "canvas.arrangeFlow",
        title: navText.arrange,
        group: "screens" as const,
        permission: "plugin.edit" as const,
        run: arrangeFlow,
      },
    ],
    [navText, arrangeFlow],
  );
  useScopedCommands("plugin-flow", flowCommands);
  const clipboardSource = useMemo(
    () => ({
      ...(params.org === undefined ? {} : { organisation: params.org }),
      app: appId,
      plugin: pluginId,
    }),
    [params.org, pluginId, appId],
  );
  const clipboardHas = useMemo(
    () => targetHas([...(shownDocs ?? []), ...(shownAppDocs ?? [])]),
    [shownDocs, shownAppDocs],
  );
  const copyOverInput = useCopyOver(shownDocs, session);
  const statesOfPages = useMemo(() => pageStates(live), [live]);
  const clipboardInput = {
    copyOver: copyOverInput,
    pageState: (screenId: string) => statesOfPages.get(screenId) ?? [],
    screens,
    screenOf,
    selected: () => store.get().ids,
    edit,
    canEdit,
    source: clipboardSource,
    has: clipboardHas,
    validatePage: checked?.validatePage,
  };
  const clipboardDialog = useClipboard(clipboardInput);
  const libraryDialog = useLibraryActions(clipboardInput);
  const selectDropped = usePendingSelect(index, store);
  const starter = useMemo(() => starterTexts(panelsMessages(i18n)), [i18n]);
  // The widget dragged out of the Insert pane: a drag-over over the canvas cannot read it from the drag (PC-20).
  const widgetDrag = useRef<string | null>(null);
  const dropHandlers = useMemo(
    () =>
      insertDropHandlers({
        surface: () => surfaceRef.current,
        canvas: () => canvasRef.current,
        index,
        model: modelOf(screens.map((x) => x.root)),
        edit,
        screenOf,
        canEdit,
        descriptors: catalogue(),
        onInserted: selectDropped,
        starter,
        overlay,
        dragType: () => widgetDrag.current,
      }),
    [index, screens, edit, screenOf, canEdit, selectDropped, starter, overlay],
  );
  const [rustSource, setRustSource] = useState<string | undefined>(undefined);
  const overlays = useOverlayHost({ surface, canvas });
  // The Problems tab opens the JSON editor on a finding's file (P1); otherwise it opens on the selection's.
  const showOverlay = overlays.show;
  const showJson = useCallback(() => showOverlay("json"), [showOverlay]);
  const showState = useCallback(() => showOverlay("state"), [showOverlay]);
  const showData = useCallback(() => showOverlay("data"), [showOverlay]);
  const showHistory = useCallback(() => showOverlay("history"), [showOverlay]);
  const showLocalisation = useCallback(() => showOverlay("l10n"), [showOverlay]);
  // The graph editor edits the selection's events, or the named flow or the component it was opened on.
  const [graphOf, setGraphOf] = useState<{ readonly flowPath?: string; readonly componentPath?: string }>({});
  const showGraph = useCallback(() => {
    setGraphOf({});
    showOverlay("graph");
  }, [showOverlay]);
  const showFlow = useCallback(
    (path: string) => {
      setGraphOf({ flowPath: path });
      showOverlay("graph");
    },
    [showOverlay],
  );
  const showComponent = useCallback(
    (path: string) => {
      setGraphOf({ componentPath: path });
      showOverlay("graph");
    },
    [showOverlay],
  );
  const askForFlow = useCallback(
    (flow?: { readonly path: string; readonly key: string }) =>
      askAi("flow", flow && { document: flow.path, name: flow.key }),
    [askAi],
  );
  const flows = useMemo(
    () => (
      <>
        <FlowsSection
          documents={shownDocs}
          appDocuments={shownAppDocs}
          editorSessionId={editorSessionId}
          onOpenFlow={showFlow}
          onAskAi={askForFlow}
        />
        <ComponentsSection documents={shownDocs} appDocuments={shownAppDocs} onOpenActions={showComponent} />
      </>
    ),
    [shownDocs, shownAppDocs, editorSessionId, showFlow, showComponent, askForFlow],
  );
  const types = useMemo(
    () => (
      <TypesSection
        appId={appId}
        pluginId={pluginId}
        documents={shownDocs}
        project={shownAppDocs}
        editorSessionId={editorSessionId}
        onOpenEditor={showOverlay}
        onOpenFlow={showFlow}
      />
    ),
    [shownDocs, shownAppDocs, editorSessionId, showOverlay, showFlow, pluginId, appId],
  );
  const { fixes: problemFixes, jsonPath, clearJsonPath } = useProblemFixes(shownDocs, showJson);
  const searchRef = useRef(search);
  searchRef.current = search;
  const viewKeyRef = useRef("");
  viewKeyRef.current = pluginViewKey(params);

  // The surface, as on the app canvas (studio-development §9.8): drawn whole on every frame it changes, in full detail,
  // on the theme's canvas surface with its dot grid, and following the page's size. A canvas element is handed to the
  // worker once, so a change of theme makes a new element (`key`) and a new surface on it.
  const sectionRef = useRef<HTMLElement>(null);
  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas === null) {
      return undefined;
    }
    const page = sectionRef.current ?? canvas;
    const width = page.clientWidth || window.innerWidth;
    const height = page.clientHeight || window.innerHeight;
    const surface = createSurface(canvas, {
      width,
      height,
      dpr: window.devicePixelRatio || 1,
      background: theme.background,
      grid: theme.grid,
      present: "direct",
      detail: "full",
      hostFonts,
      deviceFonts,
      scriptFonts,
    });
    surfaceRef.current = indicatorToOverlay(surface, overlay);
    const observer = followPage(page, surface);
    return () => {
      observer?.disconnect();
      surface.dispose();
      surfaceRef.current = null;
    };
  }, [createSurface, hostFonts, deviceFonts, scriptFonts, theme.background, theme.grid, overlay]);

  const focusRef = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (search.focus !== undefined) {
      focusRef.current = search.focus;
    }
  }, [search.focus]);
  /** Selects the node the URL names once the screens are loaded (ANL-040), once. */
  const selectedFromUrl = useRef<string | undefined>(undefined);
  useEffect(() => {
    const param = search.node;
    if (param === undefined || selectedFromUrl.current === param || screens.length === 0) {
      return;
    }
    // A node ID, or the `root/0` path an analytics error reports, read in the screen `focus` names.
    const focusScreen =
      screens.find((x) => x.id === search.focus) ??
      screens.find((x) => x.id === own.find((o) => o.route === search.focus)?.id);
    const node = resolveNodeParam(param, new Set(index.parent.keys()), focusScreen);
    selectedFromUrl.current = param;
    if (node !== undefined) {
      store.set({ ids: [node], anchor: node, scope: index.parent.get(node) ?? null });
    }
  }, [search.node, search.focus, index, screens, own, store]);
  const pulses = useRef<ReturnType<typeof setTimeout>[]>([]);
  useEffect(
    () => () => {
      for (const t of pulses.current) {
        clearTimeout(t);
      }
    },
    [],
  );
  /** Pans to the screen the URL names and pulses it for 2 s (STU-053), once. */
  const showFocus = (surface: CanvasSurface, canvas: HTMLCanvasElement, laidOut: Heights) => {
    const id = focusRef.current;
    const target = screens.find((x) => x.id === id);
    if (id === undefined || target === undefined) {
      return;
    }
    focusRef.current = undefined;
    const h = Math.max(device.height, laidOut.get(id) ?? 0);
    const zoom = Math.min(1, (canvas.clientHeight || window.innerHeight) / (h + 160));
    const width = canvas.clientWidth || window.innerWidth;
    const height = canvas.clientHeight || window.innerHeight;
    surface.setViewport(
      target.at.x + device.width / 2 - width / 2 / zoom,
      target.at.y + h / 2 - height / 2 / zoom,
      zoom,
    );
    const rect = { l: target.at.x, t: target.at.y, r: target.at.x + device.width, b: target.at.y + h };
    for (const step of pulseSteps(`pulse:${frameId(id)}`, rect, ghostStyle.pulse)) {
      pulses.current.push(setTimeout(() => surface.patch?.(step.ops), step.at));
    }
    setFocusNote(m.ghostPulse(target.title));
    void navigate({ to: ".", search: (prev: object) => ({ ...prev, focus: undefined }), replace: true });
  };

  const showFocusRef = useRef(showFocus);
  showFocusRef.current = showFocus;
  /** The plugin and device whose unsaved screens have been arranged with laid-out heights (#241). */
  const arrangedFor = useRef<string | undefined>(undefined);

  useEffect(() => {
    const surface = surfaceRef.current;
    const canvas = canvasRef.current;
    if (surface === null || canvas === null || screens.length === 0) {
      return;
    }
    let current = true;
    void surface.layoutScreens(screenDocuments(drawnShown), styled).then((laidOut) => {
      if (!current) {
        return;
      }
      const byId = heightsById(laidOut);
      setLaidOut(byId);
      // What is drawn over the screens stands on their boxes, which may have moved while no height changed.
      overlay.viewChanged();
      setPastKey(pastFrameKey(laidOut, device.height));
      setOverflowKey(overflowKeyOf(laidOut));
      setUnbuiltKey(unbuiltKeyOf(laidOut));
      scheduleRange(surface);
      const cutKey = flexOverflowKeyOf(laidOut);
      setCut((was) =>
        was.key === cutKey && was.width === device.width && was.height === device.height
          ? was
          : { key: cutKey, width: device.width, height: device.height },
      );
      liveHeights.current?.(laidOut);
      // The first layout gives the heights the unsaved screens are arranged with (#241); when that moves them, the view
      // is fitted after the next layout, to where they end up.
      const inputs = placeInputs.current;
      if (arrangedFor.current !== inputs.arrangeKey) {
        arrangedFor.current = inputs.arrangeKey;
        const next = placeModel(inputs.live, inputs.positions, device, byId);
        const at = new Map(screens.map((x) => [x.id, x.at]));
        const moves = next.some((x) => at.get(x.id)?.x !== x.at.x || at.get(x.id)?.y !== x.at.y);
        if (moves) {
          setArranged(inputs.arrangeKey, byId);
          return;
        }
      }
      // The first layout on a surface fits the view, and so does a new device frame or orientation (STU-057).
      const deviceKey = `${device.width}x${device.height}`;
      const fit = fitAfterLayout(
        { surface: fittedRef.current, device: fittedDevice.current },
        surface,
        deviceKey,
        firstViewTarget(searchRef.current, rememberedView(viewKeyRef.current)),
        surface.viewport.zoom,
      );
      if (fit !== undefined) {
        fittedRef.current = surface;
        fittedDevice.current = deviceKey;
        fitView(surface, canvas, screens, byId, fit, device, targetsRef.current);
        // The address, the zoom's readout and the ghosts' detail follow the fitted view, as after any pan or zoom: the
        // readout said 100 % while the first view was fitted lower.
        syncRef.current();
        focusRef.current = searchRef.current.focus;
      }
      showFocusRef.current(surface, canvas, byId);
    });
    return () => {
      current = false;
    };
  }, [screens, drawnShown, styled, device, setArranged, scheduleRange, overlay]);

  // The ghosts' level of detail follows the view at most once a frame. The view's place in the URL is written once the
  // view settles: a router update re-renders the whole editor, and once a frame through a pan or a zoom it took most
  // of each frame (#214); the zoom controls follow the surface themselves.
  const syncFrame = useRef(0);
  const settleTimer = useRef(0);
  useEffect(
    () => () => {
      cancelAnimationFrame(syncFrame.current);
      window.clearTimeout(settleTimer.current);
    },
    [],
  );
  const sync = () => {
    overlay.viewChanged();
    if (syncFrame.current === 0) {
      syncFrame.current = requestAnimationFrame(() => {
        syncFrame.current = 0;
        const zoom = surfaceRef.current?.viewport.zoom;
        if (zoom !== undefined) {
          ghostLayer.zoomed(zoom);
        }
      });
    }
    window.clearTimeout(settleTimer.current);
    settleTimer.current = window.setTimeout(syncNow, VIEW_SETTLE_MS);
  };
  const syncNow = () => {
    const surface = surfaceRef.current;
    const canvas = canvasRef.current;
    if (surface === null || canvas === null) {
      return;
    }
    const v = surface.viewport;
    const centre = { x: v.x + canvas.clientWidth / 2 / v.zoom, y: v.y + canvas.clientHeight / 2 / v.zoom };
    const x = Math.round(centre.x);
    const y = Math.round(centre.y);
    const z = Math.round(Math.min(MAX_ZOOM_PERCENT, Math.max(MIN_ZOOM_PERCENT, v.zoom * 100)));
    // Kept for this tab too: back from the app canvas, the plugin opens where it was left, not fitted again (#249).
    rememberView(viewKeyRef.current, { ...centre, zoom: v.zoom });
    void navigate({ to: ".", search: (prev: object) => ({ ...prev, x, y, z }), replace: true });
  };

  // The wheel as a native, non-passive listener: React's is passive, so Ctrl + wheel (a pinch) zoomed the whole page.
  const syncRef = useRef(sync);
  syncRef.current = sync;
  // biome-ignore lint/correctness/useExhaustiveDependencies: a new canvas element (a new theme) needs the listener again
  useEffect(() => {
    const canvas = canvasRef.current;
    if (canvas === null) {
      return undefined;
    }
    // A burst of wheel steps is one pan or zoom gesture for the worker (M-12), as on the app canvas.
    const tracker = new GestureTracker();
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const surface = surfaceRef.current;
      // With the Interact tool the wheel scrolls the screen under the pointer (PC-15).
      if (liveWheel.current?.(e) === true) {
        return;
      }
      if (surface !== null) {
        wheelStep(surface, tracker, canvas, e);
        syncRef.current();
      }
    };
    canvas.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      canvas.removeEventListener("wheel", onWheel);
      tracker.end();
    };
  }, [theme.key]);

  const viewMoved = useHandler(sync);
  const zoomBy = useHandler((factor: number) => {
    const canvas = canvasRef.current;
    if (canvas === null) {
      return;
    }
    // `zoomAbout` takes canvas-local CSS pixels: the centre of the canvas, not of its place on the page.
    const r = canvas.getBoundingClientRect();
    surfaceRef.current?.zoomAbout(factor, r.width / 2, r.height / 2);
    sync();
  });
  const fit = useHandler(() => {
    const surface = surfaceRef.current;
    const canvas = canvasRef.current;
    if (surface !== null && canvas !== null) {
      fitAll(surface, canvas, screens, heights, device, {
        list: ghostLayer.graph.targets,
        saved: screenPositions.positions,
      });
      sync();
    }
  });
  const linkScreens = useMemo(
    () =>
      shownDocs === undefined
        ? []
        : // The titles as the screens show them (a translated title in the previewed locale), not their raw text.
          titledScreens(readPlugin(live).screens, titleMessages).map((s) => ({
            id: s.id,
            title: s.title,
            route: s.route,
            kind: s.kind,
          })),
    [shownDocs, live, titleMessages],
  );
  const linkWidget = useMemo(() => {
    const id = selection.ids.length === 1 ? selection.ids[0] : undefined;
    const screen = id === undefined ? undefined : screenOf.get(id);
    const root = screens.find((s) => s.id === screen)?.root;
    const node = id === undefined || root === undefined ? null : findNode(root, id)?.node;
    // A screen's root is the screen itself: links start from the widgets on it, not from the frame (STU-047).
    return id === undefined || screen === undefined || node === null || node === undefined || root?.id === id
      ? undefined
      : { id, screen, node };
  }, [selection, screenOf, screens]);
  const pluginInfo = useMemo(() => (shownDocs === undefined ? undefined : readPlugin(shownDocs)), [shownDocs]);
  const entryPage = pluginInfo?.entryPage;

  const { lane, setLane, site: laneSite, routes: laneRoutes } = useLane(screens, linkScreens, appScreens);
  // The page a lane opens, when it is this plugin's: its parameters and transition, edited from the lane (PC-28).
  const laneTarget = useMemo<LaneTarget | undefined>(() => {
    const page = lane === null ? undefined : live.find((d) => d.kind === "page" && pageIdOf(d.parsed) === lane.target);
    const source = lane === null ? undefined : screens.find((s) => s.id === lane.source)?.root;
    if (lane === null || page === undefined || laneSite === undefined || source === undefined) {
      return undefined;
    }
    return {
      declared: declaredParams(page.parsed),
      passed: linkParams(source, laneSite.nodeId, laneSite.link),
      transition: transitionOf(page.parsed),
      onParam: (name, value) =>
        edit(lane.source, setLinkParamRecipe(laneSite.nodeId, laneSite.link, name, value), {
          group: `lane-param:${lane.id}:${name}:${Date.now()}`,
        }),
      onTransition: (t) => {
        if (canEdit) {
          session.edit(page.path, (d) => setTransitionRecipe(t)(d as Record<string, unknown>), {
            group: `transition:${lane.target}:${Date.now()}`,
          });
        }
      },
    };
  }, [lane, live, screens, laneSite, edit, canEdit, session]);

  const resetZoom = useCallback(() => zoomBy(1 / (surfaceRef.current?.viewport.zoom ?? 1)), [zoomBy]);
  const showScreen = useHandler((id: string) => {
    // Picking a screen in the bar selects it, so the bar, the screen actions and the selection agree.
    const root = screens.find((x) => x.id === id)?.root?.id;
    if (root !== undefined) {
      store.set({ ids: [root], anchor: root, scope: null });
    }
    centreOn(
      surfaceRef.current,
      canvasRef.current,
      screens.find((x) => x.id === id),
      heights,
      device,
    );
    sync();
  });
  /** A link followed on the live surface: its screen comes into view, pulsing, and is announced (PC-15). */
  const followTo = (id: string) => {
    const target = screens.find((x) => x.id === id);
    centreOn(surfaceRef.current, canvasRef.current, target, heights, device);
    pulseScreen(
      surfaceRef.current,
      target,
      Math.max(device.height, heights.get(id) ?? 0),
      device.width,
      pulses.current,
    );
    if (target !== undefined) {
      setFocusNote(m.liveOpened(target.title));
    }
    sync();
  };
  const [consoleRequest, setConsoleRequest] = useState<{ readonly tab: DrawerTab; readonly n: number } | undefined>();

  const [screenRequest, setScreenRequest] = useState<ScreenRequest | undefined>();
  const requestScreen = useCallback(
    (kind: ScreenRequest["kind"], screen: string, title?: string) =>
      setScreenRequest((r) => ({ kind, screen, n: (r?.n ?? 0) + 1, ...(title === undefined ? {} : { title }) })),
    [],
  );
  // A screen's header opens the device matrix with it (MR-2).
  const onScreenView = useCallback((_view: "matrix") => openMatrix(), [openMatrix]);
  /**
   * Ghost screens and arrows take a click before the nodes (STU-046, STU-052, STU-053): a lane opens its link, a
   * collapsed bundle expands into its lanes (the same as a hover, for touch and pens).
   */
  const pickGhost = (hits: readonly string[]): boolean => {
    const picked = ghostLayer.pick(hits);
    if (picked?.link !== undefined) {
      setLane(picked.link);
      return true;
    }
    if (picked !== undefined) {
      ghostLayer.expand(picked.bundle.id);
      return true;
    }
    const ghost = ghostOfHit(hits, ghostLayer.placed);
    if (ghost === undefined) {
      return false;
    }
    if (ghost.kind === "screen") {
      setLeaving(ghost);
    }
    return true;
  };
  /**
   * An arrow on top of the resting pointer expands its bundle; anything else collapses it (STU-044). The screen or
   * target box under it lights its arrows once the pointer settles (#240).
   */
  const hoverArrow = (hits: readonly string[]): boolean => {
    const bundle = ghostLayer.pick(hits.slice(0, 1))?.bundle.id ?? null;
    ghostLayer.hover(bundle);
    ghostLayer.hoverBox(bundle === null ? boxUnder(hits, ghostLayer.placed) : null);
    return bundle !== null;
  };
  // Problems pinned to their widgets on the canvas (PC-16).
  const nodeProblems = useMemo(
    () => problemsByNode(problems, new Map(live.map((d) => [d.path, d.parsed]))),
    [problems, live],
  );
  // Bound widgets carry a badge and the selection lists its bindings with the values drawn (PC-23).
  const allDocs = useMemo(() => [...(drawnAppDocs ?? []), ...(shownDocs ?? [])], [drawnAppDocs, shownDocs]);
  const named = useMemo(() => namedMocks(dataSourcesOf(allDocs), look.mockStates), [allDocs, look.mockStates]);
  const scopes = useMemo(() => designScopes(allDocs, design.forms, deviceRoot(look)), [allDocs, design.forms, look]);
  const boundMarks = useMemo(() => bindingMarks(screens, named.mocks, named.states, scopes), [screens, named, scopes]);
  const eventBadges = useMemo(() => eventMarks(screens.map((s) => s.root)), [screens]);
  const screenRoots = useMemo(() => screens.map((s) => s.root), [screens]);
  const a11yMarks = useMemo<A11yMarks | undefined>(
    () => (a11yView ? a11yMarksOf(shown, paint, index.type, look.platform) : undefined),
    [a11yView, shown, paint, index, look.platform],
  );
  const l10nText = useMemo(() => {
    const pm = pluginCanvasMessages(i18n);
    return { missing: pm.l10nMissing, literal: pm.l10nLiteral, overflow: pm.l10nOverflow };
  }, [i18n]);
  const locale = useLocalePreview({
    documents: allDocs,
    look,
    roots: screenRoots,
    view: l10nView,
    overflowKey,
    samples: pluralSamples,
    text: l10nText,
  });
  // What each screen costs: its widgets against the page budget, running timelines and problems (PC-34).
  const costsByScreen = useMemo(() => {
    const parsed = new Map(live.map((d) => [d.path, d.parsed]));
    return screenCosts(
      screens,
      (id) => parsed.get(pathOf.get(id) ?? ""),
      (id) => pathOf.get(id),
      problems,
    );
  }, [screens, live, pathOf, problems]);
  const costs = useMemo<CostsOverlay>(() => {
    const words = pluginCanvasMessages(i18n);
    const byRoot = new Map(
      screens.flatMap((s) => {
        const c = costsByScreen.get(s.id);
        return s.root === undefined || c === undefined ? [] : [[s.root.id, c] as const];
      }),
    );
    return { byRoot, text: (c) => costWords(c, words) };
  }, [screens, costsByScreen, i18n]);
  // The theme round trip (PC-35): where a token is used, and token edits written to the app's theme.
  const themeTrip = useMemo<ThemeRoundTrip>(() => {
    const writeTheme = (label: string, recipe: (tokens: Record<string, unknown>) => void) =>
      appSession?.session.edit(
        "theme.json",
        (d) => {
          const draft = d as Record<string, unknown>;
          const tokens = (
            typeof draft["tokens"] === "object" && draft["tokens"] !== null ? draft["tokens"] : {}
          ) as Record<string, unknown>;
          draft["tokens"] = tokens;
          recipe(tokens);
        },
        { group: `theme:${label}` },
      );
    return {
      users: (token) => tokenUsers(screenRoots, token),
      select: (ids) => store.set({ ids, anchor: ids[0] ?? null, scope: null }),
      canEditTheme: appSession?.canEdit === true,
      setToken: (token, kind, value) => writeTheme(token, setTokenRecipe(token, kind, value, look.theme === "dark")),
      addToken: (name, value) => writeTheme(`add:${name}`, addTokenRecipe(name, value)),
    };
  }, [appSession, screenRoots, store, look.theme]);
  // The Assets tab knows where each asset is used, selects its uses and moves them to a replacement (PC-36).
  const elsewhere = useAssetElsewhere(params.app, params.plugin, shownAppDocs);
  const assetIds = useMemo(() => assetIdsByKey(shownAppDocs ?? []), [shownAppDocs]);
  const manifest = useMemo(() => jsonOf(live, "plugin")[0], [live]);
  const assetsTab = useMemo(() => {
    const uses = assetUses(screens, assetIds, manifest);
    return {
      ...assets,
      uses,
      elsewhere,
      onSelectUses: (ids: readonly string[]) => store.set({ ids, anchor: ids[0] ?? null, scope: null }),
      // An asset named by its key moves with the key: data and expressions Studio cannot rewrite may name it too.
      onReplaceUses: async (from: string, to: string) => {
        if (uses.get(from)?.some((u) => u.byKey) === true) {
          await assets.delivery.moveKey(from, to);
        }
        for (const s of screens) {
          if (assetUses([s]).has(from)) {
            edit(s.id, replaceAssetRecipe(from, to), { group: `replace-asset:${from}:${to}` });
          }
        }
      },
    };
  }, [assets, screens, assetIds, manifest, store, edit, elsewhere]);
  // Component instances (PC-37): drawn as their components, marked, isolated and opened from the inspector.
  const components = useMemo(() => componentsOf(allDocs), [allDocs]);
  const instanceMarksById = useKept(
    useMemo(() => instanceMarks(screenRoots, components), [screenRoots, components]),
    sameMarks,
  );
  const componentEvents = useKept(
    useMemo(
      () => new Map([...components].map(([id, doc]) => [id, declaredEvents(doc).map((e) => e.name)] as const)),
      [components],
    ),
    sameEvents,
  );
  const [isolated, setIsolated] = useState<string | undefined>();
  useEffect(() => {
    if (isolated === undefined) {
      return undefined;
    }
    const leave = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setIsolated(undefined);
      }
    };
    window.addEventListener("keydown", leave);
    return () => window.removeEventListener("keydown", leave);
  }, [isolated]);
  const instances = useMemo<InstancesOverlay>(() => {
    const words = instanceCardMessages(i18n);
    return { marks: instanceMarksById, tag: (k) => words.tag(k.name, k.version, k.overrides), isolated };
  }, [instanceMarksById, isolated, i18n]);
  const instancePreview = useMemo<InstancePreview>(
    () => ({
      markOf: (id) => instanceMarksById.get(id),
      isolated,
      isolate: setIsolated,
      open: (component) =>
        void navigate({ to: "/o/$org/library/components/$id", params: { org: params.org ?? "", id: component } }),
      eventsOf: (node) => componentEvents.get(instanceRef(node)?.id ?? "") ?? [],
    }),
    [instanceMarksById, componentEvents, isolated, navigate, params.org],
  );
  // The canvas's drawing of a screen at a phone's width, to compare with a device screenshot (PC-38). A new look
  // gives a new drawing: the worker lays the screens out again first, so the image waits a moment for it.
  const canvasImage = useCallback(
    async (screen: string) => {
      void look;
      await new Promise((resolve) => setTimeout(resolve, COMPARE_SETTLE_MS));
      return (await surfaceRef.current?.thumbnail?.(frameId(screen), COMPARE_WIDTH, true)) ?? null;
    },
    [look],
  );
  // What the canvas draws under now, to say whether it matches a device's screenshot (PC-38).
  const canvasLook = useMemo(
    () => ({
      width: look.device.width,
      height: look.device.height,
      top: look.device.padding.top,
      bottom: look.device.padding.bottom,
      textScale: look.textScale,
      platform: look.platform,
    }),
    [look],
  );
  // The data states chosen in the action bar, which a screen opened on a device carries (STU-130, DAT-080).
  const deviceMocks = useMemo(() => {
    const key = jsonOf(shownDocs ?? [], "plugin")[0]?.["key"];
    return screenMocks(typeof key === "string" ? key : "", sources, look.mockStates);
  }, [shownDocs, sources, look.mockStates]);
  const boxOfNow = useCallback(() => boxRef.current, []);
  const sizes = useSizesView({
    on: sizesView,
    screens: shown,
    device: look.device,
    types: index.type,
    screenOf,
    boxOf: boxOfNow,
    laidOut,
    i18n,
  });
  const heroesOf = useCallback((id: string) => heroMatches(screenRoots, id), [screenRoots]);
  const playMotion = useCallback(
    (id: string, phase: "enter" | "exit") => {
      const transition = animationOf(nodeAcross(screens, id))[phase];
      const box = boxRef.current?.(id);
      if (typeof transition === "object" && transition !== null) {
        const size = box === undefined ? { w: 120, h: 48 } : { w: box.r - box.l, h: box.b - box.t };
        motion.play(id, phase, transition as Record<string, unknown>, size);
      }
    },
    [screens, motion],
  );
  const decide = useCallback(
    (id: string, expr: string) =>
      evaluateCondition(expr, named.mocks, named.states, scopes.get(screenOf.get(id) ?? "")),
    [named, scopes, screenOf],
  );
  const liveSurface = useLiveSurface({
    on: tool === "interact",
    surface,
    canvas,
    screens,
    index,
    screenOf,
    drawers,
    toggleDrawer,
    boxOf: () => boxRef.current,
    rtl: look.direction === "rtl",
    follow: (id) => followTo(id),
    announce: setFocusNote,
    runsText: m.liveRuns,
    setLive,
  });
  liveHeights.current = liveSurface.setHeights;
  liveWheel.current = liveSurface.wheel;
  const assistant = useCanvasAssistant({
    appId,
    pluginId,
    editorSessionId,
    screens,
    draft: docs.data,
    screenOf,
    pathOf,
    selected: selection.ids,
    look,
    nodeAction,
    showScreen,
    openPane: openAssistant,
    ask: askAi,
  });
  const askForScreen = useCallback(() => askAi("create"), [askAi]);
  const askForData = useCallback(() => askAi("data"), [askAi]);
  // A plugin made to be described opens with the assistant; the address forgets it, so a reload does not ask again.
  useEffect(() => {
    if (search.ask !== undefined) {
      askAi(search.ask);
      void navigate({ to: ".", search: (prev: object) => ({ ...prev, ask: undefined }), replace: true });
    }
  }, [search.ask, askAi, navigate]);
  const interaction = useCanvasInteraction({
    snapSize: sizeSnapper(paint, () => surfaceRef.current),
    onEditText: (id) => {
      const screen = screenOf.get(id);
      if (screen !== undefined) {
        setInlineEdit({ id, screen });
      }
    },
    problems: nodeProblems,
    bindings: boundMarks,
    events: eventBadges,
    heroes: heroesOf,
    a11y: a11yMarks,
    l10n: locale.marks,
    proposal: assistant.marks,
    cuts,
    sizes,
    costs,
    instances,
    allBadges,
    tool,
    setTool,
    onInteract: liveSurface.interact,
    surface,
    canvas: canvasRef,
    store,
    selection,
    index,
    screenOf,
    edit,
    canEdit,
    locked,
    screens,
    shown,
    styled,
    entry: entryId,
    onScreenView,
    positions: placeTargets,
    targets: targetPlaces,
    onPick: pickGhost,
    onHover: hoverArrow,
    onScreensMoved: ghostLayer.follow,
    onView: viewMoved,
    fit,
    zoomBy,
    resetZoom,
    requestScreen,
    messages: m,
    overlay,
  });
  boxRef.current = interaction.boxOf;
  // The arrows of the screen being worked on stand out from the rest (#206).
  const { highlight } = ghostLayer;
  const workedScreen = interaction.selectedScreen;
  useEffect(() => highlight(workedScreen === undefined ? [] : [workedScreen]), [highlight, workedScreen]);
  const percent = Math.round(Math.min(MAX_ZOOM_PERCENT, Math.max(MIN_ZOOM_PERCENT, search.z ?? 100)));

  // What the memoised parts of the page call back: one identity each, so a render of the page renders none of them on
  // that account (STU-121). What a part reads while it renders changes with its answer instead.
  const boxOfNode = useCallback((id: string) => boxRef.current?.(id), []);
  const nodeOf = useCallback((id: string) => nodeIn(screens, screenOf, id), [screens, screenOf]);
  const docOf = useCallback((id: string) => screenOf.get(id), [screenOf]);
  const openActions = useCallback(() => setDockTab((r) => tabRequest("actions", r)), []);
  const removeSelected = useHandler(interaction.remove);
  const onArrange = useHandler(arrangeFlow);
  const stayHere = useCallback(() => setLeaving(null), []);
  const leaveTo = useHandler((ghost: GhostTarget) => {
    setLeaving(null);
    if (ghost.pluginId !== undefined && ghost.screenId !== undefined) {
      void navigate({
        to: "/o/$org/apps/$app/plugins/$plugin",
        params: { org: params.org ?? "", app: appId, plugin: ghost.pluginId },
        search: { focus: ghost.screenId },
      });
    }
  });
  const onDragType = useHandler((t: string | null) => {
    widgetDrag.current = t;
    if (t === null) {
      dropHandlers.onDragEnd();
    }
  });
  const drawnValue = useCallback(
    (id: string, expr: string) => boundMarks.get(id)?.find((b) => b.expr === expr)?.shown,
    [boundMarks],
  );
  const heroCount = useCallback((id: string) => heroesOf(id).length, [heroesOf]);
  const newExperiment = useHandler(
    (search: { readonly target: string; readonly propType?: string }) =>
      void navigate({
        to: "/o/$org/apps/$app/experiments/new",
        params: { org: params.org ?? "", app: appId },
        search: { target: search.target, plugin: params.plugin, propType: search.propType },
      } as never),
  );
  const onPropExperiment = useCallback(
    (nodeId: string, prop: string, type: string) => newExperiment({ target: `prop:${nodeId}/${prop}`, propType: type }),
    [newExperiment],
  );
  const onPageExperiment = useCallback(
    (pageId: string) => newExperiment({ target: `page:${pageId}` }),
    [newExperiment],
  );
  const openRust = useCallback(() => {
    setRustSource(undefined);
    showOverlay("rust");
  }, [showOverlay]);
  const openFunction = useCallback(
    (name: string) => {
      setRustSource(name);
      showOverlay("rust");
    },
    [showOverlay],
  );
  const closeJson = useHandler(() => {
    clearJsonPath();
    overlays.hide();
  });
  const publish = useHandler(
    () =>
      void navigate({
        to: "/o/$org/apps/$app/publish",
        params: { org: params.org ?? "", app: appId },
      }),
  );
  const openProblems = useCallback(() => setConsoleRequest(problemsRequest), []);
  const barScreens = useKeptList(
    screens.map((x) => {
      const v = pageVariants.get(x.id);
      return { id: x.id, title: v === undefined ? x.title : m.variantScreen(x.title, v.variant, v.experiment) };
    }),
  );
  const viewMap = useMemo(
    () => (
      <ViewMap
        surface={surface}
        canvas={canvas}
        items={mapItems}
        labels={{ label: zoomText.viewMap, hide: zoomText.viewMapHide, show: zoomText.viewMapShow }}
        onView={viewMoved}
      />
    ),
    [surface, canvas, mapItems, zoomText, viewMoved],
  );
  const pluginName = pluginInfo?.name;
  const identity = useMemo(
    () => <PluginIdentity org={params.org} appId={params.app} plugin={pluginName} />,
    [params.org, params.app, pluginName],
  );
  const status = useMemo(
    () => <PluginStatus ids={selection.ids} index={index} validation={validation} onProblems={openProblems} />,
    [selection.ids, index, validation, openProblems],
  );
  const preview = useMemo(
    () => (
      <>
        {switcher}
        {bar}
      </>
    ),
    [switcher, bar],
  );

  return (
    <PaintThemeContext.Provider value={paint}>
      <StatePreviewContext.Provider value={statePreview}>
        <ListPreviewContext.Provider value={listPreview}>
          <BranchPreviewContext.Provider value={branchPreview}>
            <FormPreviewContext.Provider value={formPreview}>
              <MotionPreviewContext.Provider value={playMotion}>
                <LocalePreviewContext.Provider value={locale.preview}>
                  <ThemeRoundTripContext.Provider value={themeTrip}>
                    <InstancePreviewContext.Provider value={instancePreview}>
                      <TimelineOpenContext.Provider value={openTimelineOn}>
                        <section
                          ref={sectionRef}
                          className="plugin-canvas canvas-stage relative h-full w-full overflow-clip"
                          data-preview-theme={look.theme}
                          data-preview-platform={look.platform}
                        >
                          <MatrixOverlay
                            show={matrix}
                            onClose={closeMatrix}
                            render={look}
                            screen={workedOn(shown, interaction.selectedScreen, entryPage)}
                            style={styled}
                            createSurface={createSurface}
                          />
                          {/* biome-ignore lint/a11y/noInteractiveElementToNoninteractiveRole: the pan and zoom surface; its content is the screen list below */}
                          <canvas
                            key={theme.key}
                            role="application"
                            aria-label={m.title}
                            ref={canvasRef}
                            className="absolute inset-0 h-full w-full touch-none focus-visible:outline-2 focus-visible:-outline-offset-2"
                            tabIndex={0}
                            onDragOver={dropHandlers.onDragOver}
                            onDragLeave={dropHandlers.onDragLeave}
                            onDrop={dropHandlers.onDrop}
                            data-tool={interaction.tool}
                            onKeyDown={(e) => {
                              // A selection with a locked layer still moves the selection, but edits nothing.
                              const frozen = selection.ids.some((id) => locked.has(id));
                              const handled = handleKey(
                                {
                                  store,
                                  index,
                                  edit: frozen ? () => undefined : edit,
                                  docOf: (id) => screenOf.get(id),
                                },
                                e,
                              );
                              if (handled) {
                                e.preventDefault();
                              } else if (e.key === "Backspace" && canEdit && selection.ids.length > 0) {
                                // Delete is the registered command; Backspace deletes too, while the canvas has the focus.
                                e.preventDefault();
                                interaction.remove();
                              }
                            }}
                            {...interaction.handlers}
                          />
                          <DropThrough handlers={dropHandlers}>{interaction.element}</DropThrough>
                          <CanvasTimeline
                            timeline={timeline}
                            page={timelinePage}
                            scrubbed={scrubbed}
                            setMs={setTimelineMs}
                            canEdit={canEdit}
                            names={index.type}
                            selection={picked.ids}
                            screens={screens}
                            edit={editTimeline}
                            onClose={() => setOpenTimeline(undefined)}
                          />
                          <LiveHint on={tool === "interact"} text={m.liveHint} />
                          {assistant.over}
                          <DropThrough handlers={dropHandlers}>
                            <SpacingHandles
                              store={overlay}
                              surface={surface}
                              selection={selection}
                              index={index}
                              boxOf={boxOfNode}
                              nodeOf={nodeOf}
                              docOf={docOf}
                              edit={edit}
                              canEdit={canEdit}
                              locked={locked}
                              dims={dimensionsOf(paint)}
                              rtl={look.direction === "rtl"}
                            />
                            <ContextToolbar
                              active={tool === "select"}
                              store={overlay}
                              surface={surface}
                              selectionStore={store}
                              ids={selection.ids}
                              index={index}
                              boxOf={boxOfNode}
                              nodeOf={nodeOf}
                              docOf={docOf}
                              edit={edit}
                              canEdit={canEdit}
                              locked={locked}
                              onAction={openActions}
                              onDelete={removeSelected}
                            />
                            <TargetLabels
                              store={overlay}
                              surface={surface}
                              targets={ghostLayer.placed}
                              shownAt={ghostLayer.shownTarget}
                              onMoved={ghostLayer.onTargetMoved}
                            />
                            <InlineTextHost
                              editing={inlineEdit}
                              onDone={() => setInlineEdit(null)}
                              store={overlay}
                              surface={surface}
                              boxOf={boxOfNode}
                              screens={screens}
                              edit={edit}
                              schemaVersion={stateTarget.schemaVersion}
                              announce={setFocusNote}
                            />
                            <PagePartsHost
                              store={overlay}
                              surface={surface}
                              roots={roots}
                              screens={screens}
                              selection={selection}
                              selectionStore={store}
                              screenOf={screenOf}
                              edit={edit}
                              canEdit={canEdit}
                              look={look}
                              drawers={drawers}
                              onToggleDrawer={toggleDrawer}
                            />
                          </DropThrough>
                          <CanvasLoading label={m.loading} shown={firstLoad} />
                          {docs.isError && (
                            <p role="alert" className="absolute start-4 top-4 text-body">
                              {m.failed}
                            </p>
                          )}
                          {docs.isSuccess && screens.length === 0 && (
                            <p className="absolute start-4 top-4 text-body text-muted-foreground">{m.empty}</p>
                          )}
                          <p role="status" aria-live="polite" className="sr-only">
                            {announcement}
                          </p>
                          <p role="status" aria-live="polite" className="sr-only">
                            {focusNote}
                          </p>

                          <GhostLeaveDialog ghost={leaving} onCancel={stayHere} onOpen={leaveTo} />
                          {/* The previewed locale's direction and text scale are the screens' (the canvas draws them so); Studio's own
            panels keep Studio's. The screen list read to assistive technology is in the previewed locale. */}
                          <ol aria-label={m.screens} className="sr-only" dir={look.direction} lang={look.locale}>
                            {screens.map((s) => (
                              <li key={s.id}>
                                {s.title}
                                {pastFrame.has(s.id) && <span id={overflowId(s.id)}> {m.overflow(s.title)}</span>}
                              </li>
                            ))}
                          </ol>
                          <LeftDock
                            onDragType={onDragType}
                            title={pluginInfo?.name}
                            nativeWidgets={nativeWidgets}
                            screens={screens}
                            entryPage={entryPage}
                            index={index}
                            screenOf={screenOf}
                            selection={selection}
                            store={store}
                            edit={edit}
                            canEdit={canEdit}
                            surface={surface}
                            canvas={canvas}
                            documents={shownDocs}
                            onOpenState={showState}
                            onOpenData={showData}
                            onAskForData={askForData}
                            assets={assetsTab}
                          />
                          <DropThrough handlers={dropHandlers}>
                            <LinkLayer
                              surface={surface}
                              canvas={canvas}
                              widget={linkWidget}
                              screens={linkScreens}
                              canEdit={canEdit}
                              edit={edit}
                            />
                          </DropThrough>
                          {lane !== null && (
                            <LaneDialog
                              title={lane.title}
                              site={laneSite}
                              routes={laneRoutes}
                              canEdit={canEdit}
                              target={laneTarget}
                              onClose={() => setLane(null)}
                              onRedirect={(route) => {
                                if (laneSite !== undefined) {
                                  edit(lane.source, redirectRecipe(laneSite.nodeId, laneSite.link, route));
                                }
                                setLane(null);
                              }}
                              onRemove={() => {
                                if (laneSite !== undefined) {
                                  edit(lane.source, removeLinkRecipe(laneSite.nodeId, laneSite.link));
                                }
                                setLane(null);
                              }}
                            />
                          )}
                          {clipboardDialog}
                          <DeviceBayHost
                            canvasImage={canvasImage}
                            canvasLook={canvasLook}
                            onMatchDevice={matchDevice}
                            mocks={deviceMocks}
                            appId={params.app}
                            request={consoleRequest}
                            live={canSend}
                            validation={validation}
                            screens={screens}
                            store={store}
                            index={index}
                            selection={selection}
                            assets={assets}
                            screenOf={screenOf}
                            entryPage={entryPage}
                            fixes={problemFixes}
                            selectProblem={selectProblem}
                            onDeviceOverflow={devices.onOverflow}
                            onDeviceLink={devices.onLink}
                          />
                          {libraryDialog}
                          <SimulatorHost appId={params.app} locales={appLocales} nodeAction={nodeAction} />
                          <RuntimePinContext.Provider value={runtimePin}>
                            <RightDock
                              sizeClass={sizeClassOf(look.device.width)}
                              screenCosts={costsByScreen}
                              tabRequest={dockTab}
                              tests={tests}
                              screens={screens}
                              index={index}
                              screenOf={screenOf}
                              edit={edit}
                              editPage={editPage}
                              pathOf={pathOf}
                              problems={problems}
                              documents={shownDocs}
                              appDocuments={shownAppDocs}
                              sourceDocuments={pickerDocs}
                              validatePage={checked?.validatePage}
                              language={checked?.language}
                              drawnValue={drawnValue}
                              onPropExperiment={onPropExperiment}
                              decide={decide}
                              heroCount={heroCount}
                              onOpenJson={showJson}
                              onOpenLocalisation={showLocalisation}
                              onOpenState={showState}
                              schemaVersion={stateTarget.schemaVersion}
                              onOpenOverlay={showOverlay}
                              onOpenGraph={showGraph}
                              flows={flows}
                              types={types}
                              assistant={assistant.pane}
                              onOpenFlow={showFlow}
                              onOpenRust={openRust}
                              onOpenFunction={openFunction}
                            />
                          </RuntimePinContext.Provider>
                          <DesignersHost
                            open={overlays.open}
                            onClose={overlays.hide}
                            documents={shownDocs}
                            appDocuments={shownAppDocs}
                            validation={validation}
                          />
                          <JsonEditorHost
                            open={overlays.open === "json"}
                            onClose={closeJson}
                            path={jsonPath}
                            documents={shownDocs}
                            appDocuments={shownAppDocs}
                            screenOf={screenOf}
                            pathOf={pathOf}
                            validation={validation}
                          />
                          <RustEditorHost
                            open={overlays.open === "rust"}
                            onClose={overlays.hide}
                            sourceId={rustSource}
                          />
                          <ExtraOverlays
                            open={overlays.open}
                            onClose={overlays.hide}
                            documents={shownDocs}
                            appDocuments={shownAppDocs}
                            target={stateTarget}
                            validatePage={checked?.validatePage}
                          />
                          <ActionGraphHost
                            open={overlays.open === "graph"}
                            onClose={overlays.hide}
                            {...graphOf}
                            documents={shownDocs}
                            appDocuments={shownAppDocs}
                            screenOf={screenOf}
                            pathOf={pathOf}
                            validation={validation}
                          />
                          {shownDocs !== undefined && (
                            <ScreensController
                              a11y={a11yView}
                              onA11y={setA11yView}
                              badges={allBadges}
                              onBadges={setAllBadges}
                              {...(canEdit ? { onArrange } : {})}
                              onAskAi={askForScreen}
                              l10n={l10nView}
                              onL10n={setL10nView}
                              sizes={sizesView}
                              onSizes={setSizesView}
                              appId={appId}
                              pluginId={pluginId}
                              editorSessionId={editorSessionId}
                              documents={shownDocs}
                              appDocuments={shownAppDocs}
                              screens={barScreens}
                              onPageExperiment={onPageExperiment}
                              selectedScreen={interaction.selectedScreen}
                              tool={interaction.tool}
                              onTool={interaction.setTool}
                              request={screenRequest}
                              entryPage={entryPage}
                              percent={percent}
                              surface={surface}
                              onZoom={zoomBy}
                              onZoomReset={resetZoom}
                              onFit={fit}
                              viewMap={viewMap}
                              onShowScreen={showScreen}
                              identity={identity}
                              status={status}
                              onHistory={showHistory}
                              preview={preview}
                              canSend={canSend}
                              canPublish={canPublish}
                              onPublish={publish}
                            />
                          )}
                        </section>
                      </TimelineOpenContext.Provider>
                    </InstancePreviewContext.Provider>
                  </ThemeRoundTripContext.Provider>
                </LocalePreviewContext.Provider>
              </MotionPreviewContext.Provider>
            </FormPreviewContext.Provider>
          </BranchPreviewContext.Provider>
        </ListPreviewContext.Provider>
      </StatePreviewContext.Provider>
    </PaintThemeContext.Provider>
  );
}
