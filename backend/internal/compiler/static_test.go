// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// featured is a static source of the shop plugin: tasks whose data is
// its config.value, beside a design-time mock (DAT-001, build log
// row 360). It is the plugin's fourth source.
const featured = `{"id": "01d0c450-6c00-7000-8000-0000000000f1", "name": "featured", "kind": "static",
	"type": "list<Task>", "config": {"value": [{"id": "t1", "title": "Tea", "done": false}]},
	"mock": [{"id": "m1", "title": "Mocked", "done": true}]}`

const featuredPtr = "/dataSources/3"

// withFeatured is the data project with the featured source, edited by f.
func withFeatured(t *testing.T, f func(src map[string]any)) fstest.MapFS {
	t.Helper()
	m := project(t, dataDir)
	edit(t, m, shopFile, func(doc map[string]any) {
		src, _ := raw(t, featured).(map[string]any)
		if f != nil {
			f(src)
		}
		doc["dataSources"] = append(doc["dataSources"].([]any), src)
	})
	return m
}

// TestStaticSourceValueIsEncoded checks that a static source's
// config.value is the data the bundle carries, in release and
// development bundles alike, while its mock ships in development bundles
// only (DAT-001, DAT-080).
// Verifies: DAT-001, DAT-080.
func TestStaticSourceValueIsEncoded(t *testing.T) {
	t.Parallel()
	for _, mode := range []Mode{Release, Development} {
		opts := DefaultOptions()
		opts.Mode = mode
		res := Compile(withFeatured(t, nil), opts)
		onlyRaised(t, res)
		cfg, strs := sourceConfig(t, readAll(t, res)[1], "featured")
		v := valueEntry(cfg, strs, "value")
		if v == nil || v.Kind() != fbs.ValueKindList || v.ItemsLength() != 1 {
			t.Fatalf("mode %v: config.value not encoded as a list of one", mode)
		}
		var item fbs.Value
		v.Items(&item, 0)
		if title := valueEntry(&item, strs, "title"); title == nil || strs(title.S()) != "Tea" {
			t.Errorf("mode %v: the item's title is not the document's", mode)
		}
		mocks := valueEntry(cfg, strs, "mocks")
		if mode == Release && mocks != nil {
			t.Error("a release bundle carries the static source's mock")
		}
		if mode == Development && (mocks == nil || valueEntry(mocks, strs, "success") == nil) {
			t.Error("a development bundle lacks the static source's mock")
		}
	}
}

// TestInvalidStaticSources checks each compile-time check of a static
// source's config: its value is required, typed by the source and a
// literal, it is the only property, and it is linted as bundled data.
// Verifies: DAT-001, SEC-107.
func TestInvalidStaticSources(t *testing.T) {
	t.Parallel()
	cfg := featuredPtr + "/config"
	cases := []struct {
		name   string
		config string // "" removes the config
		code   plxerr.Code
		ptr    string
	}{
		{"no config", "", plxerr.DataSourceConfigInvalid, cfg},
		{"no value", `{}`, plxerr.DataSourceConfigInvalid, cfg},
		{"an unknown property", `{"value": [], "items": 8}`, plxerr.DataSourceConfigInvalid, cfg},
		{"a value of another type", `{"value": [{"id": 1, "title": "Tea", "done": false}]}`, plxerr.ValueTypeMismatch, cfg + "/value/0/id"},
		{"null for a list", `{"value": null}`, plxerr.ValueTypeMismatch, cfg + "/value"},
		{"a binding", `{"value": {"$expr": "[]"}}`, plxerr.ValueTypeMismatch, cfg + "/value"},
		{"a credential", `{"value": [{"id": "t1", "title": "AKIAIOSFODNN7EXAMPLE", "done": false}]}`, plxerr.SecretLikeValue, cfg + "/value/0/title"},
		{"a cleartext URL", `{"value": [{"id": "t1", "title": "http://example.com/a", "done": false}]}`, plxerr.InsecureURL, cfg + "/value/0/title"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			m := withFeatured(t, func(src map[string]any) {
				if c.config == "" {
					delete(src, "config")
				} else {
					src["config"] = raw(t, c.config)
				}
			})
			wantDiag(t, compileFS(m), c.code, shopFile, c.ptr)
		})
	}
}
