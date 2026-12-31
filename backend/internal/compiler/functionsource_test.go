// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"slices"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: DAT-001, FN-012, FN-020, BND-008.
// A source of kind `function` calls a function its plugin holds a grant for,
// with an input of the function's type, and never one that asks a person to
// confirm. The bundle requires the feature.
func TestFunctionSource_DAT_001(t *testing.T) {
	t.Parallel()
	confirmed := serverQuote()
	confirmed.RequiresSCA = true
	opts := DefaultOptions()
	opts.Functions = fakeCatalogue{functions: map[string]FunctionInfo{"loans.quote": serverQuote(), "loans.pay": confirmed}}
	compile := func(config string) *Result {
		m := withFunctions(t, "loans.quote", "loans.pay")
		edit(t, m, pluginFile, func(doc map[string]any) {
			sources, _ := doc["dataSources"].([]any)
			doc["dataSources"] = append(sources, raw(t, `{"id":"01e0c450-6c00-7000-8000-0000000006f0","kind":"function",
				"name":"fnQuote","type":"decimal","mock":"3","config":`+config+`}`))
		})
		edit(t, m, "app.json", func(doc map[string]any) { doc["requiredFeatures"] = "raise" })
		return Compile(m, opts)
	}
	res := compile(`{"function":"loans.quote","params":{"amount":{"$expr":"1.5 + 1.0"}},"select":"total","cache":{"policy":"cacheFirst","ttlSeconds":60}}`)
	onlyRaised(t, res)
	if !slices.ContainsFunc(res.Plugins, func(p *Bundle) bool { return slices.Contains(p.Features, "data.function.v1") }) {
		t.Error("no bundle requires data.function.v1")
	}
	for name, c := range map[string]struct {
		config string
		code   plxerr.Code
		ptr    string
	}{
		"no function":      {`{}`, plxerr.DataSourceConfigInvalid, "/function"},
		"a REST property":  {`{"function":"loans.quote","path":"/a"}`, plxerr.DataSourceConfigInvalid, ""},
		"no grant":         {`{"function":"loans.other"}`, plxerr.FunctionReferenceUnresolved, "/function"},
		"a confirmation":   {`{"function":"loans.pay","params":{"amount":1.5}}`, plxerr.DataSourceConfigInvalid, "/function"},
		"a missing input":  {`{"function":"loans.quote"}`, plxerr.FunctionTypeMismatch, "/params"},
		"an unknown input": {`{"function":"loans.quote","params":{"amount":1.5,"x":1}}`, plxerr.FunctionTypeMismatch, "/params/x"},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			hit := false
			for _, d := range compile(c.config).Diagnostics {
				hit = hit || d.Code == c.code && len(d.Path) >= len(c.ptr) && d.Path[len(d.Path)-len(c.ptr):] == c.ptr
			}
			if !hit {
				t.Errorf("no %v at …/config%s", c.code, c.ptr)
			}
		})
	}
}
