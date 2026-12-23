// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * The device range check (build log row 453): every screen laid out again across a reference set of device frames and
 * at the default and the largest text scale, as Android Studio's Compose UI Check and Xcode's preview variants lay one
 * screen out across reference devices, so a Row or Column cut at its box's edge on some phones is found without
 * switching the canvas's frame by hand. Each widget and side becomes one finding that names where it happens: on every
 * device, below a width or a height (the boundary searched between the presets to the logical pixel), on some devices,
 * or only from a text scale on (searched in tenths). Layouts are cached by screen and device, so a check after an edit
 * lays out only the screens that changed; the worker runs it between frames (`Pace`).
 */

import {
  atSizeClass,
  type FlexOverflow,
  layoutScreen,
  type ParagraphEngine,
  TextDirection,
  type WidgetNode,
} from "@plux/layout";
import type { RangeConfig, RangeFinding, RangeScreen, RangeWhere, ScreenStyle } from "./protocol.ts";
import { atTextScale } from "./text-scaled.ts";

/**
 * How the check paces itself: resolves true to go on with the next layout, false when the check was superseded. The
 * worker yields to its frames and its other messages here; a test goes on at once.
 */
export interface Pace {
  next(): Promise<boolean>;
}

const goOn: Pace = { next: () => Promise.resolve(true) };

/** One layout's overflows, by `<id>|<side>`. */
type Cuts = ReadonlyMap<string, FlexOverflow>;

const keyOf = (o: { readonly id: string; readonly side: string }): string => `${o.id}|${o.side}`;
const configKey = (c: Omit<RangeConfig, "device" | "adaptiveOnly">): string =>
  `${c.width}x${c.height}@${c.textScale}:${c.padding.top},${c.padding.right},${c.padding.bottom},${c.padding.left}`;

/** Text scales are searched in tenths. */
const SCALE_STEP = 0.1;

/**
 * Whether `root` changes with the window's size class: a node with `responsive` layers or shown only in some size
 * classes, or a `Responsive`. Only such a screen is laid out on a tablet or a foldable.
 */
export function adaptsToSizeClass(root: WidgetNode | null): boolean {
  if (root === null) {
    return false;
  }
  if (atSizeClass(root, 600) !== root || atSizeClass(root, 840) !== root) {
    return true;
  }
  const pending: WidgetNode[] = [root];
  for (let node = pending.pop(); node !== undefined; node = pending.pop()) {
    if (node.type === "Responsive") {
      return true;
    }
    pending.push(...(node.children ?? []), ...Object.values(node.slots ?? {}).flat());
  }
  return false;
}

/** Thrown inside a check when its pace says it was superseded; `check` answers undefined then. */
class Superseded extends Error {}

/**
 * Lays screens out across a range and keeps each layout's overflows, by screen root and device: a check after an edit
 * lays out again only the screens whose root changed. A style of another value (theme, paint, direction, locale)
 * starts afresh.
 */
export class RangeChecker {
  private styleKey = "";
  private cache = new Map<string, Cuts>();
  /** How many layouts the checker made; tests read it. */
  laidOut = 0;

  /**
   * The findings of `screens` across `configs` in `style`, or undefined when `pace` says the check was superseded. The
   * configs at the smallest text scale are the default ones, those at the largest the large-text ones.
   */
  async check(
    screens: readonly RangeScreen[],
    style: ScreenStyle,
    configs: readonly RangeConfig[],
    engine: ParagraphEngine,
    pace: Pace = goOn,
  ): Promise<RangeFinding[] | undefined> {
    // What a config sets (the size, the text scale, the system areas) is not part of the style's key.
    const styleKey = JSON.stringify({
      ...style,
      chrome: undefined,
      deviceHeight: 0,
      textScale: 0,
      theme: { ...style.theme, width: 0 },
    });
    if (styleKey !== this.styleKey) {
      this.styleKey = styleKey;
      this.cache = new Map();
    }
    const used = new Map<string, Cuts>();
    const out: RangeFinding[] = [];
    try {
      for (const screen of screens) {
        out.push(...(await this.screenFindings(screen, style, configs, engine, pace, used)));
      }
    } catch (error) {
      if (error instanceof Superseded) {
        return undefined;
      }
      throw error;
    }
    this.cache = used;
    return out;
  }

