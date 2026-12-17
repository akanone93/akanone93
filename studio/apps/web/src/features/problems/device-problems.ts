// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { DevEvent } from "@plux/api";
import type { Problem } from "@plux/validator";
import { resolveNodePath } from "../devices/inspect-path.ts";
import { pointerOf } from "../panels/properties-model.ts";
import type { Node } from "../plugin-canvas/plugin-model.ts";

/**
 * A paired device's layout overflows in Problems (build log row 423, DEV-020): the runtime reports a layout error at a
 * Plux node as `PLX-4001` with the node's path (build log row 390), and a Row or Column too small for its children as
 * Flutter words it, "A RenderFlex overflowed by N pixels on the <side>." Each becomes a warning beside the canvas's own
 * for the same defect, marked as the device's, one per node — the latest report wins — until the dev session ends or
 * the page's draft changes, as the device then shows another draft. A report names the device's screen size and text
 * scale when the session has a screenshot from it (build log row 453): the runtime's error event does not carry them.
 *
 * Where it stands: a document path (`/pages/<page id>` and the node's JSON Pointer in the page, DEV-030, build log row
 * 499), which the device reads from its dev bundle's source map, is placed at its node as the device inspector places a
 * tap (`resolveNodePath`, STU-131). The runtime's own path (`<plugin>/<page key>/<node index>`)
 * names the page, but its index counts the compiled bundle's node array, which Studio has no map of (the source map,
 * CMP-041, stays on the device): such a report stands at the page's root and quotes the device's path.
 */

/** A device's screen in logical pixels and its text scale, as its screenshot in the session reported them (DEV-033). */
export interface DeviceScreen {
  readonly width: number;
  readonly height: number;
  readonly textScale: number;
}

/**
 * What a device reported of one node: the session, the device, the node's path, by how much and where, and the
 * device's screen when the session knows it (build log row 453): the runtime's report does not carry it.
 */
export interface DeviceOverflow {
  readonly session: string;
  readonly deviceId: string;
  readonly nodePath: string;
  readonly pixels: number;
  readonly side: string;
  readonly screen?: DeviceScreen;
}

/** A report placed in a page: its file and pointer, the node's type when it was found, and the draft it was made on. */
interface DeviceReport extends DeviceOverflow {
  readonly file: string;
  readonly path: string;
  readonly widget: string | undefined;
  readonly draft: string;
}

/** The reports of one dev session, by the node path the device gave. */
export interface DeviceReports {
  readonly session: string | undefined;
  readonly byNode: ReadonlyMap<string, DeviceReport>;
}

export const noDeviceReports: DeviceReports = { session: undefined, byNode: new Map() };

/** The page documents the canvas draws, as `usePageChecks` takes them. */
interface PageDoc {
  readonly path: string;
  readonly kind: string;
  readonly parsed: unknown;
}

/** Flutter's words for a flex too small for its children (`debug_overflow_indicator.dart`), with the runtime's prefix. */
const FLEX_OVERFLOW = /A RenderFlex overflowed by ([0-9]+(?:\.[0-9]+)?) pixels on the ([a-z]+)\./;

/** The overflow `event` reports, in `session`, on a device whose `screen` is known; undefined for any other event. */
export function deviceOverflowOf(event: DevEvent, session: string, screen?: DeviceScreen): DeviceOverflow | undefined {
  if (event.payload.case !== "error") {
    return undefined;
  }
  const { error, nodePath } = event.payload.value;
  const found = error?.code === "PLX-4001" && nodePath !== "" ? FLEX_OVERFLOW.exec(error.message) : null;
  return found === null
    ? undefined
    : {
        session,
        deviceId: event.deviceId,
        nodePath,
        pixels: Number(found[1]),
        side: found[2] ?? "",
        ...(screen === undefined ? {} : { screen }),
      };
}

/** `reports`, or none when `session` is another one or the session ended (undefined). */
export function withSession(reports: DeviceReports, session: string | undefined): DeviceReports {
  return reports.session === session ? reports : { session, byNode: new Map() };
}

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** The value `pointer` names in `doc`. */
function at(doc: unknown, pointer: string): unknown {
  let v: unknown = doc;
  for (const seg of pointer.split("/").slice(1)) {
    v = isObj(v) ? v[seg] : Array.isArray(v) ? v[Number(seg)] : undefined;
  }
  return v;
}

