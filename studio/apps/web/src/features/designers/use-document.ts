// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Problem } from "@plux/validator";
import { useEffect, useMemo, useRef, useState } from "react";
import { useStore } from "zustand";
import { useCanEdit, useEditSession } from "../editor/editor-provider.tsx";
import type { EditSession } from "../editor/index.ts";
import { mergeDeep } from "./merge-deep.ts";

export interface DesignerDocument {
  readonly path: string;
  readonly content: Uint8Array;
  /** The stored revision; the app's documents carry it so an overlay can open them in the edit session. */
  readonly revision?: bigint;
}

export type Json = Record<string, unknown>;

export const isObject = (v: unknown): v is Json => typeof v === "object" && v !== null && !Array.isArray(v);

/** Milliseconds after the last change before the validator worker checks a draft (the same as the JSON editor). */
export const DESIGNER_DEBOUNCE_MS = 300;

/** The document whose path is `name` or ends with `/name`, so a plugin's `plugin.json` and an app's `theme.json` are found wherever the layout puts them. */
export function findDocument(documents: readonly DesignerDocument[] | undefined, name: string) {
  return documents?.find((d) => d.path === name || d.path.endsWith(`/${name}`));
}

/** The session a designer edits through and whether it may: the app's own (it holds the app lock) for an app document, otherwise the plugin's. */
export interface DesignerSession {
  readonly session: EditSession;
  readonly canEdit: boolean;
}

/** A document as the editor shows it: the session's unsaved content over the server's. `from` is the session that holds it; the plugin's by default. */
export function useDocumentValue(
  documents: readonly DesignerDocument[] | undefined,
  name: string,
  from?: DesignerSession | null,
) {
  const own = useEditSession();
  const doc = findDocument(documents, name);
  const path = doc?.path;
  const edited = useStore((from?.session ?? own).store, (st) =>
    path === undefined ? undefined : st.docs[path]?.content,
  );
  return useMemo(() => {
    if (path === undefined) {
      return { path, value: undefined as Json | undefined };
    }
    if (isObject(edited)) {
      return { path, value: edited };
    }
    try {
      const parsed: unknown = JSON.parse(new TextDecoder().decode(doc?.content));
      return { path, value: isObject(parsed) ? parsed : undefined };
    } catch {
      return { path, value: undefined };
    }
  }, [edited, path, doc]);
}

export type Check =
  | { readonly state: "checking" }
  | { readonly state: "unavailable" }
  | {
      readonly state: "done";
      readonly problems: readonly Problem[];
      /** The document that was checked. */
      readonly of: Json;
    };

/**
 * Checks the document with `next` merged in through the validator worker, `DESIGNER_DEBOUNCE_MS` after the last change.
 * The project is loaded again after every save, which brings a new `validatePage`: the draft is then checked again, and
 * its last answer stays until the new one, so Apply is not disabled under the pointer while the draft is the same.
 */
export function useCheck(
  open: boolean,
  path: string | undefined,
  next: Json | undefined,
  validatePage: ((file: string, data: string) => Promise<readonly Problem[]>) | undefined,
): Check {
  const [check, setCheck] = useState<Check>({ state: "checking" });
  // The draft that `check` is about; none while the designer is closed or has no validator.
  const about = useRef<{ readonly path: string; readonly data: string } | undefined>(undefined);
  useEffect(() => {
    if (!open || path === undefined || next === undefined) {
      about.current = undefined;
      return undefined;
    }
    if (validatePage === undefined) {
      about.current = undefined;
      setCheck({ state: "unavailable" });
      return undefined;
    }
    let live = true;
    const data = JSON.stringify(next);
    if (about.current?.path !== path || about.current.data !== data) {
      about.current = { path, data };
      setCheck({ state: "checking" });
    }
    const timer = setTimeout(() => {
      validatePage(path, data)
        .then(
          (found) =>
            live &&
            setCheck({ state: "done", problems: found.filter((p) => p.file === path || p.file === ""), of: next }),
        )
        .catch(() => live && setCheck({ state: "unavailable" }));
    }, DESIGNER_DEBOUNCE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [open, path, next, validatePage]);
  return check;
}

/** Applies `next` to the document through the edit pipeline as a minimal JSON Patch (STU-063: overlays write only through it). */
export function useApply(path: string | undefined, label: string, from?: DesignerSession | null) {
  const own = useEditSession();
  const ownCanEdit = useCanEdit();
  const session = from?.session ?? own;
  const canEdit = from === undefined ? ownCanEdit : (from?.canEdit ?? false);
  const count = useRef(0);
  return {
    canEdit,
    apply: (next: Json) => {
      if (path === undefined || !canEdit) {
        return;
      }
      count.current += 1;
      session.edit(path, (draft) => mergeDeep(draft, next), { group: `${label}:${path}:${count.current}` });
    },
  };
}

export const hasErrors = (check: Check): boolean =>
  check.state !== "done" || check.problems.some((p) => p.severity === "error");
