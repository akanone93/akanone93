// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import arabicRegular from "@fontsource/noto-sans-arabic/files/noto-sans-arabic-arabic-400-normal.woff2?url";
import arabicBold from "@fontsource/noto-sans-arabic/files/noto-sans-arabic-arabic-700-normal.woff2?url";
import {
  CanvasHost,
  type CanvasOptions,
  type FontRequest,
  type FontSource,
  type GridStyle,
  type InteractionKind,
  type RangeConfig,
  type RangeFinding,
  type RangeScreen,
  type SceneOp,
  type ScreenDocument,
  type ScreenHeight,
  type ScreenStyle,
  type WorkerLike,
} from "@plux/canvas";
import { canvasWorkerScriptURL } from "../../lib/trusted-worker.ts";
import canvasWorkerURL from "./canvas-worker.ts?worker&url";
import { ICON_FONTS, loadIconNames } from "./icons.ts";

/**
 * The canvas-local CSS point of the page point (`clientX`, `clientY`), for a
 * canvas whose bounding rectangle is `rect`: `zoomAbout` and hit-testing take
 * canvas-local coordinates, pointer events give page ones.
 */
export function canvasPoint(
  rect: { readonly left: number; readonly top: number },
  clientX: number,
  clientY: number,
): { x: number; y: number } {
  return { x: clientX - rect.left, y: clientY - rect.top };
}

/** The part of the canvas host the plugin canvas uses; a stub in tests. */
export interface CanvasSurface {
  /** Replaces the scene with `screens`, laid out in the canvas worker; resolves with their content heights. */
  layoutScreens(screens: readonly ScreenDocument[], style: ScreenStyle): Promise<readonly ScreenHeight[]>;
  setViewport(x: number, y: number, zoom: number): void;
  pan(dx: number, dy: number): void;
  zoomAbout(factor: number, x: number, y: number): void;
  /** Item IDs under a CSS point / meeting a CSS rectangle, topmost first (main-thread hit-testing). */
  hitTest?(x: number, y: number): string[];
  hitTestRect?(rect: { l: number; t: number; r: number; b: number }, mode: "intersect" | "contain"): string[];
  setSelection?(ids: readonly string[]): void;
  /** World rectangle of an item. */
  boundsOf?(id: string): { l: number; t: number; r: number; b: number } | undefined;
  /** Shows where a drop inserts, or a marquee, in world coordinates; null hides it. No alignment guides (ADR-0110). */
  setIndicator?(indicator: { l: number; t: number; r: number; b: number } | null): void;
  /**
   * Applies scene patches (ghosts, arrows, the pulse); they stay until a layout replaces the scene, the first or one in a
   * style of another value (`scenesReplaced`).
   */
  patch?(ops: readonly SceneOp[]): void;
  /** How many times a layout replaced the scene; the patched items were gone after each (#289). 0 in a stub. */
  readonly scenesReplaced?: number;
  /**
   * The device range check (build log row 453): `screens` laid out in the canvas worker on every one of `configs`,
   * between its frames; resolves with the overflows and where each happens, or undefined when a newer check superseded
   * it. A stub without it leaves the canvas's problems to the frame it shows.
   */
  checkRange?(
    screens: readonly RangeScreen[],
    style: ScreenStyle,
    configs: readonly RangeConfig[],
  ): Promise<readonly RangeFinding[] | undefined>;
  /** The PNG of scene item `id` rendered in the worker, `width` pixels wide, or null (STU-052). */
  thumbnail?(id: string, width: number, content?: boolean): Promise<Uint8Array | null>;
  /** Makes encoded images available to scene items under their keys. */
  setImages?(images: readonly { key: string; bytes: Uint8Array }[]): void;
  /** Pauses (`true`) or resumes the worker's drawing; the scene and view are kept (STU-063). */
  setPaused?(paused: boolean): void;
  /** Follows a new size of the canvas element, in CSS pixels. */
  resize?(width: number, height: number, dpr: number): void;
  /**
   * Starts (`true`) or ends (`false`) a pan or zoom gesture. While one runs the worker keeps the rendered base and the
   * host scales and moves it, so a burst of wheel steps does not re-render the scene at every step (M-12).
   */
  gesture?(kind: Exclude<InteractionKind, "drag">, active: boolean): void;
  readonly viewport: { readonly x: number; readonly y: number; readonly zoom: number };
  /**
   * Calls `changed` after each change of the view or the canvas's size and when the surface is disposed; returns what
   * ends it. A reader of the view then needs no frame of its own while nothing moves. A stub without it is read once a
   * frame.
   */
  onView?(changed: () => void): () => void;
  dispose(): void;
}

