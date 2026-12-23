// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { ScreenHeight } from "@plux/canvas";
import type { Problem } from "@plux/validator";
import { pointerOf } from "../panels/properties-model.ts";
import type { Validation } from "../problems/use-validation.ts";

/**
 * What the canvas's own layout found, as problems (#80): each widget it could not build as Flutter does — drawn as a
 * placeholder or an approximation instead — at its node in its page, so a blank or odd screen is explained. The code
 * is the runtime's for a node that fails to build (`PLX-4001`); the severity is a warning, as the canvas's scene is an
 * approximation of the device's and the device reports its own failures. A flex with flexible children under an unbounded
 * main axis is drawn as a release build draws it, but a debug build on the device fails to lay it out, so it gets its own
 * message (build log row 391). So does a widget without any limit on its size, which leaves the page blank on a device
 * (E-A-L18). A Row, Column or other flex whose children overflow its box is cut at the box's edge,
 * where debug Flutter paints its stripes and the device reports `PLX-4001` for the same node: it is a warning too, with
 * the side and the pixels, and the canvas marks the cut edge (build log row 423). Once the device range check has
 * answered (build log row 453, `use-device-range.ts`), Problems lists those cuts across the reference devices instead,
 * one per widget and side; the frame's own cuts still mark their edges.
 */

/** A widget the canvas could not build, on its screen. */
interface Unbuilt {
  readonly screen: string;
  readonly id: string;
  readonly type: string;
  readonly reason: string;
  readonly failsInDebug?: true;
  readonly unsized?: true;
}

/** The widgets the layout could not build, as one sorted key: an unchanged layout keeps the same key. */
export function unbuiltKeyOf(laidOut: readonly ScreenHeight[]): string {
  const found: Unbuilt[] = laidOut.flatMap((h) =>
    (h.unbuilt ?? []).map((u) => ({
      screen: h.id,
      id: u.id,
      type: u.type,
      reason: u.reason,
      ...(u.failsInDebug === true ? { failsInDebug: true as const } : {}),
      ...(u.unsized === true ? { unsized: true as const } : {}),
    })),
  );
  return found.length === 0
    ? ""
    : JSON.stringify(found.sort((a, b) => `${a.screen}/${a.id}`.localeCompare(`${b.screen}/${b.id}`)));
}

/** The page documents the canvas draws, as `usePageChecks` takes them. */
interface PageDoc {
  readonly path: string;
  readonly kind: string;
  readonly parsed: unknown;
}

/** The page documents by their page's id, the id a screen carries. */
function pagesById(documents: readonly PageDoc[]): Map<string, PageDoc> {
  const pages = new Map<string, PageDoc>();
  for (const d of documents) {
    const id =
      d.kind === "page" && typeof d.parsed === "object" && d.parsed !== null
        ? (d.parsed as { id?: unknown }).id
        : undefined;
    if (typeof id === "string") {
      pages.set(id, d);
    }
  }
  return pages;
}

/** A flex cut at its box's edge, on its screen (build log row 423). */
interface Cut {
  readonly screen: string;
  readonly id: string;
  readonly type: string;
  readonly side: "bottom" | "right";
  readonly pixels: number;
}

/** The flexes the layout found cut at their box's edge, as one sorted key: an unchanged layout keeps the same key. */
export function flexOverflowKeyOf(laidOut: readonly ScreenHeight[]): string {
  const found: Cut[] = laidOut.flatMap((h) =>
    (h.flexOverflows ?? []).map((f) => ({ screen: h.id, id: f.id, type: f.type, side: f.side, pixels: f.pixels })),
  );
  return found.length === 0
    ? ""
    : JSON.stringify(found.sort((a, b) => `${a.screen}/${a.id}`.localeCompare(`${b.screen}/${b.id}`)));
}

/** The edge each cut node of `key` (`flexOverflowKeyOf`) is clipped at, for the canvas's overlay, by node id. */
export function cutEdgesOf(
  key: string,
): ReadonlyMap<string, { readonly side: "bottom" | "right"; readonly pixels: number }> {
  return new Map(key === "" ? [] : (JSON.parse(key) as Cut[]).map((c) => [c.id, { side: c.side, pixels: c.pixels }]));
}

/**
 * The problems of `key` (`flexOverflowKeyOf`): each a `PLX-4001` warning at its node's pointer in the page whose id is
 * its screen's, worded by `message` with the widget's type (its id when it has none), the side and the pixels.
 */
export function flexOverflowProblems(
  key: string,
  documents: readonly PageDoc[],
  message: (widget: string, side: string, pixels: number) => string,
): Problem[] {
  if (key === "") {
    return [];
  }
  const pages = pagesById(documents);
  return (JSON.parse(key) as Cut[]).flatMap((c) => {
    const page = pages.get(c.screen);
    return page === undefined
      ? []
      : [
          {
            code: "PLX-4001",
            severity: "warning" as const,
            file: page.path,
            path: pointerOf(page.parsed, c.id) ?? "/root",
            message: message(c.type === "" ? c.id : c.type, c.side, c.pixels),
          },
        ];
  });
}

/** The words for the widgets the canvas draws and a device does not. */
export interface UnbuiltWords {
  /** One a debug build on the device fails on: a flex with flexible children and no limit along its axis. */
  readonly failsInDebug: (type: string) => string;
  /** One without any limit on its size, which leaves the whole page blank on a device (E-A-L18). */
  readonly unsized: (type: string) => string;
}

/**
 * The problems of `key` (`unbuiltKeyOf`), each at its node's pointer in the page whose id is its screen's; one the
 * canvas draws and a device does not gets its message of `words`, when given.
 */
export function unbuiltProblems(
  key: string,
  documents: readonly PageDoc[],
  message: (type: string, reason: string) => string,
  words?: UnbuiltWords,
): Problem[] {
  if (key === "") {
    return [];
  }
  const pages = pagesById(documents);
  return (JSON.parse(key) as Unbuilt[]).flatMap((u) => {
    const page = pages.get(u.screen);
    if (page === undefined) {
      return [];
    }
    return [
      {
        code: "PLX-4001",
        severity: "warning" as const,
        file: page.path,
        // A node inside a component instance has no place of its own in the page: the page's root stands for it.
        path: pointerOf(page.parsed, u.id) ?? "/root",
        message: wordsFor(u, words)?.(u.type) ?? message(u.type, u.reason),
      },
    ];
  });
}

/** The message of `words` that explains `widget`; undefined when it needs none of its own. */
function wordsFor(widget: Unbuilt, words: UnbuiltWords | undefined): ((type: string) => string) | undefined {
  if (widget.unsized === true) {
    return words?.unsized;
  }
  return widget.failsInDebug === true ? words?.failsInDebug : undefined;
}

/** `validation` with `extra` among its problems, once it has any. */
export function withProblems(validation: Validation, extra: readonly Problem[]): Validation {
  return validation.state !== "done" || extra.length === 0
    ? validation
    : { ...validation, problems: [...validation.problems, ...extra] };
}
