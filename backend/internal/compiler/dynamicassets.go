// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"maps"
	"slices"
	"strconv"
	"strings"

	flatbuffers "github.com/google/flatbuffers/go"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// Images chosen by data (AST-004). A plugin lists in dynamicAssets the
// image assets its expressions may name: an image source whose url is
// `asset:<key>` shows the asset of that key. The plugin bundle carries
// the listed assets, as the icon font carries the glyphs of dynamicIcons,
// and its meta maps each key to its asset, so the runtime resolves an
// `asset:` url within that list only and fetches nothing for it.

// assetScheme prefixes an image source's url that names a listed asset.
const assetScheme = "asset:"

// imageSourceType is the value type of an image's source.
const imageSourceType = "ImageSource"

// rasterImage reports whether an asset is a picture every image source
// shows: an SVG is drawn from its vector form by Image alone (CMP-031),
// and fonts and animations are no images.
func rasterImage(m schema.MediaType) bool {
	switch m {
	case schema.MediaTypeImagePng, schema.MediaTypeImageJpeg, schema.MediaTypeImageWebp, schema.MediaTypeImageGif:
		return true
	default:
		return false
	}
}

// assetsByKey indexes the asset index by key.
func (u *unit) assetsByKey() map[string]*schema.AssetEntry {
	out := map[string]*schema.AssetEntry{}
	if idx := u.project.Assets; idx != nil && idx.Doc != nil {
		for i := range idx.Doc.Assets {
			out[idx.Doc.Assets[i].Key] = &idx.Doc.Assets[i]
		}
	}
	return out
}

// declaredAssets maps the keys a plugin lists in dynamicAssets to their
// raster images; a key that names none is left out (reported by
// resolveDynamicAssets). Nil for no plugin, or one that lists none.
func (u *unit) declaredAssets(pl *plugin) map[string]*schema.AssetEntry {
	if pl == nil || len(pl.doc.DynamicAssets) == 0 {
		return nil
	}
	byKey := u.assetsByKey()
	out := map[string]*schema.AssetEntry{}
	for _, d := range pl.doc.DynamicAssets {
		if a, ok := byKey[d.Key]; ok && rasterImage(a.MediaType) {
			out[d.Key] = a
		}
	}
	return out
}

// resolveDynamicAssets checks that every key a plugin lists in
// dynamicAssets names a raster image of the asset index, and records the
// plugin's use of each.
func (u *unit) resolveDynamicAssets(pl *plugin) {
	if len(pl.doc.DynamicAssets) == 0 {
		return
	}
	byKey := u.assetsByKey()
	for i, d := range pl.doc.DynamicAssets {
		ptr := plxerr.Pointer("dynamicAssets", strconv.Itoa(i), "key")
		a, ok := byKey[d.Key]
		switch {
		case !ok:
			u.report(plxerr.UnresolvedReference, pl.file, ptr, "no asset with key %q in assets/index.json", d.Key)
		case !rasterImage(a.MediaType):
			u.report(plxerr.UndeclaredDynamicAsset, pl.file, ptr, "asset %q is %s, not a PNG, JPEG, WebP or GIF image that an image source shows", d.Key, a.MediaType)
		default:
			u.graph.add(Edge{From: pl.doc.ID, Kind: EdgeUsesAsset, To: a.ID, File: pl.file, Path: ptr})
		}
	}
}

// useImageSource checks an image source written literally: a url
// `asset:<key>` names an image its plugin lists in dynamicAssets.
func (u *unit) useImageSource(c vctx, v *value, vt *registry.ValueType) bool {
	urlField, _ := vt.Field("url")
	for _, e := range v.entries {
		if e.id != urlField.ID || e.value.kind != fbs.ValueKindString {
			continue
		}
		key, ok := strings.CutPrefix(e.value.s, assetScheme)
		if !ok {
			continue
		}
		if _, declared := u.declaredAssets(c.pl)[key]; !declared {
			u.report(plxerr.UndeclaredDynamicAsset, c.file, c.ptr+plxerr.Pointer("url"),
				"%q names no image the plugin lists in dynamicAssets; list its key there, or name the asset with $asset", e.value.s)
			return false
		}
	}
	return true
}

// dynamicAssetTables writes the images a plugin lists for its meta, sorted
// by key; 0 when it lists none.
func (u *unit) dynamicAssetTables(b *flatbuffers.Builder, pl *plugin) flatbuffers.UOffsetT {
	declared := u.declaredAssets(pl)
	if len(declared) == 0 {
		return 0
	}
	keys := slices.Sorted(maps.Keys(declared))
	names := make([]flatbuffers.UOffsetT, len(keys))
	for i, k := range keys {
		names[i] = b.CreateString(k)
	}
	offs := make([]flatbuffers.UOffsetT, len(keys))
	for i, k := range keys {
		fbs.DynamicAssetStart(b)
		fbs.DynamicAssetAddKey(b, names[i])
		fbs.DynamicAssetAddAsset(b, createUUID(b, declared[k].ID))
		offs[i] = fbs.DynamicAssetEnd(b)
	}
	return offsetVector(b, offs)
}