export interface SurfaceSize {
  readonly width: number;
  readonly height: number;
  readonly dpr: number;
  /** The colour under the scene as 0xRRGGBBAA; the plugin canvas's porcelain when absent. */
  readonly background?: number;
  /** The dot grid drawn on the background; none when absent. */
  readonly grid?: GridStyle;
  /** How the view reaches the screen and how much detail low zoom keeps (`CanvasOptions`); the defaults when absent. */
  readonly present?: CanvasOptions["present"];
  readonly detail?: CanvasOptions["detail"];
  /** The host app's font files (STU-006), read before the worker starts; absent when the page has none. */
  readonly hostFonts?: () => Promise<readonly FontSource[]>;
  /** The app's own font assets by their declared family (ADR-0032), read before the worker starts; absent when the page has none. */
  readonly deviceFonts?: () => Promise<readonly FontSource[]>;
  /** The bundled faces the app's texts need beyond Roboto and Noto (`useScriptFonts`), read before the worker starts. */
  readonly scriptFonts?: () => Promise<readonly FontSource[]>;
}

/**
 * The fonts the canvas asks for: the app's own assets rank first, then the host's, then Roboto and Noto, then the
 * bundled faces the app's texts need (Ethiopic, symbols).
 */
export function fontRequest(
  device: readonly FontSource[],
  host: readonly FontSource[],
  script: readonly FontSource[] = [],
): FontRequest {
  return {
    device,
    host,
    roboto: toSource(FONT_FILES[0] as readonly [string, string]),
    noto: [...[...FONT_FILES.slice(1), ...NOTO_FILES].map(toSource), ...script],
    sfPro: false,
    icons: ICON_FONTS,
  };
}

/** Starts a surface on `canvas`. */
export type SurfaceFactory = (canvas: HTMLCanvasElement, size: SurfaceSize) => CanvasSurface;

/** Roboto and Noto Sans, regular and bold; Vite emits them as hashed assets. */
const FONT_FILES: readonly (readonly [string, string])[] = [
  ["Roboto", new URL("./fonts/Roboto_400Regular.ttf", import.meta.url).href],
  ["Roboto", new URL("./fonts/Roboto_700Bold.ttf", import.meta.url).href],
];
const NOTO_FILES: readonly (readonly [string, string])[] = [
  ["Noto Sans", new URL("./fonts/NotoSans_400Regular.ttf", import.meta.url).href],
  ["Noto Sans", new URL("./fonts/NotoSans_700Bold.ttf", import.meta.url).href],
  // Arabic, which Noto Sans does not cover (PC-32): the Noto Sans Arabic files Studio's own interface ships. The
  // device draws Arabic in its system face, so an Arabic text raises the "device preview is authoritative" notice.
  ["Noto Sans Arabic", arabicRegular],
  ["Noto Sans Arabic", arabicBold],
];

const toSource = ([family, url]: readonly [string, string]): FontSource => ({ family, url });

/**
 * The faces the canvas draws texts in by default, with their weights, for the page to load too: a text edited in place
 * is shown in the same face as the canvas draws it (#242).
 */
export const CANVAS_FONT_FACES: readonly { readonly family: string; readonly weight: number; readonly url: string }[] =
  [...FONT_FILES, ...NOTO_FILES].map(([family, url], i) => ({ family, url, weight: i % 2 === 0 ? 400 : 700 }));

/** What a font loader answers; none when there is no loader or it fails, so the canvas still opens. */
function fontsOf(load: (() => Promise<readonly FontSource[]>) | undefined): Promise<readonly FontSource[]> {
  const none = (): readonly FontSource[] => [];
  return (load?.() ?? Promise.resolve(none())).catch(none);
}