  /** One screen's findings: laid out on its configs (the wide ones only when it adapts), its boundaries searched. */
  private async screenFindings(
    screen: RangeScreen,
    style: ScreenStyle,
    configs: readonly RangeConfig[],
    engine: ParagraphEngine,
    pace: Pace,
    used: Map<string, Cuts>,
  ): Promise<RangeFinding[]> {
    // The values the page scales with the text are worked out at each config's scale (build log row 488).
    const rootKey = JSON.stringify([screen.root, screen.scaled ?? []]);
    const roots = new Map<number, WidgetNode | null>();
    const rootAt = (textScale: number): WidgetNode | null => {
      let root = roots.get(textScale);
      if (root === undefined) {
        root = atTextScale(screen.root, screen.scaled, textScale);
        roots.set(textScale, root);
      }
      return root;
    };
    const adaptive = adaptsToSizeClass(screen.root);
    const cuts: CutsAt = async (c) => {
      const key = `${configKey(c)}|${rootKey}`;
      const known = used.get(key) ?? this.cache.get(key);
      if (known !== undefined) {
        used.set(key, known);
        return known;
      }
      if (!(await pace.next())) {
        throw new Superseded();
      }
      const found = this.layOut(rootAt(c.textScale), style, c, engine);
      used.set(key, found);
      return found;
    };
    const laid: { config: RangeConfig; cuts: Cuts }[] = [];
    for (const config of configs.filter((c) => adaptive || c.adaptiveOnly !== true)) {
      laid.push({ config, cuts: await cuts(config) });
    }
    const found: RangeFinding[] = [];
    for (const [key, o] of cutsOf(laid)) {
      found.push(await findingOf(screen.id, key, o, laid, cuts));
    }
    return found;
  }

  /** The overflows of one layout of `root`; none when the layout fails (the canvas draws the screen's frame alone). */
  private layOut(
    root: WidgetNode | null,
    style: ScreenStyle,
    c: Omit<RangeConfig, "device" | "adaptiveOnly">,
    engine: ParagraphEngine,
  ): Cuts {
    this.laidOut++;
    try {
      const { flexOverflows } = layoutScreen(root, {
        engine,
        theme: { ...style.theme, width: c.width },
        deviceHeight: c.height,
        textScale: c.textScale,
        ...(style.textDirection === undefined ? {} : { textDirection: style.textDirection }),
        ...(style.locale === undefined ? {} : { locale: style.locale }),
        ...(style.paint === undefined
          ? {}
          : { paint: { ...style.paint, rtl: style.textDirection === TextDirection.rtl } }),
        viewPadding: c.padding,
        findingsOnly: true,
      });
      return new Map((flexOverflows ?? []).map((o) => [keyOf(o), o]));
    } catch {
      return new Map();
    }
  }
}

type Laid = readonly { readonly config: RangeConfig; readonly cuts: Cuts }[];
type CutsAt = (c: Omit<RangeConfig, "device" | "adaptiveOnly">) => Promise<Cuts>;

/** Every widget and side cut in some layout, once each, in the order first found. */
function cutsOf(laid: Laid): Map<string, FlexOverflow> {
  const keys = new Map<string, FlexOverflow>();
  for (const l of laid) {
    for (const [k, o] of l.cuts) {
      if (!keys.has(k)) {
        keys.set(k, o);
      }
    }
  }
  return keys;
}

/**
 * The finding of one widget and side (`key`) on a screen: where it is cut at the default text scale, or, when only at
 * the largest, from which scale on; by up to how much there; and whether more devices are cut at the largest scale.
 */
