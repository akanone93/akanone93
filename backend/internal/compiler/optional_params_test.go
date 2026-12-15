// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"slices"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// TestOptionalParamWithoutDefault_NAV_007 checks that an optional page
// parameter with a non-nullable type and no default is a warning at compile
// time (build log row 375): a link without it finds no value its type
// allows, so the runtime refuses the page on entry with PLX-4101.
//
// Verifies: NAV-007.
func TestOptionalParamWithoutDefault_NAV_007(t *testing.T) {
	t.Parallel()
	res := features(t, func(m fstest.MapFS) {
		edit(t, m, listFile, func(doc map[string]any) {
			doc["params"] = raw(t, `[
				{"name": "slug", "type": "string", "mock": "bank"},
				{"name": "q", "type": "string?", "mock": "x"},
				{"name": "n", "type": "int", "default": 1, "mock": 2},
				{"name": "tags", "type": "list<string>", "required": false, "mock": ["a"]},
				{"name": "maybe", "type": "list<string>?", "required": false, "mock": []}]`)
		})
	})
	noErrors(t, res)
	var at []string
	for _, d := range res.Diagnostics {
		if d.Code != plxerr.OptionalParamWithoutDefault {
			continue
		}
		if d.Severity != plxerr.SeverityWarning {
			t.Errorf("%s is %s, want a warning", d, d.Severity)
		}
		at = append(at, d.File+"#"+d.Path)
	}
	if want := []string{listFile + "#/params/0", listFile + "#/params/3"}; !slices.Equal(at, want) {
		t.Errorf("warned at %v, want %v; got:\n%s", at, want, list(res.Diagnostics))
	}
}