/** Where `nodePath` stands among `pages`: its page, and the node when the path names one Studio can find. */
function placeOf(
  nodePath: string,
  pages: readonly PageDoc[],
  plugin: string | undefined,
): { readonly page: PageDoc; readonly node?: string } | undefined {
  const docs = pages.filter((p) => p.kind === "page" && isObj(p.parsed));
  if (nodePath.startsWith("/pages/")) {
    const screens = docs.map((p) => ({ id: String((p.parsed as Obj)["id"]), root: (p.parsed as Obj)["root"] as Node }));
    const hit = resolveNodePath(screens, nodePath);
    const page = docs.find((p) => (p.parsed as Obj)["id"] === hit?.screen);
    return page === undefined || hit === undefined ? undefined : { page, node: hit.node };
  }
  const [pluginKey, pageKey] = nodePath.split("/");
  const page = docs.find((p) => (p.parsed as Obj)["key"] === pageKey);
  return page === undefined || (plugin !== undefined && pluginKey !== plugin) ? undefined : { page };
}

/**
 * `reports` with `overflow`, placed among `pages` of plugin `plugin` (its key; any when undefined), in place of the
 * node's earlier report; unchanged when the path names no page here. A report of another session starts its list.
 */
export function withDeviceOverflow(
  reports: DeviceReports,
  overflow: DeviceOverflow,
  pages: readonly PageDoc[],
  plugin: string | undefined,
): DeviceReports {
  const place = placeOf(overflow.nodePath, pages, plugin);
  if (place === undefined) {
    return reports;
  }
  // A node inside a component instance has no place of its own in the page: the page's root stands for it.
  const pointer = place.node === undefined ? null : pointerOf(place.page.parsed, place.node);
  const node = pointer === null ? undefined : at(place.page.parsed, pointer);
  const widget = isObj(node) ? (typeof node["type"] === "string" ? node["type"] : place.node) : undefined;
  const byNode = new Map(withSession(reports, overflow.session).byNode);
  byNode.delete(overflow.nodePath);
  byNode.set(overflow.nodePath, {
    ...overflow,
    file: place.page.path,
    path: pointer ?? "/root",
    widget,
    draft: JSON.stringify(place.page.parsed),
  });
  return { session: overflow.session, byNode };
}

/** `reports` without those whose page's draft is no longer the one they were made on; the same object when none. */
export function currentReports(reports: DeviceReports, pages: readonly PageDoc[]): DeviceReports {
  if (reports.byNode.size === 0) {
    return reports;
  }
  const drafts = new Map<string, string>();
  const draftOf = (file: string) => {
    if (!drafts.has(file)) {
      drafts.set(file, JSON.stringify(pages.find((p) => p.path === file)?.parsed));
    }
    return drafts.get(file);
  };
  const kept = [...reports.byNode].filter(([, r]) => draftOf(r.file) === r.draft);
  return kept.length === reports.byNode.size ? reports : { session: reports.session, byNode: new Map(kept) };
}

/** The words of a device's report: at a node Studio found, or at a node path it cannot place; on its screen when known. */
export interface DeviceWords {
  readonly placed: (widget: string, side: string, pixels: number, device: string, screen?: DeviceScreen) => string;
  readonly unplaced: (node: string, side: string, pixels: number, device: string, screen?: DeviceScreen) => string;
}

/** A device's words without its screen (`plain`) and with its size and text scale (`on`). */
type PlainWords = (what: string, side: string, pixels: number, device: string) => string;
type ScreenWords = (
  what: string,
  side: string,
  pixels: number,
  device: string,
  width: number,
  height: number,
  scale: string,
) => string;

/**
 * Words that name a report's device screen when it is known (`on`, its text scale as a number of `locale`) and stay
 * as they were otherwise (`plain`).
 */
export function wordsOnScreen(
  plain: { readonly placed: PlainWords; readonly unplaced: PlainWords },
  on: { readonly placed: ScreenWords; readonly unplaced: ScreenWords },
  locale: string,
): DeviceWords {
  const scale = new Intl.NumberFormat(locale, { maximumFractionDigits: 2 });
  const pick =
    (p: PlainWords, o: ScreenWords) =>
    (what: string, side: string, pixels: number, device: string, screen?: DeviceScreen): string =>
      screen === undefined
        ? p(what, side, pixels, device)
        : o(what, side, pixels, device, screen.width, screen.height, scale.format(screen.textScale));
  return { placed: pick(plain.placed, on.placed), unplaced: pick(plain.unplaced, on.unplaced) };
}

/** The problems of `reports`, in the order they arrived: `PLX-4001` warnings, each naming its device (`names` by id). */
export function deviceProblems(
  reports: DeviceReports,
  names: ReadonlyMap<string, string>,
  words: DeviceWords,
): Problem[] {
  return [...reports.byNode.values()].map((r) => {
    const device = names.get(r.deviceId) ?? r.deviceId;
    return {
      code: "PLX-4001",
      severity: "warning" as const,
      file: r.file,
      path: r.path,
      message:
        r.widget === undefined
          ? words.unplaced(r.nodePath, r.side, r.pixels, device, r.screen)
          : words.placed(r.widget, r.side, r.pixels, device, r.screen),
    };
  });
}
