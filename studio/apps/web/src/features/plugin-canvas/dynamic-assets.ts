// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { jsonOf } from "./look.ts";
import type { Node } from "./plugin-model.ts";

/**
 * Images named by data (AST-004): a plugin lists in `dynamicAssets` the image assets its expressions may choose by key,
 * and an image source whose `url` is `asset:<key>` shows the listed asset of that key, as on the device. The canvas
 * draws a listed key's asset where a binding's design-time value names it; any other key draws no picture, as the
 * device shows the image's error state, and nothing is fetched for it.
 */

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** The prefix of an image source's `url` that names a listed asset. */
const ASSET_SCHEME = "asset:";

/** The media types an `asset:` source shows: raster images (an SVG is drawn by `Image` from its vector form only). */
const RASTER = new Set(["image/png", "image/jpeg", "image/webp", "image/gif"]);

interface DocLike {
  readonly kind: string;
  readonly content: Uint8Array;
}

/** The app's assets by key, from its asset index among `appDocs`. */
function assetsByKey(appDocs: readonly DocLike[]): ReadonlyMap<string, Obj> {
  const out = new Map<string, Obj>();
  for (const index of jsonOf(appDocs, "assetIndex")) {
    for (const a of Array.isArray(index["assets"]) ? index["assets"] : []) {
      if (isObj(a) && typeof a["key"] === "string") {
        out.set(a["key"], a);
      }
    }
  }
  return out;
}

/**
 * The keys the plugin (its documents, `pluginDocs`) lists in `dynamicAssets`, each to the ID of its raster image in the
 * app's asset index (among `appDocs`); a key the index lacks, or one of an SVG or another file, is left out, as the
 * compiler refuses it.
 */
export function dynamicAssetsOf(
  pluginDocs: readonly DocLike[],
  appDocs: readonly DocLike[],
): ReadonlyMap<string, string> {
  const listed = jsonOf(pluginDocs, "plugin")[0]?.["dynamicAssets"];
  const out = new Map<string, string>();
  if (!Array.isArray(listed) || listed.length === 0) {
    return out;
  }
  const byKey = assetsByKey(appDocs);
  for (const d of listed) {
    const key = isObj(d) && typeof d["key"] === "string" ? d["key"] : "";
    const asset = byKey.get(key);
    const id = asset?.["id"];
    if (typeof id === "string" && RASTER.has(String(asset?.["mediaType"]))) {
      out.set(key, id);
    }
  }
  return out;
}

/** An image source with an `asset:<key>` url: the listed asset of the key, else the source without a picture. */
function sourceOf(source: Obj, url: string, declared: ReadonlyMap<string, string>): Obj {
  const { url: _url, ...rest } = source;
  const id = declared.get(url.slice(ASSET_SCHEME.length));
  return id === undefined ? rest : { asset: { $asset: id }, ...rest };
}

function rewrite(value: unknown, declared: ReadonlyMap<string, string>): unknown {
  if (Array.isArray(value)) {
    let changed = false;
    const out = value.map((v) => {
      const r = rewrite(v, declared);
      changed ||= r !== v;
      return r;
    });
    return changed ? out : value;
  }
  if (!isObj(value)) {
    return value;
  }
  const url = value["url"];
  if (typeof url === "string" && url.startsWith(ASSET_SCHEME) && value["asset"] === undefined) {
    return sourceOf(value, url, declared);
  }
  let out: Obj | undefined;
  for (const [key, child] of Object.entries(value)) {
    // A node's handlers name no image.
    const r = key === "events" ? child : rewrite(child, declared);
    if (r !== child) {
      out ??= { ...value };
      out[key] = r;
    }
  }
  return out ?? value;
}

/**
 * The tree as the device shows it with the plugin's listed images (`declared`, key to asset ID): every image source
 * whose `url` is `asset:<key>` names the listed asset instead, or, for a key the plugin does not list, no picture. An
 * unchanged tree is returned as it is.
 */
export function withDynamicAssets(root: Node | undefined, declared: ReadonlyMap<string, string>): Node | undefined {
  return root === undefined ? root : (rewrite(root, declared) as Node);
}
