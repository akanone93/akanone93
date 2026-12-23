// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { RangeConfig, RangeFinding, RangeScaled, RangeScreen } from "@plux/canvas";
import type { Problem } from "@plux/validator";
import { pointerOf } from "../panels/properties-model.ts";
import { type DeviceFrame, frameCatalogue, framePadding, sizeClassOf } from "../preview/frames.ts";
import type { PreviewDevice } from "../preview/switches.ts";
import { COPY_MARK } from "./list-preview.ts";
import { UNDER } from "./page-routes.ts";
import type { Node } from "./plugin-model.ts";
import type { PlacedScreen } from "./scene.ts";

/**
 * The device range the canvas checks its screens on (build log row 453): the phones STU-057 names — small Android,
 * iPhone SE, Galaxy A-series, iPhone, Pixel and iPhone Pro Max — at text scale 1 and at the largest the app supports,
 * so a Row or Column cut on a phone the developer does not have open is found without switching frames. A foldable, an
 * iPad and a desktop window join for the screens that change with the window's size class, and for every screen when
 * the canvas's own frame is not a phone's; a frame of another size than those joins as the current frame.
 */

/** The phones every screen is checked on, by frame id. */
const PHONES: readonly string[] = ["android-small", "iphone-se", "galaxy-a", "iphone", "pixel", "iphone-pro-max"];
/** The wider frames, one per size class above compact and the foldable (WGT-010). */
const WIDE: readonly string[] = ["foldable", "ipad", "desktop"];
/** The id of the canvas's own frame when it is none of the presets. */
export const CURRENT_DEVICE = "current";
/** The largest text scale checked when the app declares none (A11Y-005: Studio previews up to 2). */
export const DEFAULT_MAX_TEXT_SCALE = 2;

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/**
 * The largest text scale the app supports: the largest its golden matrix renders (`goldens.matrix.textScales`, TST-003)
 * when that is above 1, else 2.
 */
export function maxTextScaleOf(app: unknown): number {
  const goldens = isObj(app) ? app["goldens"] : undefined;
  const matrix = isObj(goldens) ? goldens["matrix"] : undefined;
  const scales = isObj(matrix) ? matrix["textScales"] : undefined;
  const declared = Array.isArray(scales) ? scales.filter((s): s is number => typeof s === "number" && s > 1) : [];
  return declared.length === 0 ? DEFAULT_MAX_TEXT_SCALE : Math.max(...declared);
}

/** The configs of one device: at text scale 1 and at `largest`. */
function configsOf(
  device: string,
  size: { readonly width: number; readonly height: number },
  padding: RangeConfig["padding"],
  largest: number,
  adaptiveOnly: boolean,
): RangeConfig[] {
  return [1, largest].map((textScale) => ({
    device,
    width: size.width,
    height: size.height,
    padding,
    textScale,
    ...(adaptiveOnly ? { adaptiveOnly: true } : {}),
  }));
}

const byId = (id: string): DeviceFrame | undefined => frameCatalogue.find((f) => f.id === id);

/** The configs the screens are checked on, given the canvas's own device and the app's largest text scale. */
export function rangeConfigs(current: PreviewDevice, largest: number): RangeConfig[] {
  // On a tablet, a foldable or a desktop window, every screen is checked on the wide frames too.
  const wideFrame = sizeClassOf(current.width) !== "compact";
  const out: RangeConfig[] = [];
  for (const id of [...PHONES, ...WIDE]) {
    const frame = byId(id);
    if (frame !== undefined) {
      out.push(...configsOf(id, frame, framePadding(frame, "portrait"), largest, WIDE.includes(id) && !wideFrame));
    }
  }
  if (!out.some((c) => c.width === current.width && c.height === current.height)) {
    out.push(...configsOf(CURRENT_DEVICE, current, current.padding, largest, false));
  }
  return out;
}

/** The words of a finding: the widget, by how much, where, and the devices by their names. */
export type RangeWords = (finding: RangeFinding, widget: string, devices: string) => string;

/** The page documents the canvas draws, as `usePageChecks` takes them. */
interface PageDoc {
  readonly path: string;
  readonly kind: string;
  readonly parsed: unknown;
}

/**
 * The findings of the range check as problems: each a `PLX-4001` warning, as the canvas's own for the frame it shows,
 * at its node's pointer in the page whose id is its screen's, worded by `words` with the widget's type (its id when it
 * has none) and the devices' names joined as a list (`deviceName`). A cut in the page a dialog or sheet is drawn over
 * (its ids marked `UNDER`) is that page's, found on its own screen: under the sheet it was listed again, at the sheet's
 * root (build log row 488).
 */
