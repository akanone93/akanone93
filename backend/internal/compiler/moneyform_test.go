// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: DAT-005.
// A source with a server may count money in minor units, which needs a
// runtime that knows it; one without a server or with a signed transaction
// may not.
func TestMoneyForm_DAT_005(t *testing.T) {
	t.Parallel()
	const ptr = "/dataSources/0/money"
	build := func(t *testing.T, f func(source map[string]any)) *Result {
		t.Helper()
		m := project(t, dataDir)
		edit(t, m, "app.json", func(doc map[string]any) { doc["requiredFeatures"] = "raise" })
		edit(t, m, shopFile, func(doc map[string]any) {
			s := doc["dataSources"].([]any)[0].(map[string]any)
			s["money"] = "minorUnits"
			f(s)
		})
		return compileFS(m)
	}
	has := func(r *Result) bool {
		for _, d := range r.Diagnostics {
			if d.Code == plxerr.DataSourceConfigInvalid && d.Path == ptr {
				return true
			}
		}
		return false
	}
	if r := build(t, func(map[string]any) {}); has(r) {
		t.Errorf("a rest source was refused: %v", r.Diagnostics)
	}
	for name, f := range map[string]func(s map[string]any){
		"static": func(s map[string]any) { s["kind"], s["config"] = "static", map[string]any{"value": []any{}} },
		"transaction": func(s map[string]any) {
			s["transaction"] = map[string]any{"amount": "/a", "currency": "/b", "payee": "/c"}
		},
	} {
		if r := build(t, f); !has(r) {
			t.Errorf("%s: not refused at %s: %v", name, ptr, r.Diagnostics)
		}
	}
}
