// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { Problem } from "@plux/validator";
import { useEffect, useState } from "react";
import type { ValidatorClient } from "../problems/validator-client.ts";
import { DESIGNER_DEBOUNCE_MS, type Json } from "./use-document.ts";

const NONE: readonly Problem[] = [];

/**
 * What the compiler finds in the draft of the plugin document, with the app document that goes with it: more than the
 * shape `useCheck` asks for, such as a base URL no environment gives a value (DAT-001, DAT-003). It does not stop a
 * draft from being saved; a release needs it solved.
 */
export function useSourceCheck(
  open: boolean,
  path: string | undefined,
  next: Json | undefined,
  app: Json | undefined,
  checkPlugin: ValidatorClient["checkPlugin"],
): readonly Problem[] {
  const [problems, setProblems] = useState<readonly Problem[]>(NONE);
  useEffect(() => {
    if (!open || path === undefined || next === undefined || checkPlugin === undefined) {
      setProblems(NONE);
      return undefined;
    }
    let live = true;
    const timer = setTimeout(() => {
      checkPlugin(path, JSON.stringify(next), app === undefined ? "" : JSON.stringify(app))
        .then((found) => live && setProblems(found.filter((p) => p.file === path || p.file === "")))
        .catch(() => live && setProblems(NONE));
    }, DESIGNER_DEBOUNCE_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [open, path, next, app, checkPlugin]);
  return problems;
}
