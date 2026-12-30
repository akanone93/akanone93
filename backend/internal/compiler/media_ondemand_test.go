// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"strings"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// IDs of the media assets mediaProject adds.
const (
	clipAsset  = "01a0c450-6c00-700d-8000-0000000193a1" //nolint:gosec // G101: an identifier of a fixture
	soundAsset = "01a0c450-6c00-700d-8000-0000000193a2"
	photoAsset = "01a0c450-6c00-700d-8000-0000000193a3"
)

// mediaProject is dynamicAssetsProject with an MP4 clip, an MP3 sound and
// a PNG photo delivered on demand, the plugin listing keys.
func mediaProject(t *testing.T, kids string, keys ...string) fstest.MapFS {
	t.Helper()
	m := dynamicAssetsProject(t, kids, keys...)
	edit(t, m, "app.json", func(doc map[string]any) { doc["minRuntimeVersion"] = "0.6.0" })
	m["assets/media/clip.mp4"] = &fstest.MapFile{Data: []byte("\x00\x00\x00\x14ftypisom\x00\x00\x02\x00isom\x00\x00\x00\x0emdatframes")}
	m["assets/media/sound.mp3"] = &fstest.MapFile{Data: []byte(strings.Repeat("\xff\xfb\x90\x64", 64))}
	m["assets/images/photo.png"] = &fstest.MapFile{Data: m["assets/images/logo.png"].Data}
	edit(t, m, "assets/index.json", func(doc map[string]any) {
		doc["assets"] = append(doc["assets"].([]any),
			map[string]any{"id": clipAsset, "key": "clip", "file": "media/clip.mp4", "mediaType": "video/mp4"},
			map[string]any{"id": soundAsset, "key": "sound", "file": "media/sound.mp3", "mediaType": "audio/mpeg"},
			map[string]any{"id": photoAsset, "key": "photo", "file": "images/photo.png", "mediaType": "image/png", "delivery": "onDemand"})
	})
	return m
}

const mediaNodes = `[
	{"id": "%ID%", "type": "VideoPlayer", "props": {"url": "asset:clip"}},
	{"id": "01c0c450-6c00-7000-8f00-0000000193b2", "type": "AudioPlayer", "props": {"url": "asset:sound"}},
	{"id": "01c0c450-6c00-7000-8f00-0000000193b3", "type": "Image", "props": {"semanticLabel": "Photo", "source": {"url": "asset:photo"}}}]`

// TestMediaAssetsOnDemand_AST_005 checks that video, audio and an image
// marked onDemand are listed by the plugin, named by media widgets with
// asset:<key>, and carried with on_demand set; the logo stays bundled.
// Verifies: AST-005, AST-004.
func TestMediaAssetsOnDemand_AST_005(t *testing.T) {
	t.Parallel()
	res := compileFS(mediaProject(t, mediaNodes, "clip", "sound", "photo", "logo"))
	if res.Diagnostics.HasErrors() {
		t.Fatalf("diagnostics:\n%s", list(res.Diagnostics))
	}
	plugin := readAll(t, res)[1]
	onDemand := map[string]bool{}
	for _, s := range plugin.Sections {
		if s.Kind != bundle.SectionAssetsIndex {
			continue
		}
		idx := fbs.GetRootAsAssetIndex(s.Data, 0)
		var a fbs.Asset
		for i := range idx.AssetsLength() {
			idx.Assets(&a, i)
			onDemand[string(a.Key())] = a.OnDemand()
		}
	}
	want := map[string]bool{"clip": true, "sound": true, "photo": true, "logo": false}
	for k, v := range want {
		if got, ok := onDemand[k]; !ok || got != v {
			t.Errorf("asset %s: on_demand %v (carried %v), want %v", k, got, ok, v)
		}
	}
}

// TestMediaURLsNameListedAssetsOfTheirKind_AST_005 checks that a media
// widget's literal asset:<key> url names an asset the plugin lists, of a
// kind the widget plays, and that an image source names no video.
// Verifies: AST-005.
func TestMediaURLsNameListedAssetsOfTheirKind_AST_005(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct{ nodes, at string }{
		"unlisted":       {`[{"id": "%ID%", "type": "VideoPlayer", "props": {"url": "asset:other"}}]`, "/props/url"},
		"wrong kind":     {`[{"id": "%ID%", "type": "VideoPlayer", "props": {"url": "asset:sound"}}]`, "/props/url"},
		"video as image": {`[{"id": "%ID%", "type": "Image", "props": {"semanticLabel": "x", "source": {"url": "asset:clip"}}}]`, "/props/source/url"},
	} {
		res := compileFS(mediaProject(t, c.nodes, "clip", "sound"))
		found := false
		for _, d := range res.Diagnostics {
			if d.Code == plxerr.UndeclaredDynamicAsset && strings.HasSuffix(d.Path, c.at) {
				found = true
			}
		}
		if !found {
			t.Errorf("%s: no PLX-1131 at %s; got:\n%s", name, c.at, list(res.Diagnostics))
		}
	}
}

// TestOnDemandAssetsDoNotCountAgainstPluginAssetBytes_AST_005 checks that a
// file delivered on demand, which no sync downloads, is not counted in
// plugin.assetBytes.
// Verifies: AST-005, AST-003.
func TestOnDemandAssetsDoNotCountAgainstPluginAssetBytes_AST_005(t *testing.T) {
	t.Parallel()
	m := mediaProject(t, mediaNodes, "clip", "sound", "photo")
	m["assets/media/clip.mp4"] = &fstest.MapFile{Data: append(m["assets/media/clip.mp4"].Data, make([]byte, 64<<10)...)}
	opts := DefaultOptions()
	lim, err := opts.Limits.Tighten(limits.PluginAssetBytes, limits.ScopeApp, 32<<10)
	if err != nil {
		t.Fatal(err)
	}
	opts.Limits = lim
	res := Compile(m, opts)
	for _, d := range res.Diagnostics {
		if d.Code == plxerr.LimitExceeded {
			t.Errorf("an on-demand file counted against plugin.assetBytes: %s", d)
		}
	}
}