async function findingOf(
  screen: string,
  key: string,
  o: FlexOverflow,
  laid: Laid,
  cuts: CutsAt,
): Promise<RangeFinding> {
  const scales = laid.map((l) => l.config.textScale);
  const base = Math.min(...scales);
  const largest = Math.max(...scales);
  const at = (scale: number) => laid.filter((l) => l.config.textScale === scale);
  const atBase = at(base).filter((l) => l.cuts.has(key));
  const atLargest = at(largest).filter((l) => l.cuts.has(key));
  const scaled = atBase.length === 0;
  const hit = scaled ? atLargest : atBase;
  const where = await whereOf(key, o.side, hit, scaled ? at(largest) : at(base), cuts);
  const scaleFrom = scaled && largest > base ? await smallestScale(key, hit, base, largest, cuts) : undefined;
  const more = !scaled && atLargest.some((l) => !atBase.some((b) => b.config.device === l.config.device));
  return {
    screen,
    id: o.id,
    type: o.type,
    side: o.side,
    pixels: Math.max(...hit.map((l) => l.cuts.get(key)?.pixels ?? 0)),
    devices: devicesOf(hit),
    ...where,
    ...(scaleFrom === undefined ? {} : { scaleFrom }),
    ...(more ? { moreAt: largest } : {}),
  };
}

/** The devices of some layouts, once each, narrowest first. */
function devicesOf(laid: Laid): string[] {
  const seen = new Map<string, number>();
  for (const l of laid) {
    if (!seen.has(l.config.device)) {
      seen.set(l.config.device, l.config.width);
    }
  }
  return [...seen.entries()].sort((a, b) => a[1] - b[1]).map(([d]) => d);
}

/**
 * Where the layouts `hit` of `all` (one text scale) are: every one; all those narrower (or, for a cut at the bottom,
 * first those shorter) than the rest, with the boundary searched to the logical pixel on the nearest device that is
 * not cut; or some.
 */
async function whereOf(
  key: string,
  side: "bottom" | "right",
  hit: Laid,
  all: Laid,
  cuts: CutsAt,
): Promise<{ where: RangeWhere; limit?: number }> {
  const missed = all.filter((l) => !hit.includes(l));
  if (missed.length === 0) {
    return { where: "every" };
  }
  const dims: readonly ("width" | "height")[] = side === "right" ? ["width", "height"] : ["height", "width"];
  for (const dim of dims) {
    const top = Math.max(...hit.map((l) => l.config[dim]));
    const nearest = missed.reduce((a, b) => (b.config[dim] < a.config[dim] ? b : a));
    if (top < nearest.config[dim]) {
      return {
        where: dim === "width" ? "narrow" : "short",
        limit: await boundary(key, dim, top, nearest.config, cuts),
      };
    }
  }
  return { where: "some" };
}

/**
 * The smallest size along `dim`, above `top` (cut on some device) and at most `config`'s (not cut), at which `config`
 * with that size is not cut at `key`: a binary search in logical pixels.
 */
async function boundary(
  key: string,
  dim: "width" | "height",
  top: number,
  config: RangeConfig,
  cuts: CutsAt,
): Promise<number> {
  let lo = top;
  let hi = config[dim];
  while (hi - lo > 1) {
    const mid = Math.floor((lo + hi) / 2);
    const found = await cuts(dim === "width" ? { ...config, width: mid } : { ...config, height: mid });
    if (found.has(key)) {
      lo = mid;
    } else {
      hi = mid;
    }
  }
  return hi;
}

/** The smallest text scale, in tenths above `base`, at which any of `hit` is cut at `key`. */
async function smallestScale(key: string, hit: Laid, base: number, largest: number, cuts: CutsAt): Promise<number> {
  const steps = Math.round((largest - base) / SCALE_STEP);
  const scaleAt = (step: number) => Math.round((base + step * SCALE_STEP) * 100) / 100;
  // Overflowing at `steps` (the largest scale), not at 0 (the default): the first step that overflows on any device.
  let best = steps;
  for (const l of hit) {
    let lo = 0;
    let hi = best;
    while (hi - lo > 1) {
      const mid = Math.floor((lo + hi) / 2);
      const found = await cuts({ ...l.config, textScale: scaleAt(mid) });
      if (found.has(key)) {
        hi = mid;
      } else {
        lo = mid;
      }
    }
    best = hi;
  }
  return scaleAt(best);
}
