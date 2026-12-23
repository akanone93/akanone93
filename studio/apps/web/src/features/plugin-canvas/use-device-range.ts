// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { I18n } from "@lingui/core";
import type { RangeFinding, ScreenStyle } from "@plux/canvas";
import type { Problem } from "@plux/validator";
import { useCallback, useEffect, useMemo, useRef } from "react";
import { previewMessages } from "../preview/preview.messages.ts";
import type { PreviewDevice } from "../preview/switches.ts";
import {
  CURRENT_DEVICE,
  maxTextScaleOf,
  rangeConfigs,
  rangeProblems,
  rangeScreens,
  type ScaledCache,
} from "./device-range.ts";
import { type DocLike, jsonOf } from "./look.ts";
import { pluginCanvasMessages } from "./plugin-canvas.messages.ts";
import type { PlacedScreen } from "./scene.ts";
import type { CanvasSurface } from "./surface.ts";

/** How long the screens rest after a layout before the device range check runs: typing does not start one per key. */
export const RANGE_SETTLE_MS = 800;

/** What one device range check found, with the size of the canvas's own frame it was made for. */
export interface DeviceRange {
  readonly findings: readonly RangeFinding[];
  readonly width: number;
  readonly height: number;
}

/**
 * The device range check of the plugin canvas (build log row 453): once the screens have rested for `RANGE_SETTLE_MS`
 * after a layout, the canvas worker lays them out on every reference device at the default and the largest text scale,
 * between its frames, reusing the layouts of the screens that did not change, and `onChecked` receives what it found.
 * The returned function is called after each layout of the screens on a surface; a surface that cannot check (a stub)
 * leaves the problems to the frame shown. `designed` are the screens as their pages hold them: the values they scale
 * with the text are worked out again at each scale checked (build log row 488).
 */
export function useDeviceRange(
  designed: readonly PlacedScreen[],
  shown: readonly PlacedScreen[],
  style: ScreenStyle,
  device: PreviewDevice,
  appDocs: readonly DocLike[] | undefined,
  onChecked: (range: DeviceRange) => void,
): (surface: CanvasSurface) => void {
  const largest = useMemo(() => maxTextScaleOf(jsonOf(appDocs ?? [], "app")[0]), [appDocs]);
  const configs = useMemo(() => rangeConfigs(device, largest), [device, largest]);
  const latest = useRef({ designed, shown, style, configs, device, onChecked });
  latest.current = { designed, shown, style, configs, device, onChecked };
  // Each drawn root's text-scaled values, kept while it and its page's root are the same objects.
  const scaled = useRef<ScaledCache>(new WeakMap());
  const timer = useRef(0);
  const asked = useRef<CanvasSurface | null>(null);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  const schedule = useCallback((surface: CanvasSurface) => {
    window.clearTimeout(timer.current);
    if (surface.checkRange === undefined) {
      return;
    }
    asked.current = surface;
    timer.current = window.setTimeout(() => {
      // The live view's styles (scrolling inside the device) are not the design's: the range is checked as designed.
      const now = latest.current;
      const screens = rangeScreens(now.designed, now.shown, scaled.current);
      void surface.checkRange?.(screens, now.style, now.configs).then((found) => {
        if (found !== undefined && asked.current === surface) {
          latest.current.onChecked({ findings: found, width: now.device.width, height: now.device.height });
        }
      });
    }, RANGE_SETTLE_MS);
  }, []);
  return schedule;
}

/**
 * The problems of the range check in the reader's words: the devices by their preset names (the canvas's own frame,
 * when it is none of them, by its size) joined as a list, and the text scales as numbers of the reader's locale.
 */
export function deviceRangeProblems(
  range: DeviceRange,
  documents: readonly { readonly path: string; readonly kind: string; readonly parsed: unknown }[],
  i18n: I18n,
): Problem[] {
  const m = pluginCanvasMessages(i18n);
  const names = previewMessages(i18n).frameNames as Readonly<Record<string, string>>;
  const scale = new Intl.NumberFormat(i18n.locale, { maximumFractionDigits: 2 });
  const list = new Intl.ListFormat(i18n.locale, { type: "conjunction" });
  return rangeProblems(
    range.findings,
    documents,
    (f, widget, devices) =>
      m.rangeOverflow({
        widget,
        side: f.side,
        pixels: f.pixels,
        where: f.where,
        limit: f.limit ?? 0,
        devices,
        scale: f.scaleFrom === undefined ? "none" : scale.format(f.scaleFrom),
        moreAt: f.moreAt === undefined ? "none" : scale.format(f.moreAt),
      }),
    (id) => (id === CURRENT_DEVICE ? m.rangeCurrentFrame(range.width, range.height) : (names[id] ?? id)),
    (all) => list.format(all),
  );
}
