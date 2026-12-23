// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

import { jsonOf } from "./look.ts";
import type { Node } from "./plugin-model.ts";

/**
 * Images and media named by data (AST-004, AST-005): a plugin lists in `dynamicAssets` the assets its expressions may
 * choose by key, and an image source whose `url` is `asset:<key>` shows the listed asset of that key, as on the device.
 * The canvas draws a listed key's asset where a binding's design-time value names it; any other key draws no picture,
 * as the device shows the image's error state, and nothing is fetched for it. A media widget (`VideoPlayer`,
 * `AudioPlayer`, `LottieView`, `RiveView`) whose `url` is `asset:<key>` plays a listed asset of a kind it plays; for any
 * other key the canvas draws the widget's error state, as the device does.
 */

type Obj = Record<string, unknown>;
const isObj = (v: unknown): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** The prefix of an image source's `url` that names a listed asset. */
const ASSET_SCHEME = "asset:";

/** The media types an `asset:` source shows: raster images (an SVG is drawn by `Image` from its vector form only). */
const RASTER = new Set(["image/png", "image/jpeg", "image/webp", "image/gif"]);

/** The media widgets and the kinds of asset each plays, as the compiler's PLX-1131 checks them. */
const MEDIA_WIDGETS: ReadonlyMap<string, ReadonlySet<string>> = new Map([
  ["VideoPlayer", new Set(["video/mp4"])],
  ["AudioPlayer", new Set(["audio/mpeg", "audio/mp4"])],
  ["LottieView", new Set(["application/lottie+zip"])],
  ["RiveView", new Set(["application/riv"])],
]);

/**
 * The media types a picker offers for `prop` of the widgets of `types`: those every one of them plays, in the order the
 * first lists them; none for another property, or where a widget is no media widget.
 */
export function playedKinds(types: readonly string[], prop: string): readonly string[] {
  const [first, ...rest] = types;
  const kinds = prop === "url" && first !== undefined ? MEDIA_WIDGETS.get(first) : undefined;
  return [...(kinds ?? [])].filter((k) => rest.every((t) => MEDIA_WIDGETS.get(t)?.has(k) === true));
}

/** Every media type a media widget plays. */
const MEDIA = new Set([...MEDIA_WIDGETS.values()].flatMap((kinds) => [...kinds]));

interface DocLike {
  readonly kind: string;
  readonly content: Uint8Array;
}

/** A file of the app's asset index: the key the server gave it, its path and its media type. */
export interface AssetFile {
  readonly id: string;
  readonly key: string;
  readonly file: string;
  readonly mediaType: string;
}

/** The files of the app's asset index (among `appDocs`) of the media types `kinds`, in the index's order. */
export function playableAssets(appDocs: readonly DocLike[], kinds: readonly string[]): readonly AssetFile[] {
  return [...assetsByKey(appDocs)].flatMap(([key, a]) => {
    const { id, file, mediaType } = a;
    return typeof id === "string" && typeof file === "string" && kinds.includes(String(mediaType))
      ? [{ id, key, file, mediaType: String(mediaType) }]
      : [];
  });
}

/** The `url` that names the listed asset of `key`. */
export const assetUrl = (key: string): string => `${ASSET_SCHEME}${key}`;

/** Each `asset:<key>` in a text: a whole url, or a literal inside an expression. */
const NAMED = /(?<![\w:-])asset:([a-z][a-z0-9]*(?:-[a-z0-9]+)*)/g;

/** The keys a text names as `asset:<key>`. */
export const keysNamedIn = (text: string): readonly string[] => [...text.matchAll(NAMED)].map((m) => m[1] ?? "");

/** The keys a plugin document lists in `dynamicAssets`; none for any other document. */
export function listedKeys(plugin: unknown): readonly string[] {
  const listed = isObj(plugin) ? plugin["dynamicAssets"] : undefined;
  return Array.isArray(listed)
    ? listed.flatMap((d) => (isObj(d) && typeof d["key"] === "string" ? [d["key"]] : []))
    : [];
}

/** The ID of each of the app's assets by its key, from the asset index among `appDocs`. */
export function assetIdsByKey(appDocs: readonly DocLike[]): ReadonlyMap<string, string> {
  return new Map(
    [...assetsByKey(appDocs)].flatMap(([key, a]) => (typeof a["id"] === "string" ? [[key, a["id"]] as const] : [])),
  );
}

