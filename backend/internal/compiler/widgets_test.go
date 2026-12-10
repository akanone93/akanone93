// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"crypto/sha256"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/compiler/media"

	"github.com/nightCode42/plux3/backend/internal/icons/fonts"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// widgetsDir is the widget gallery: pages that use every widget of the
// phases reached, for the runtime's rendering tests (ADR-0031).
var widgetsDir = filepath.Join("..", "..", "..", "schema", "testdata", "documents", "widgets")

// Verifies: CMP-002, QA-003.
// The widget gallery compiles without diagnostics, uses every P3 Layer 1
// widget, and its bundles are pinned byte for byte.
func TestWidgetsGoldenBundles(t *testing.T) {
	t.Parallel()
	opts := DefaultOptions()
	opts.IconFont = fonts.Build
	opts.AssetVariants = galleryVariants(t)
	res := Compile(os.DirFS(widgetsDir), opts)
	if len(res.Diagnostics) > 0 {
		t.Fatalf("diagnostics:\n%s", list(res.Diagnostics))
	}
	used := map[uint32]bool{}
	for _, b := range readAll(t, res) {
		for _, s := range b.Sections {
			var nodes func(*fbs.Node, int) bool
			var count int
			switch s.Kind {
			case bundle.SectionPage:
				pg := fbs.GetRootAsPage(s.Data, 0)
				nodes, count = pg.Nodes, pg.NodesLength()
			case bundle.SectionComponent:
				c := fbs.GetRootAsComponent(s.Data, 0)
				nodes, count = c.Nodes, c.NodesLength()
			default:
				continue
			}
			var n fbs.Node
			for i := range count {
				if nodes(&n, i) {
					used[n.Widget()] = true
				}
			}
		}
	}
	for _, w := range registry.Widgets() {
		if w.Phase == "P3" && w.Layer == 1 && !used[w.ID] {
			t.Errorf("the gallery does not use %s", w.Type)
		}
	}
	for _, b := range append([]*Bundle{res.App}, res.Plugins...) {
		checkGolden(t, filepath.Join(goldenRoot, "widgets", b.Key+".pxb"), b.Data)
	}
	checkGoldenFiles(t, filepath.Join(goldenRoot, "widgets", "icons"), res.Files)
	if !slices.ContainsFunc(res.Plugins, func(b *Bundle) bool { return b.Key == "gallery" }) {
		t.Error("no gallery plugin")
	}
}

// galleryVariants gives the gallery's SVG the vector_graphics variant the
// plux_svgc tests pin (CMP-031), as the server's asset job would.
func galleryVariants(t *testing.T) func([sha256.Size]byte) []AssetVariant {
	t.Helper()
	svg, err := os.ReadFile(filepath.Join(widgetsDir, "assets", "icons", "check.svg"))
	if err != nil {
		t.Fatal(err)
	}
	vec, err := os.ReadFile(filepath.Join(goldenRoot, "widgets", "variants", "check.vec"))
	if err != nil {
		t.Fatal(err)
	}
	return func(sum [sha256.Size]byte) []AssetVariant {
		if sum != sha256.Sum256(svg) {
			return nil
		}
		return []AssetVariant{{MediaType: media.VectorGraphics, Hash: sha256.Sum256(vec), Size: int64(len(vec))}}
	}
}

// Verifies: PXL-002.
// A handler reads its event through the payload type the registry
// declares, even a registry value type: a RangeSlider's RangeValues has
// start and end (the gallery stores event.start), and nothing else.
func TestRegistryTypedEventPayload(t *testing.T) {
	t.Parallel()
	m := project(t, widgetsDir)
	const page = "plugins/gallery/pages/inputs.page.json"
	edit(t, m, page, func(doc map[string]any) {
		var find func(any) map[string]any
		find = func(v any) map[string]any {
			switch v := v.(type) {
			case map[string]any:
				if v["type"] == "RangeSlider" {
					return v
				}
				for _, c := range v {
					if n := find(c); n != nil {
						return n
					}
				}
			case []any:
				for _, c := range v {
					if n := find(c); n != nil {
						return n
					}
				}
			}
			return nil
		}
		step := at(t, find(doc), "events/onChanged/steps/0/input/value")
		step["$expr"] = "event.middle"
	})
	res := Compile(m, DefaultOptions())
	if len(res.Diagnostics) != 1 || res.Diagnostics[0].Code != plxerr.PXLUnknownField || res.Diagnostics[0].File != page {
		t.Fatalf("event.middle:\n%s", list(res.Diagnostics))
	}
}