/** The browser surface: the canvas host on a bundled worker, started once its fonts are loaded. */
export const browserSurface: SurfaceFactory = (canvas, size) => {
  let host: CanvasHost | null = null;
  let disposed = false;
  let view = { x: 0, y: 0, zoom: 1 };
  const queued: ((h: CanvasHost) => void)[] = [];
  const followers = new Set<() => void>();
  const moved = (): void => {
    for (const changed of [...followers]) {
      changed();
    }
  };
  const run = (action: (h: CanvasHost) => void): void => {
    if (host) {
      action(host);
    } else if (!disposed) {
      queued.push(action);
    }
  };
  /** Runs what changes the view or its size and says so: at once, and again when a queued one reaches the host. */
  const move = (action: (h: CanvasHost) => void): void => {
    const waits = host === null;
    run((h) => {
      action(h);
      moved();
    });
    if (waits) {
      moved();
    }
  };
  // A canvas hands its control to a worker once. React's development double mount disposes the first
  // surface in the same task it was made, so the transfer waits for a microtask and skips a disposed surface.
  const start = async (): Promise<void> => {
    if (disposed) {
      return;
    }
    const [deviceFonts, hostFonts, scriptFonts, icons] = await Promise.all([
      fontsOf(size.deviceFonts),
      fontsOf(size.hostFonts),
      fontsOf(size.scriptFonts),
      // Without the names, icons stay placeholders.
      loadIconNames().catch(() => undefined),
    ]);
    if (disposed) {
      return;
    }
    CanvasHost.create(
      canvas,
      // Only the dimensions go to the worker: the font loaders are functions, which a message cannot carry.
      { width: size.width, height: size.height, dpr: size.dpr },
      {
        renderer: "auto",
        tileSize: 512,
        background: size.background ?? 0xf2f4f9ff,
        ...(size.grid === undefined ? {} : { grid: size.grid }),
        ...(size.present === undefined ? {} : { present: size.present }),
        ...(size.detail === undefined ? {} : { detail: size.detail }),
        fonts: [],
        fontFamily: "Noto Sans",
        measureFrames: false,
        ...(icons === undefined ? {} : { icons }),
      },
      {
        createWorker: () =>
          new Worker(canvasWorkerScriptURL(canvasWorkerURL, window, import.meta.env.DEV), {
            type: "module",
          }) as unknown as WorkerLike,
        mainThread: () => {
          throw new Error("the plugin canvas needs a worker");
        },
      },
      {
        request: fontRequest(deviceFonts, hostFonts, scriptFonts),
        deps: { fetchFont: (url) => fetch(url).then((r) => r.arrayBuffer()) },
      },
    )
      .then((created) => {
        if (disposed) {
          created.dispose();
          return;
        }
        host = created;
        for (const action of queued.splice(0)) {
          action(created);
        }
      })
      .catch(() => undefined);
  };
  queueMicrotask(() => void start());
  return {
    layoutScreens: (screens, style) =>
      new Promise((resolve) => run((h) => void h.layoutScreens(screens, style).then(resolve))),
    setViewport: (x, y, zoom) => {
      // A view that is not finite is never kept (#212): the worker's viewport refuses it too.
      if (![x, y, zoom].every(Number.isFinite)) {
        return;
      }
      view = { x, y, zoom };
      move((h) => h.setViewport(x, y, zoom));
    },
    patch: (ops) => run((h) => h.patch(ops)),
    checkRange: (screens, style, configs) =>
      new Promise((resolve) => run((h) => void h.checkRange(screens, style, configs).then(resolve))),
    thumbnail: (id, width, content) =>
      new Promise((resolve) => run((h) => void h.thumbnail(id, width, content).then(resolve))),
    setImages: (images) => run((h) => h.setImages(images)),
    setPaused: (paused) => run((h) => h.setPaused(paused)),
    resize: (width, height, dpr) => move((h) => h.resize(width, height, dpr)),
    pan: (dx, dy) => move((h) => h.pan(dx, dy)),
    zoomAbout: (factor, x, y) => move((h) => h.zoomAbout(factor, x, y)),
    gesture: (kind, active) => run((h) => (active ? h.startInteraction(kind) : h.endInteraction(kind))),
    hitTest: (x, y) => host?.hitTest(x, y) ?? [],
    hitTestRect: (rect, mode) => host?.hitTestRect(rect, mode) ?? [],
    boundsOf: (id) => host?.boundsOf(id),
    setIndicator: (i) => run((h) => h.setIndicator(i)),
    setSelection: (ids) => run((h) => h.setSelection(ids)),
    get viewport() {
      return host ? host.viewport : view;
    },
    get scenesReplaced() {
      return host?.scenesReplaced ?? 0;
    },
    onView: (changed) => {
      followers.add(changed);
      return () => void followers.delete(changed);
    },
    dispose: () => {
      disposed = true;
      host?.dispose();
      moved();
    },
  };
};