/** The recipe that lists the asset of `key` in the plugin's `dynamicAssets`, once. */
export function listAssetRecipe(key: string): (plugin: Obj) => void {
  return (plugin) => {
    const listed: unknown[] = Array.isArray(plugin["dynamicAssets"]) ? plugin["dynamicAssets"] : [];
    if (!listed.some((d) => isObj(d) && d["key"] === key)) {
      plugin["dynamicAssets"] = [...listed, { key }];
    }
  };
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

/**
 * The keys the plugin (its documents, `pluginDocs`) lists in `dynamicAssets` for media widgets, each to its asset's
 * media type in the app's asset index (among `appDocs`): video, audio, Lottie and Rive (AST-005).
 */
export function dynamicMediaOf(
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
    const type = String(byKey.get(key)?.["mediaType"]);
    if (MEDIA.has(type)) {
      out.set(key, type);
    }
  }
  return out;
}

/**
 * A media widget's props whose `url` is `asset:<key>`: kept when the key names a listed asset of a kind the widget
 * plays, else with an empty url, which the canvas draws as the error state the device shows.
 */
function mediaPropsOf(type: string, props: Obj, url: string, media: ReadonlyMap<string, string>): Obj {
  const kind = media.get(url.slice(ASSET_SCHEME.length));
  return kind !== undefined && MEDIA_WIDGETS.get(type)?.has(kind) === true ? props : { ...props, url: "" };
}

/** A media widget's node with its `asset:` url checked against `media`; undefined for anything else. */
function mediaNodeOf(value: Obj, media: ReadonlyMap<string, string>): Obj | undefined {
  const type = value["type"];
  const props = value["props"];
  if (typeof type !== "string" || !MEDIA_WIDGETS.has(type) || !isObj(props)) {
    return undefined;
  }
  const url = props["url"];
  if (typeof url !== "string" || !url.startsWith(ASSET_SCHEME)) {
    return value;
  }
  const next = mediaPropsOf(type, props, url, media);
  return next === props ? value : { ...value, props: next };
}

/** An image source with an `asset:<key>` url: the listed asset of the key, else the source without a picture. */
function sourceOf(source: Obj, url: string, declared: ReadonlyMap<string, string>): Obj {
  const { url: _url, ...rest } = source;
  const id = declared.get(url.slice(ASSET_SCHEME.length));
  return id === undefined ? rest : { asset: { $asset: id }, ...rest };
}

function rewrite(value: unknown, declared: ReadonlyMap<string, string>, media: ReadonlyMap<string, string>): unknown {
  if (Array.isArray(value)) {
    let changed = false;
    const out = value.map((v) => {
      const r = rewrite(v, declared, media);
      changed ||= r !== v;
      return r;
    });
    return changed ? out : value;
  }
  if (!isObj(value)) {
    return value;
  }
  // A media widget's url names media, not an image source.
  const node = mediaNodeOf(value, media);
  if (node !== undefined) {
    return node;
  }
  const url = value["url"];
  if (typeof url === "string" && url.startsWith(ASSET_SCHEME) && value["asset"] === undefined) {
    return sourceOf(value, url, declared);
  }
  let out: Obj | undefined;
  for (const [key, child] of Object.entries(value)) {
    // A node's handlers name no image.
    const r = key === "events" ? child : rewrite(child, declared, media);
    if (r !== child) {
      out ??= { ...value };
      out[key] = r;
    }
  }
  return out ?? value;
}

/**
 * The tree as the device shows it with the plugin's listed images (`declared`, key to asset ID) and media (`media`,
 * key to media type): every image source whose `url` is `asset:<key>` names the listed asset instead, or, for a key
 * the plugin does not list, no picture; a media widget whose `url` names no listed asset it plays gets an empty url,
 * drawn as its error state. An unchanged tree is returned as it is.
 */
export function withDynamicAssets(
  root: Node | undefined,
  declared: ReadonlyMap<string, string>,
  media: ReadonlyMap<string, string> = new Map(),
): Node | undefined {
  return root === undefined ? root : (rewrite(root, declared, media) as Node);
}
