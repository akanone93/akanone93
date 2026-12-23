// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { NativeCatalogueDocument, WidgetDescriptor } from "@plux/schema";
import { useQuery } from "@tanstack/react-query";
import { useMemo } from "react";
import { nativeCatalogueQuery } from "../../lib/app-queries.ts";
import { useApp } from "../../lib/use-app.tsx";

const NONE: readonly WidgetDescriptor[] = [];

/** Palette entries for the native slots of a catalogue (WGT-030): a node whose `type` is the slot name. */
export function nativeDescriptors(doc: NativeCatalogueDocument): readonly WidgetDescriptor[] {
  return (doc.slots ?? []).map((s, i) => ({
    type: s.type,
    id: i,
    layer: 0,
    phase: "native",
    revision: 1,
    runtimes: [],
    category: "native",
    icon: "extension",
    description: s.description ?? "",
    platforms: [],
    cost: 0,
    accessibility: { role: "none", interactive: false },
    typeParameters: [],
    props: (s.props ?? []).map((p, n) => ({
      name: p.name,
      id: n + 1,
      type: p.type,
      required: p.required === true,
      ...(p.default === undefined ? {} : { default: p.default }),
      revision: 1,
      bindable: true,
      ...(p.description === undefined ? {} : { description: p.description }),
    })),
    events: [],
    slots: [],
  })) as unknown as readonly WidgetDescriptor[];
}

/**
 * The native routes the project's own catalogue declares (SCH-032): the routes of every `nativeCatalogue`
 * document, sorted. The compiler checks navigation against this document, so the canvases draw these
 * routes even before a host build is uploaded.
 */
export function declaredNativeRoutes(
  documents: readonly { readonly kind: string; readonly content: Uint8Array }[],
): string[] {
  const decoder = new TextDecoder();
  const names = new Set<string>();
  for (const d of documents) {
    if (d.kind !== "nativeCatalogue") {
      continue;
    }
    try {
      const doc = JSON.parse(decoder.decode(d.content)) as NativeCatalogueDocument;
      for (const r of doc.routes ?? []) {
        names.add(r.name);
      }
    } catch {
      // A malformed catalogue declares nothing; the validator reports it.
    }
  }
  return [...names].sort();
}

/** The routes of `a` and `b`, once each, sorted. */
export function unionRoutes(a: readonly string[], b: readonly string[]): readonly string[] {
  return [...new Set([...a, ...b])].sort();
}

/**
 * The native route names of the app (NAV-002): the newest host build's, from the app's shared native catalogue, with those the
 * project's catalogue document declares (`declared`); the declared ones alone while the build loads.
 */
export function useNativeRoutes(appId: string, declared: readonly string[] = []): readonly string[] {
  const { session } = useApp();
  const q = useQuery({
    ...nativeCatalogueQuery(session, appId),
    enabled: appId !== "",
    select: (doc): readonly string[] => (doc === null ? [] : (doc.routes ?? []).map((r) => r.name)),
  });
  const built = q.data;
  return useMemo(() => unionRoutes(built ?? [], declared), [built, declared]);
}

/**
 * The native widgets of the app's newest host build, from the app's shared native catalogue;
 * empty while loading and when the app has no build.
 */
export function useNativeWidgets(appId: string): readonly WidgetDescriptor[] {
  const { session } = useApp();
  const q = useQuery({
    ...nativeCatalogueQuery(session, appId),
    enabled: appId !== "",
    select: (doc): readonly WidgetDescriptor[] => (doc === null ? NONE : nativeDescriptors(doc)),
  });
  return q.data ?? NONE;
}
