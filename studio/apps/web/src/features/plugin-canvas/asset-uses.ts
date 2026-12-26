// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

/**
 * Where the app's assets are used, and what they weigh (PC-36, AST-001, AST-003): the widgets of the plugin's pages that
 * name each asset by its ID (`{"$asset": id}`) or by its key (`asset:<key>`, AST-004, AST-005), the keys the plugin
 * lists in `dynamicAssets` for its expressions, what points them all at another asset when one is replaced, and the bytes
 * the plugin's used assets add up to against `plugin.assetBytes`, the limit publish enforces — with `asset.fileSize`,
 * the most one file may weigh, checked before an upload starts.
 */

import { limit } from "@plux/schema";
import { keysNamedIn, listedKeys } from "./dynamic-assets.ts";
import type { DocLike } from "./look.ts";
import { documentJson } from "./plugin-model.ts";
import { variantArms } from "./variants.ts";

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** The ID of each asset by its key, as the app's asset index gives it. */
type KeyIndex = ReadonlyMap<string, string>;
const NO_KEYS: KeyIndex = new Map();

/**
 * One use of an asset: the widget that names it and the page it is on; neither, where only the plugin's `dynamicAssets`
 * lists its key, for an expression to choose.
 */
export interface AssetUse {
  readonly node?: string;
  readonly page?: string;
  /** The use names the asset by its key, not by its ID. */
  readonly byKey?: true;
}

/** Reports each asset a value names anywhere inside it, by its ID or by a key of `ids`. */
function namesAsset(v: unknown, ids: KeyIndex, found: (asset: string, byKey: boolean) => void): void {
  if (Array.isArray(v)) {
    for (const x of v) {
      namesAsset(x, ids, found);
    }
    return;
  }
  if (typeof v === "string") {
    for (const key of keysNamedIn(v)) {
      const id = ids.get(key);
      if (id !== undefined) {
        found(id, true);
      }
    }
    return;
  }
  if (!isObj(v)) {
    return;
  }
  if (typeof v["$asset"] === "string") {
    found(v["$asset"], false);
  }
  for (const x of Object.values(v)) {
    namesAsset(x, ids, found);
  }
}

const kidsOf = (n: Obj): unknown[] => [
  ...(isObj(n["slots"]) ? Object.values(n["slots"]).flatMap((v) => (Array.isArray(v) ? v : [v])) : []),
  ...(Array.isArray(n["children"]) ? n["children"] : []),
  // A Variant's arms sit outside slots and children (build log row 335).
  ...variantArms(n).map((a) => a.node),
];

/**
 * Every asset the plugin uses, with each widget and page that names it, in document order. `ids` finds the assets named
 * by their key. A key the plugin document (`plugin`) lists in `dynamicAssets` is a use of its own only where no widget
 * names it: beside a widget's literal url it is what allows that url.
 */
export function assetUses(
  pages: readonly { readonly id: string; readonly root?: unknown }[],
  ids: KeyIndex = NO_KEYS,
  plugin?: unknown,
): ReadonlyMap<string, readonly AssetUse[]> {
  const out = new Map<string, AssetUse[]>();
  const add = (asset: string, use: AssetUse) => out.set(asset, [...(out.get(asset) ?? []), use]);
  for (const page of pages) {
    const visit = (n: unknown) => {
      if (!isObj(n)) {
        return;
      }
      if (typeof n["id"] === "string") {
        const node = n["id"];
        const seen = new Map<string, boolean>();
        namesAsset(n["props"], ids, (asset, byKey) => seen.set(asset, byKey || seen.get(asset) === true));
        for (const [asset, byKey] of seen) {
          add(asset, { node, page: page.id, ...(byKey && { byKey }) });
        }
      }
      kidsOf(n).forEach(visit);
    };
    visit(page.root);
  }
  for (const key of new Set(listedKeys(plugin))) {
    const asset = ids.get(key);
    if (asset !== undefined && out.get(asset)?.some((u) => u.byKey) !== true) {
      add(asset, { byKey: true });
    }
  }
  return out;
}

/**
 * The paths of the documents that name an asset, by the asset's ID: with the ID itself, with `asset:<key>`, or with the
 * key in a plugin's `dynamicAssets`.
 */
export function documentsNaming(
  documents: readonly (DocLike & { readonly path: string })[],
  ids: KeyIndex,
): (asset: string) => readonly string[] {
  const decoder = new TextDecoder();
  const read = documents.map((d) => {
    const text = decoder.decode(d.content);
    return {
      path: d.path,
      text,
      byKey: new Set([...keysNamedIn(text), ...listedKeys(documentJson(d))].map((k) => ids.get(k))),
    };
  });
  return (asset) => [...new Set(read.filter((d) => d.text.includes(asset) || d.byKey.has(asset)).map((d) => d.path))];
}

/**
 * The asset index with the key of the asset `from` given to `to`, and `to`'s own to `from`, as a replaced asset's uses by
 * key move on: every url, listing, expression and answer of the app's API that names the key then shows `to`. Undefined
 * where nothing moves: one asset, or one the index lacks.
 */
export function withKeyMoved(index: Obj, from: string, to: string): Obj | undefined {
  const entries = Array.isArray(index["assets"]) ? index["assets"].filter(isObj) : [];
  const keyOf = (id: string) => entries.find((e) => e["id"] === id)?.["key"];
  const old = keyOf(from);
  const fresh = keyOf(to);
  if (from === to || old === undefined || fresh === undefined) {
    return undefined;
  }
  const keys = new Map<unknown, unknown>([
    [from, fresh],
    [to, old],
  ]);
  return { ...index, assets: entries.map((e) => (keys.has(e["id"]) ? { ...e, key: keys.get(e["id"]) } : e)) };
}

/** The recipe that points every `{"$asset": from}` under a page's root at `to`, as a replaced asset's uses move on. */
export function replaceAssetRecipe(from: string, to: string): (root: unknown) => void {
  const visit = (v: unknown) => {
    if (Array.isArray(v)) {
      v.forEach(visit);
      return;
    }
    if (!isObj(v)) {
      return;
    }
    if (v["$asset"] === from) {
      v["$asset"] = to;
    }
    Object.values(v).forEach(visit);
  };
  return visit;
}

/** The most one asset file may weigh (`asset.fileSize`), checked before an upload. */
export const assetFileLimit = (): number => limit("asset.fileSize").default;

export type BudgetState = "within" | "warning" | "over";

/** What the plugin's used assets weigh against `plugin.assetBytes`; a warning from 80 % of it, as publish warns (LIM-003). */
export function assetBudget(
  assets: readonly { readonly id: string; readonly size: number }[],
  used: ReadonlySet<string>,
): { readonly total: number; readonly limit: number; readonly state: BudgetState } {
  const max = limit("plugin.assetBytes");
  const total = assets.filter((a) => used.has(a.id)).reduce((sum, a) => sum + a.size, 0);
  const warning = max.warning > 0 ? max.warning : Math.floor(max.default * 0.8);
  return { total, limit: max.default, state: total > max.default ? "over" : total > warning ? "warning" : "within" };
}
