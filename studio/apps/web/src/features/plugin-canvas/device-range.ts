// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { RangeConfig, RangeFinding } from "@plux/canvas";
import type { Problem } from "@plux/validator";
import { pointerOf } from "../panels/properties-model.ts";
import { type DeviceFrame, frameCatalogue, framePadding, sizeClassOf } from "../preview/frames.ts";
import type { PreviewDevice } from "../preview/switches.ts";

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
 * has none) and the devices' names joined as a list (`deviceName`).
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
    return page === undefined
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
