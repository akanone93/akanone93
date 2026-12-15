// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// IDs of the assets dynamicAssetsProject adds beside the fixture's logo.
const (
	logoAsset  = "01a0c450-6c00-700d-8000-000000019223"
	badgeAsset = "01a0c450-6c00-700d-8000-0000000192a1"
	markAsset  = "01a0c450-6c00-700d-8000-0000000192a2"
)

// dynamicAssetsProject is the fixture with two more assets, a PNG badge and
// an SVG mark, the plugin listing keys in dynamicAssets, and the page's
// column given the nodes in kids (a11yProject).
func dynamicAssetsProject(t *testing.T, kids string, keys ...string) fstest.MapFS {
	t.Helper()
	m := a11yProject(t, "standard", "#000000", "#FFFFFF", kids)
	m["assets/images/badge.png"] = &fstest.MapFile{Data: m["assets/images/logo.png"].Data}
	m["assets/icons/mark.svg"] = &fstest.MapFile{Data: []byte(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"/>`)}
	edit(t, m, "assets/index.json", func(doc map[string]any) {
		doc["assets"] = append(doc["assets"].([]any),
			map[string]any{"id": badgeAsset, "key": "badge", "file": "images/badge.png", "mediaType": "image/png"},
			map[string]any{"id": markAsset, "key": "mark", "file": "icons/mark.svg", "mediaType": "image/svg+xml"})
	})
	if len(keys) > 0 {
		edit(t, m, pluginFile, func(doc map[string]any) {
			list := make([]any, len(keys))
			for i, k := range keys {
				list[i] = map[string]any{"key": k}
			}
			doc["dynamicAssets"] = list
		})
	}
	return m
}

// Verifies: AST-004.
// A plugin lists the image assets its expressions may choose by key: its
// bundle carries them, and its meta maps each key to its asset, sorted by
// key, for the runtime to resolve `asset:<key>` within that list only.
func TestDynamicAssetsAreCarriedWithTheirKeys(t *testing.T) {
	t.Parallel()
	node := `[{"id": "%ID%", "type": "Image", "props": {"semanticLabel": "Badge",
		"source": {"$expr": "{\"url\": \"asset:\" + (device.darkMode ? \"logo\" : \"badge\")}"}}}]`
	res := compileFS(dynamicAssetsProject(t, node, "logo", "badge"))
	if res.Diagnostics.HasErrors() {
		t.Fatalf("diagnostics:\n%s", list(res.Diagnostics))
	}
	plugin := readAll(t, res)[1]
	meta := metaOf(t, plugin)
	want := []struct{ key, asset string }{{"badge", badgeAsset}, {"logo", logoAsset}}
	if meta.DynamicAssetsLength() != len(want) {
		t.Fatalf("%d dynamic assets, want %d", meta.DynamicAssetsLength(), len(want))
	}
	var d fbs.DynamicAsset
	for i, w := range want {
		meta.DynamicAssets(&d, i)
		u := d.Asset(nil)
		if string(d.Key()) != w.key || uuidString(uuidOfHalves(u.Hi(), u.Lo())) != w.asset {
			t.Errorf("dynamic asset %d = %s %s, want %s %s", i, d.Key(), uuidString(uuidOfHalves(u.Hi(), u.Lo())), w.key, w.asset)
		}
	}
	carried := map[string]bool{}
	for _, s := range plugin.Sections {
		if s.Kind != bundle.SectionAssetsIndex {
			continue
		}
		idx := fbs.GetRootAsAssetIndex(s.Data, 0)
		var a fbs.Asset
		for i := range idx.AssetsLength() {
			idx.Assets(&a, i)
			carried[string(a.Key())] = true
		}
	}
	if !carried["logo"] || !carried["badge"] || carried["mark"] {
		t.Errorf("the plugin's assets index holds %v, want logo and badge only", carried)
	}
}

// Verifies: AST-004.
// A listed key the asset index lacks, and an asset that is not a raster
// image, are refused where the plugin lists them; a plugin that lists none
// has no dynamic assets in its meta.
func TestDynamicAssetsNameRasterImages(t *testing.T) {
	t.Parallel()
	res := compileFS(dynamicAssetsProject(t, `[]`, "logo", "missing", "mark"))
	wantDiag(t, res, plxerr.UnresolvedReference, pluginFile, "/dynamicAssets/1/key")
	wantDiag(t, res, plxerr.UndeclaredDynamicAsset, pluginFile, "/dynamicAssets/2/key")

	res = compileFS(dynamicAssetsProject(t, `[]`))
	if res.Diagnostics.HasErrors() {
		t.Fatalf("diagnostics:\n%s", list(res.Diagnostics))
	}
	if n := metaOf(t, readAll(t, res)[1]).DynamicAssetsLength(); n != 0 {
		t.Errorf("%d dynamic assets without a declaration", n)
	}
}

// Verifies: AST-004.
// An image source written literally as `asset:<key>` names an image the
// plugin lists; any other key is refused at compile time, in an Image's
// source and in a gallery's list alike.
func TestLiteralAssetSourcesAreDeclared(t *testing.T) {
	t.Parallel()
	image := `[{"id": "%ID%", "type": "Image", "props": {"semanticLabel": "Logo", "source": {"url": "asset:logo"}}}]`
	res := compileFS(dynamicAssetsProject(t, image, "logo"))
	if res.Diagnostics.HasErrors() {
		t.Fatalf("a declared key:\n%s", list(res.Diagnostics))
	}
	res = compileFS(dynamicAssetsProject(t, image, "badge"))
	wantDiag(t, res, plxerr.UndeclaredDynamicAsset, calculatorPage, "/"+pageColumn+"/children/6/props/source/url")
	res = compileFS(dynamicAssetsProject(t, image))
	wantDiag(t, res, plxerr.UndeclaredDynamicAsset, calculatorPage, "/"+pageColumn+"/children/6/props/source/url")
}
