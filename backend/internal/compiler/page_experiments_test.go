// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"bytes"
	"encoding/json"
	"slices"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// The documents a page experiment adds to the experiments project.
const (
	expHomeID     = "01f0c450-6c00-7000-8000-00000000070a"
	expBoldID     = "01f0c450-6c00-7000-8000-0000000007b1"
	expBoldPage   = "plugins/shop/pages/home-bold.page.json"
	expPageExp    = "experiments/homePage.experiment.json"
	expPluginFile = "plugins/shop/plugin.json"
)

// withPageExperiment adds to the experiments project a variant page of home
// — the same page but its identity, without a route, with a root of its own
// — and the page experiment homePage that shows it to variant bold.
func withPageExperiment(t *testing.T) fstest.MapFS {
	t.Helper()
	m := experimentsProject(t)
	var home map[string]any
	if err := json.Unmarshal(m[expPage].Data, &home); err != nil {
		t.Fatal(err)
	}
	home["id"], home["key"] = expBoldID, "home-bold"
	delete(home, "route")
	home["root"] = map[string]any{
		"id": "01f0c450-6c00-7000-8000-0000000007b2", "type": "Scaffold",
		"slots": map[string]any{"body": map[string]any{"id": "01f0c450-6c00-7000-8000-0000000007b3", "type": "Text", "props": map[string]any{"data": "Bold"}}},
	}
	put(t, m, expBoldPage, home)
	edit(t, m, expPluginFile, func(doc map[string]any) {
		doc["pages"] = append(doc["pages"].([]any), expBoldID)
	})
	put(t, m, expPageExp, map[string]any{
		"schemaVersion": "1.0.0", "kind": "experiment", "id": "01f0c450-6c00-7000-8000-0000000007b4", "key": "homePage",
		"scope": "page", "page": expHomeID, "salt": "home-page-1", "holdout": 0, "minimumSampleSize": 100,
		"primaryMetric": map[string]any{"event": "purchase", "kind": "proportion", "direction": "increase"},
		"variants": []any{
			map[string]any{"name": "control", "control": true, "weight": 50},
			map[string]any{"name": "bold", "weight": 50, "page": expBoldID},
		},
	})
	return m
}

// put writes a JSON document into the project.
func put(t *testing.T, m fstest.MapFS, file string, doc any) {
	t.Helper()
	raw, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	m[file] = &fstest.MapFile{Data: raw}
}

// pageVariants lists, per page section of a plugin bundle, the experiments
// of its Variant nodes and their arms, in node order.
func pageVariants(b *bundle.Bundle) (pages int, arms [][]string) {
	for _, s := range b.Sections {
		if s.Kind.String() != "page" {
			continue
		}
		pages++
		pg := fbs.GetRootAsPage(s.Data, 0)
		var (
			n   fbs.Node
			v   fbs.Variant
			arm fbs.VariantArm
		)
		for i := range pg.NodesLength() {
			if !pg.Nodes(&n, i) || n.Variant(&v) == nil {
				continue
			}
			names := []string{string(pg.Strings(int(v.Experiment())))}
			for j := range v.ArmsLength() {
				v.Arms(&arm, j)
				names = append(names, string(pg.Strings(int(arm.Name()))))
			}
			arms = append(arms, names)
		}
	}
	return pages, arms
}

// Verifies: ABT-001, STU-103, CMP-002.
// A page experiment shows each variant a full page of its own at the
// experiment's page's route (build log row 329): the variant page is folded
// into the page as a Variant at its root, the plugin bundle carries one page
// as before, and the build stays byte-identical.
func TestPageExperimentFoldsVariantPages_ABT_001(t *testing.T) {
	t.Parallel()
	res := Compile(withPageExperiment(t), DefaultOptions())
	if len(res.Diagnostics) > 0 {
		t.Fatalf("diagnostics:\n%s", list(res.Diagnostics))
	}
	read := readAll(t, res)
	pages, arms := pageVariants(read[1])
	if pages != 1 {
		t.Errorf("the plugin bundle has %d pages, want 1: the variant page is folded into home", pages)
	}
	if !slices.ContainsFunc(arms, func(a []string) bool { return slices.Equal(a, []string{"homePage", "control", "bold"}) }) {
		t.Errorf("Variant nodes = %v, want homePage with control and bold at home's root", arms)
	}
	if !slices.ContainsFunc(arms, func(a []string) bool { return a[0] == "heroLayout" }) {
		t.Errorf("Variant nodes = %v: the control's own Variant (heroLayout) is gone", arms)
	}
	again := Compile(withPageExperiment(t), DefaultOptions())
	for i := range res.Plugins {
		if !bytes.Equal(res.Plugins[i].Data, again.Plugins[i].Data) {
			t.Errorf("plugin bundle %s differs between two compilations", res.Plugins[i].Key)
		}
	}
	if res.Project == nil || len(res.Project.Plugins[0].Pages) != 2 {
		t.Error("the project a caller gets back is not the one it gave: the variant page must stay in it")
	}
}

// Verifies: ABT-001, STU-103.
// A page experiment that cannot be folded is refused where its fault is: a
// variant page with a route of its own, one whose title differs from its
// page's, a variant naming no page or an unknown one, and an experiment
// naming no page.
func TestPageExperimentDiagnostics_ABT_001(t *testing.T) {
	t.Parallel()
	cases := []struct {
		name, file, ptr string
		code            plxerr.Code
		edit            func(m fstest.MapFS)
	}{
		{"variant page with a route", expBoldPage, "/route", plxerr.ConstraintViolation, func(m fstest.MapFS) {
			edit(t, m, expBoldPage, func(d map[string]any) { d["route"] = "home-bold" })
		}},
		{"variant page with another title", expBoldPage, "/title", plxerr.ConstraintViolation, func(m fstest.MapFS) {
			edit(t, m, expBoldPage, func(d map[string]any) { d["title"] = "Another title" })
		}},
		{"variant naming an unknown page", expPageExp, "/variants/1/page", plxerr.UnresolvedReference, func(m fstest.MapFS) {
			edit(t, m, expPageExp, func(d map[string]any) {
				d["variants"].([]any)[1].(map[string]any)["page"] = "01f0c450-6c00-7000-8000-0000000007ff"
			})
		}},
		{"variant naming no page", expPageExp, "/variants/1/page", plxerr.MissingProperty, func(m fstest.MapFS) {
			edit(t, m, expPageExp, func(d map[string]any) { delete(d["variants"].([]any)[1].(map[string]any), "page") })
		}},
		{"experiment naming no page", expPageExp, "/page", plxerr.MissingProperty, func(m fstest.MapFS) {
			edit(t, m, expPageExp, func(d map[string]any) { delete(d, "page") })
		}},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			m := withPageExperiment(t)
			tc.edit(m)
			res := Compile(m, DefaultOptions())
			wantDiag(t, res, tc.code, tc.file, tc.ptr)
			if res.App != nil {
				t.Error("a bundle was produced from an invalid project")
			}
		})
	}
}
