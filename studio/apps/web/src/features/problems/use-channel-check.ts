// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * What a text channel cannot run, kept up to date while pages are edited (CHN-005, STU-136). Only a check of the whole
 * project sees a channel's flows, and it is too slow for every keystroke (NFR-033), so it runs once the edits pause, on
 * the loaded project with the edited pages in place of the loaded ones.
 */

import type { Problem, ProjectFile } from "@plux/validator";
import { useEffect, useMemo, useState } from "react";
import { shallow } from "zustand/shallow";
import { useKept } from "../../lib/steady.ts";
import { at, isChannelProblem, USSD } from "../channels/model.ts";
import { jsonEqual } from "../editor/json-patch.ts";

/** How long the check waits after an edit: longer than a page's own, since it checks the whole project. */
export const CHANNEL_CHECK_DELAY_MS = 1000;

export interface PageDoc {
  readonly path: string;
  readonly kind: string;
  readonly parsed: unknown;
}

/** The check of the loaded project's channels. */
export interface ChannelCheck {
  /** The text of a page that says something else than when the project was loaded; undefined for one that does not. */
  readonly edited: (path: string, parsed: object) => string | undefined;
  /** What the check finds with `pages`, texts by path, in place of the loaded ones. */
  readonly validate: (pages: Readonly<Record<string, string>>) => Promise<readonly Problem[]>;
}

function parsedText(text: string | undefined): unknown {
  try {
    return text === undefined ? undefined : JSON.parse(text);
  } catch {
    return undefined;
  }
}

/** Whether the app or a plugin is on USSD, as the compiler decides it (`hasTextChannel`). */
function onUssd(files: readonly ProjectFile[]): boolean {
  return files.some(({ path, data }) => {
    if (path === "app.json") {
      return at(parsedText(data), `/channels/${USSD}`) !== undefined;
    }
    return /^plugins\/[^/]+\/plugin\.json$/.test(path) && at(parsedText(data), `/channels/${USSD}/enabled`) === true;
  });
}

/** The check of the project loaded from `files`; undefined when it is not on USSD: there is nothing to ask. */
export function channelCheckOf(
  files: readonly ProjectFile[],
  validate: ChannelCheck["validate"],
): ChannelCheck | undefined {
  if (!onUssd(files)) {
    return undefined;
  }
  const loaded = new Map(files.map((f) => [f.path, f.data]));
  // By document object: an unchanged page is compared once.
  const known = new WeakMap<object, { readonly text: string | undefined }>();
  return {
    validate,
    edited: (path, parsed) => {
      let page = known.get(parsed);
      if (page === undefined) {
        page = { text: jsonEqual(parsedText(loaded.get(path)), parsed) ? undefined : JSON.stringify(parsed) };
        known.set(parsed, page);
      }
      return page.text;
    },
  };
}

/**
 * Whether a finding of the load is this check's: the text-channel findings in pages and action graphs, save PLX-2401,
 * which a graph's own check reports.
 */
export const isFlowProblem = (p: Pick<Problem, "code" | "file">): boolean =>
  isChannelProblem(p) && p.code !== "PLX-2401" && /\.(page|graph)\.json$/.test(p.file);

/** The findings of the check's last answer; the load is its first. */
export interface FlowProblems {
  readonly problems: readonly Problem[];
  /** Whether a page says what it said when they were found. */
  readonly current: (file: string) => boolean;
}

/** The edited pages' texts, by path. */
type Pages = ReadonlyMap<string, string>;
const NO_PAGES: Pages = new Map();

interface Answer {
  readonly check: ChannelCheck;
  readonly pages: Pages;
  readonly problems: readonly Problem[];
}

/** Runs `check` when the edits pause; undefined without one. `loaded` are the findings the project was loaded with. */
export function useChannelCheck(
  check: ChannelCheck | undefined,
  loaded: readonly Problem[],
  documents: readonly PageDoc[],
): FlowProblems | undefined {
  const pages = useKept<Pages>(
    useMemo(() => {
      const edited = new Map<string, string>();
      for (const d of check === undefined ? [] : documents) {
        const text =
          d.kind === "page" && typeof d.parsed === "object" && d.parsed !== null
            ? check?.edited(d.path, d.parsed)
            : undefined;
        if (text !== undefined) {
          edited.set(d.path, text);
        }
      }
      return edited;
    }, [check, documents]),
  );
  const [answer, setAnswer] = useState<Answer | undefined>(undefined);
  // With every page as it was loaded, the load's findings are the answer; one about an earlier load is worth nothing.
  const last = pages.size > 0 && answer !== undefined && answer.check === check ? answer : undefined;
  const answered = shallow(last?.pages ?? NO_PAGES, pages);
  useEffect(() => {
    if (check === undefined || answered) {
      return undefined;
    }
    let live = true;
    const timer = setTimeout(() => {
      check.validate(Object.fromEntries(pages)).then(
        (problems) => {
          if (live) {
            setAnswer({ check, pages, problems });
          }
        },
        // Superseded, or the validator failed: the findings from before stay.
        () => undefined,
      );
    }, CHANNEL_CHECK_DELAY_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [check, answered, pages]);
  return useMemo(
    () =>
      check === undefined
        ? undefined
        : {
            problems: last?.problems ?? loaded.filter(isFlowProblem),
            current: (file) => last?.pages.get(file) === pages.get(file),
          },
    [check, last, loaded, pages],
  );
}