export function rangeProblems(
  findings: readonly RangeFinding[],
  documents: readonly PageDoc[],
  words: RangeWords,
  deviceName: (id: string) => string,
  list: (names: readonly string[]) => string,
): Problem[] {
  const pages = new Map<string, PageDoc>();
  for (const d of documents) {
    const id = d.kind === "page" && isObj(d.parsed) ? d.parsed["id"] : undefined;
    if (typeof id === "string") {
      pages.set(id, d);
    }
  }
  return findings.flatMap((f) => {
    const page = pages.get(f.screen);
    return page === undefined || f.id.startsWith(UNDER)
      ? []
      : [
          {
            code: "PLX-4001",
            severity: "warning" as const,
            file: page.path,
            path: pointerOf(page.parsed, f.id) ?? "/root",
            message: words(f, f.type === "" ? f.id : f.type, list(f.devices.map(deviceName))),
          },
        ];
  });
}

/** An expression that reads the text scale. */
const READS_TEXT_SCALE = /\bdevice\??\.textScale\b/;

/** The values of a node's props bound to an expression of the text scale, by their paths from the node. */
function textScaledPaths(node: Obj): { path: string[]; expr: string }[] {
  const out: { path: string[]; expr: string }[] = [];
  const walk = (v: unknown, path: string[]): void => {
    if (Array.isArray(v)) {
      for (const [i, x] of v.entries()) {
        walk(x, [...path, String(i)]);
      }
      return;
    }
    if (!isObj(v)) {
      return;
    }
    const expr = v["$expr"];
    if (typeof expr === "string") {
      if (READS_TEXT_SCALE.test(expr)) {
        out.push({ path, expr });
      }
      return;
    }
    for (const [k, x] of Object.entries(v)) {
      walk(x, [...path, k]);
    }
  };
  walk(node["props"], ["props"]);
  return out;
}

/** Calls `visit` on every node of a tree, its children and slots after it. */
function eachNode(root: unknown, visit: (n: Obj) => void): void {
  const pending: unknown[] = [root];
  for (let n = pending.shift(); n !== undefined; n = pending.shift()) {
    if (!isObj(n)) {
      continue;
    }
    visit(n);
    const slots = isObj(n["slots"]) ? Object.values(n["slots"]).flat() : [];
    pending.push(...(Array.isArray(n["children"]) ? n["children"] : []), ...slots);
  }
}

/**
 * The values of the drawn tree `drawn` that its page, `designed`, scales with the text (build log row 488): for each
 * widget drawn from a node whose props read `device.textScale` — the node itself or a list's copy of it
 * (`<id>~item<n>`), of the same type — the expression and where its value is. The canvas drew them at its own text
 * scale; the range check works them out at each scale it checks. The page a dialog or sheet is drawn over is left out.
 */
export function textScaledOf(designed: Node | undefined, drawn: Node | undefined): RangeScaled[] {
  const own = new Map<string, { type: unknown; values: { path: string[]; expr: string }[] }>();
  eachNode(designed, (n) => {
    const values = textScaledPaths(n);
    if (values.length > 0 && typeof n["id"] === "string") {
      own.set(n["id"], { type: n["type"], values });
    }
  });
  const out: RangeScaled[] = [];
  if (own.size === 0) {
    return out;
  }
  eachNode(drawn, (n) => {
    const id = typeof n["id"] === "string" ? n["id"] : "";
    const from = id.startsWith(UNDER) ? undefined : own.get(id.split(COPY_MARK)[0] ?? id);
    if (from !== undefined && from.type === n["type"]) {
      out.push(...from.values.map((v) => ({ id, ...v })));
    }
  });
  return out;
}

/** Each drawn root's text-scaled values, with the page root they were found from. */
export type ScaledCache = WeakMap<Node, { readonly designed: Node | undefined; readonly scaled: RangeScaled[] }>;

/**
 * The screens to check: each drawn screen of `shown` with the values its page, in `designed`, scales with the text
 * (`textScaledOf`), kept in `cache` while the drawn root and its page's root are the same objects.
 */
export function rangeScreens(
  designed: readonly PlacedScreen[],
  shown: readonly PlacedScreen[],
  cache: ScaledCache,
): RangeScreen[] {
  const pages = new Map(designed.map((s) => [s.id, s.root]));
  return shown.map((s): RangeScreen => {
    const root = s.root ?? null;
    if (s.root === undefined) {
      return { id: s.id, root };
    }
    const page = pages.get(s.id);
    let kept = cache.get(s.root);
    if (kept === undefined || kept.designed !== page) {
      kept = { designed: page, scaled: textScaledOf(page, s.root) };
      cache.set(s.root, kept);
    }
    return kept.scaled.length === 0 ? { id: s.id, root } : { id: s.id, root, scaled: kept.scaled };
  });
}
