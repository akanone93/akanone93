// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import type { AssetDelivery } from "@plux/schema";

/**
 * How devices get an asset's file (AST-005, ADR-0122): `bundled`, with the release at every sync, or `onDemand`,
 * fetched from Plux storage the first time a widget shows it, checked against its signed hash and kept. The choice is
 * the asset index entry's `delivery`; video and audio are always on demand, whatever the entry says, so a sync never
 * carries them.
 */

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** Whether an asset of `mediaType` is always delivered on demand: video and audio. */
export const alwaysOnDemand = (mediaType: string): boolean =>
  mediaType.startsWith("video/") || mediaType.startsWith("audio/");

/** The entries of an asset index document. */
const entriesOf = (index: Obj | undefined): readonly Obj[] =>
  Array.isArray(index?.["assets"]) ? (index["assets"] as unknown[]).filter(isObj) : [];

/** How devices get the asset `id` of `mediaType`, as the index document `index` says. */
export function deliveryOf(index: Obj | undefined, id: string, mediaType: string): AssetDelivery {
  if (alwaysOnDemand(mediaType)) {
    return "onDemand";
  }
  return entriesOf(index).find((e) => e["id"] === id)?.["delivery"] === "onDemand" ? "onDemand" : "bundled";
}

/**
 * The index document with the asset `id` delivered as `delivery`: `bundled`, the default, drops the field, so an index
 * that never chose stays as it was. Undefined when the index lists no such asset.
 */
export function withDelivery(index: Obj, id: string, delivery: AssetDelivery): Obj | undefined {
  const entries = entriesOf(index);
  if (!entries.some((e) => e["id"] === id)) {
    return undefined;
  }
  const assets = entries.map((e) => {
    if (e["id"] !== id) {
      return e;
    }
    const { delivery: _old, ...rest } = e;
    return delivery === "onDemand" ? { ...rest, delivery } : rest;
  });
  return { ...index, assets };
}

/** What the Assets tab reads and changes of an asset's delivery. */
export interface DeliveryControl {
  /** How devices get the asset. */
  readonly of: (id: string, mediaType: string) => AssetDelivery;
  /** Writes the choice into the asset index under the app's lock; rejects when the write is refused. */
  readonly set: (id: string, delivery: AssetDelivery) => Promise<void>;
}