// Verifies: WGT-001.
// A prop its descriptor requires with another (`requiredWith`) must be set
// whenever the other is, literal or bound, as the runtime demands: a map
// that draws tiles shows the tile provider's attribution, and without it
// the device refuses the node (PLX-4001). The compiler reports PLX-1107 at
// the node instead; both props, neither, or the attribution alone compile.
// A null literal leaves a prop unset. The check holds inside components.
func TestRequiredWithProps(t *testing.T) {
	t.Parallel()
	const (
		tiles  = `"tileUrlTemplate": "https://tiles.example.com/{z}/{x}/{y}.png"`
		bound  = `"tileUrlTemplate": {"$expr": "\"https://tiles.example.com/{z}/{x}/{y}.png\""}`
		notice = `"attribution": "Example maps"`
		want   = "attribution is required when tileUrlTemplate is set"
	)
	required := map[string]string{
		"MapView":         `"semanticLabel": "Places", "center": {"lat": 52.5, "lng": 13.4}`,
		"OrderTrackerMap": `"semanticLabel": "Order", "origin": {"lat": 52.5, "lng": 13.4}, "destination": {"lat": 52.6, "lng": 13.5}`,
	}
	cases := []struct {
		name    string
		props   []string
		missing bool
	}{
		{"tiles without attribution", []string{tiles}, true},
		{"bound tiles without attribution", []string{bound}, true},
		{"tiles with a null attribution", []string{tiles, `"attribution": null`}, true},
		{"tiles and attribution", []string{tiles, notice}, false},
		{"bound tiles and attribution", []string{bound, notice}, false},
		{"neither", nil, false},
		{"attribution alone", []string{notice}, false},
		{"null tiles", []string{`"tileUrlTemplate": null`}, false},
	}
	ptr := "/" + pageColumn + "/children/" + strconv.Itoa(ownChildren)
	for _, typ := range []string{"MapView", "OrderTrackerMap"} {
		for _, tc := range cases {
			t.Run(typ+"/"+tc.name, func(t *testing.T) {
				t.Parallel()
				props := strings.Join(append([]string{required[typ]}, tc.props...), ", ")
				m := a11yProject(t, "standard", "#000000", "#FFFFFF", `[{"id": "%ID%", "type": "`+typ+`", "props": {`+props+`}}]`)
				edit(t, m, "app.json", func(doc map[string]any) { doc["minRuntimeVersion"] = "0.6.0" })
				res := compileFS(m)
				if !tc.missing {
					if res.Diagnostics.HasErrors() {
						t.Fatalf("diagnostics:\n%s", list(res.Diagnostics))
					}
					return
				}
				var got []plxerr.Diagnostic
				for _, d := range res.Diagnostics {
					if d.Severity == plxerr.SeverityError {
						got = append(got, d)
					}
				}
				if len(got) != 1 || got[0].Code != plxerr.MissingRequiredProp || got[0].File != calculatorPage ||
					got[0].Path != ptr || !strings.Contains(got[0].Message, want) {
					t.Fatalf("want one %s at %s#%s saying %q; got:\n%s", plxerr.MissingRequiredProp, calculatorPage, ptr, want, list(res.Diagnostics))
				}
			})
		}
	}
	t.Run("inside a component", func(t *testing.T) {
		t.Parallel()
		m := project(t, featuresDir)
		edit(t, m, badgeFile, func(doc map[string]any) {
			child := at(t, doc, "root/slots/child")
			child["type"] = "MapView"
			child["props"] = raw(t, "{"+required["MapView"]+", "+tiles+"}")
		})
		wantDiag(t, compileFS(m), plxerr.MissingRequiredProp, badgeFile, "/root/slots/child")
	})
}
