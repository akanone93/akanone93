// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { useQuery } from "@tanstack/react-query";
import { nativeCatalogueQuery } from "../../lib/app-queries.ts";
import { useApp } from "../../lib/use-app.tsx";
import type { CustomAction } from "./graph-model.ts";

const NONE: readonly CustomAction[] = [];

/** The custom actions of the app's newest host build (ACT-060), from the app's shared native catalogue; empty while loading and when there is no build. */
export function useNativeActions(appId: string): readonly CustomAction[] {
  const { session } = useApp();
  const q = useQuery({
    ...nativeCatalogueQuery(session, appId),
    enabled: appId !== "",
    select: (doc): readonly CustomAction[] =>
      doc === null
        ? NONE
        : (doc.actions ?? []).map((a) => ({
            name: a.name,
            description: a.description,
            inputs: (a.inputs ?? []).map((i) => ({ name: i.name, type: i.type, required: i.required === true })),
            output: a.output,
          })),
  });
  return q.data ?? NONE;
}
