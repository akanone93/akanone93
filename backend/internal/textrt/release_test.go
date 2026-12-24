// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: CHN-009.
func TestOpenDecodesTheDocuments_CHN_009(t *testing.T) {
	t.Parallel()
	r := openState(t)
	if r.Sequence() != 7 || r.Environment() != "production" || r.AppID() != "01f0c450-6c00-7000-8000-000000000501" {
		t.Errorf("release %d %s %s", r.Sequence(), r.Environment(), r.AppID())
	}
	if !slices.Equal(r.Plugins(), []string{"notes"}) || r.Size() < 10_000 {
		t.Errorf("plugins %v, size %d", r.Plugins(), r.Size())
	}
	p, _ := r.plugin("notes")
	if p.entry == nil || p.entry.id != homeID || len(p.pages) != 2 {
		t.Fatalf("entry %+v of %d pages", p.entry, len(p.pages))
	}
	c, ok := p.component(tallyID)
	if !ok || len(c.props) != 1 || c.props[0].name != "label" || len(c.state) != 1 {
		t.Errorf("component %+v", c)
	}
	graph := p.graphs["01f0c450-6c00-7000-8000-000000000505"]
	if graph == nil || graph.key != "bump" || len(graph.steps) != 4 || graph.steps[0].next != 1 || graph.steps[3].next != -1 {
		t.Fatalf("graph %+v", graph)
	}
	if got := graph.steps[0].id; got != "more" || len(graph.steps[0].input) != 2 || len(graph.state) != 1 {
		t.Errorf("step %q with %d inputs", got, len(graph.steps[0].input))
	}
	detail, _ := r.page(detailID)
	if len(detail.forms) != 1 || len(detail.forms[0].fields) != 3 || len(detail.forms[0].fields[0].validators) != 1 {
		t.Errorf("forms %+v", detail.forms)
	}
	if _, ok := r.page("nothing"); ok {
		t.Error("found a page that is not there")
	}
	if _, ok := r.plugin("nothing"); ok {
		t.Error("found a plugin that is not there")
	}
	root := detail.nodes[0]
	if len(root.children) != 4 || root.prop(9999) != nil || len(detail.nodes[root.children[0]].props) == 0 {
		t.Errorf("root %+v", root)
	}
}

// The conformance bundles the devices run open unchanged.
// Verifies: CHN-009.
func TestOpenReadsTheConformanceBundles_CHN_009(t *testing.T) {
	t.Parallel()
	for project, plugin := range map[string]string{"state": "notes", "routing": "nav"} {
		t.Run(project, func(t *testing.T) {
			t.Parallel()
			load := func(key, file string) Bundle {
				data, err := os.ReadFile(filepath.Join("..", "..", "..", "schema", "testdata", "bundles", project, file+".pxb"))
				if err != nil {
					t.Fatal(err)
				}
				hash, err := bundle.HashOf(data)
				if err != nil {
					t.Fatal(err)
				}
				return Bundle{Key: key, Hash: hash, Data: data}
			}
			src := Source{App: load("", project), Plugins: []Bundle{load(plugin, plugin)}, Sequence: 1, Environment: "production"}
			r, err := openForTest(src, Options{Features: everyFeature})
			if err != nil {
				t.Fatal(err)
			}
			s := startSession(t, r, sessionOptions{})
			for _, pg := range r.plugins[0].pages {
				for _, n := range pg.nodes {
					if n.component == "" {
						continue
					}
					if _, ok := r.plugins[0].component(n.component); !ok {
						t.Errorf("page %s shows the unknown component %s", pg.key, n.component)
					}
				}
				if len(pg.params) == 0 {
					if _, err := s.push(pg, nil, nil); err != nil {
						t.Errorf("page %s: %v", pg.key, err)
					}
				}
			}
		})
	}
}

// Every byte of a bundle is covered by the hash the manifest names.
// Verifies: SEC-052, CHN-010.
func TestOpenRefusesATamperedBundle_SEC_052(t *testing.T) {
	t.Parallel()
	src := stateSource(t)
	size := len(src.App.Data)
	for _, at := range []int{0, 5, 40, 100, size / 3, size / 2, size - 1} {
		bad := src
		bad.App.Data = slices.Clone(src.App.Data)
		bad.App.Data[at] ^= 0x40
		_, err := openForTest(bad, Options{Features: everyFeature})
		wantCode(t, err, plxerr.TextReleaseUnavailable)
	}
	other := src
	other.App.Hash[3] ^= 1
	_, err := openForTest(other, Options{Features: everyFeature})
	wantCode(t, err, plxerr.TextReleaseUnavailable)
	if err == nil || !strings.Contains(err.Error(), "hash") {
		t.Errorf("the error does not name the hash: %v", err)
	}
	swapped := src
	swapped.Plugins = []Bundle{{Key: "notes", Hash: src.Plugins[0].Hash, Data: src.App.Data}}
	_, err = openForTest(swapped, Options{Features: everyFeature})
	wantCode(t, err, plxerr.TextReleaseUnavailable)
}

// Verifies: CHN-010.
func TestOpenChecksTheChannel_CHN_010(t *testing.T) {
	t.Parallel()
	src := stateSource(t)
	yes := Options{Features: everyFeature}
	known := channelMeta{features: []string{"text.v1"}}
	enabled := src
	enabled.App = withChannel(t, src.App, known)
	enabled.Plugins = []Bundle{withChannel(t, src.Plugins[0], channelMeta{features: []string{"text.alternative.v1", "text.v1"}, entry: detailID})}
	r, err := Open(enabled, yes)
	if err != nil {
		t.Fatal(err)
	}
	if got := r.plugins[0].entry; got == nil || got.id != detailID {
		t.Errorf("entry page %+v", got)
	}
	if c := r.app.channel; len(c.menu) != 1 || len(c.riskLimits) != 1 || c.riskLimits[0].perDay != 3 {
		t.Errorf("channel settings %+v", c)
	}

	noFeature := enabled
	noFeature.App = withChannel(t, src.App, channelMeta{features: []string{"text.v1", "text.video.v1"}})
	pluginFeature := enabled
	pluginFeature.Plugins = []Bundle{withChannel(t, src.Plugins[0], channelMeta{features: []string{"text.v2"}})}
	noPlugin := enabled
	noPlugin.Plugins = src.Plugins
	for name, c := range map[string]struct {
		src  Source
		o    Options
		want string
	}{
		"app needs a feature":    {noFeature, yes, "text.video.v1"},
		"plugin needs a feature": {pluginFeature, yes, "text.v2"},
		"app is not enabled":     {src, yes, "not enabled"},
		"no plugin is enabled":   {noPlugin, yes, "no plugin"},
		"runtime feature":        {enabled, Options{}, ""},
	} {
		_, err := Open(c.src, c.o)
		wantCode(t, err, plxerr.TextReleaseUnavailable)
		if err != nil && !strings.Contains(err.Error(), c.want) {
			t.Errorf("%s: %v does not name %q", name, err, c.want)
		}
	}
}
