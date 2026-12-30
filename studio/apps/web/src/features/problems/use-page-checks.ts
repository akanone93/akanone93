// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Every page checked in full (PC-34, SCH-040): loading the project checks each document's structure; a page's
 * semantic and policy checks — references, types, PXL, accessibility, budgets, expensive animations (ANI-008) — run
 * one page at a time, so each page is validated once the project is loaded and again, shortly after, whenever it
 * changes (a page whose document is unchanged keeps its findings). A page's own findings replace what the load found
 * in its file, so the counts, the Problems panel and the problems pinned to widgets all show them. What a text channel
 * cannot run is the exception: only a check of the whole project sees the channel's flows (`useChannelCheck`), so its
 * findings stay while their page is as it was checked, and a blocked element until it is fixed.
 */

import type { Problem } from "@plux/validator";
import { useEffect, useMemo, useRef, useState } from "react";
import { sameList } from "../../lib/steady.ts";
import { stillBlocked } from "../channels/model.ts";
import { type FlowProblems, isFlowProblem, type PageDoc, useChannelCheck } from "./use-channel-check.ts";
import type { Validation } from "./use-validation.ts";

/** How long the checks wait after an edit, so a burst of edits is checked once. */
export const PAGE_CHECK_DELAY_MS = 300;

const NO_PROBLEMS: readonly Problem[] = [];

const keyOf = (p: Problem) => `${p.file}\u0000${p.path}\u0000${p.code}\u0000${p.message}`;

/**
 * The load's problems with each checked page's findings in place of its file's, and the last findings about a text
 * channel (`flow`; the load's without it), save those of a page edited since that it may have resolved; each problem
 * once.
 */
export function mergedProblems(
  loaded: readonly Problem[],
  pages: ReadonlyMap<string, readonly Problem[]>,
  documents: readonly PageDoc[] = [],
  flow?: FlowProblems,
): readonly Problem[] {
  const seen = new Set<string>();
  const docs = new Map(documents.map((d) => [d.path, d.parsed]));
  const own = loaded.filter((p) => !isFlowProblem(p) && !pages.has(p.file));
  const flows = (flow?.problems ?? loaded.filter(isFlowProblem)).filter(
    (p) => !pages.has(p.file) || flow?.current(p.file) === true || stillBlocked(p, docs.get(p.file)),
  );
  return [...own, ...flows, ...[...pages.values()].flat()].filter((p) => {
    const k = keyOf(p);
    if (seen.has(k)) {
      return false;
    }
    seen.add(k);
    return true;
  });
}

/** Whether two checks found the same in the same pages: checking a page again after an edit mostly does (STU-121). */
function sameFindings(a: ReadonlyMap<string, readonly Problem[]>, b: ReadonlyMap<string, readonly Problem[]>): boolean {
  return (
    a.size === b.size &&
    [...a].every(([page, problems]) => {
      const now = b.get(page);
      return now !== undefined && sameList(problems, now);
    })
  );
}

export function usePageChecks(validation: Validation, documents: readonly PageDoc[]): Validation {
  const done = validation.state === "done" ? validation : undefined;
  const [found, setFound] = useState<ReadonlyMap<string, readonly Problem[]>>(new Map());
  // Findings by document object, for the validator they came from: an unchanged page is not checked again.
  const cache = useRef<{ validator: unknown; byDoc: WeakMap<object, readonly Problem[]> }>({
    validator: undefined,
    byDoc: new WeakMap(),
  });
  useEffect(() => {
    if (done === undefined) {
      return undefined;
    }
    if (cache.current.validator !== done.validatePage) {
      cache.current = { validator: done.validatePage, byDoc: new WeakMap() };
    }
    const { byDoc } = cache.current;
    const pages = documents.filter(
      (d): d is PageDoc & { parsed: object } => d.kind === "page" && typeof d.parsed === "object" && d.parsed !== null,
    );
    let live = true;
    const timer = setTimeout(() => {
      void Promise.all(
        pages.map(async (d) => {
          const known = byDoc.get(d.parsed);
          const problems = known ?? (await done.validatePage(d.path, JSON.stringify(d.parsed)));
          byDoc.set(d.parsed, problems);
          return [d.path, problems] as const;
        }),
      )
        .then((entries) => {
          if (live) {
            const next = new Map(entries);
            setFound((was) => (sameFindings(was, next) ? was : next));
          }
        })
        .catch(() => undefined);
    }, PAGE_CHECK_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [done, documents]);
  const flow = useChannelCheck(done?.channels, done?.problems ?? NO_PROBLEMS, documents);
  // The same list is handed on while it says the same, whatever was edited (STU-121).
  const last = useRef<readonly Problem[]>([]);
  const problems = useMemo(() => {
    if (done === undefined || found.size === 0) {
      return undefined;
    }
    const next = mergedProblems(done.problems, found, documents, flow);
    last.current = sameList(last.current, next) ? last.current : next;
    return last.current;
  }, [done, found, documents, flow]);
  return useMemo(
    () => (done === undefined || problems === undefined ? validation : { ...done, problems }),
    [validation, done, problems],
  );
}
