// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// sealedShop makes the first source of the shop a sealed one with one
// operation, then applies f to it.
func sealedShop(t *testing.T, least string, f func(source, config, operation map[string]any)) *Result {
	t.Helper()
	m := project(t, dataDir)
	edit(t, m, "app.json", func(doc map[string]any) {
		doc["requiredFeatures"] = "raise"
		if least != "" {
			doc["security"] = map[string]any{"settings": map[string]any{"minimumTransport": least}}
		}
	})
	edit(t, m, shopFile, func(doc map[string]any) {
		s := doc["dataSources"].([]any)[0].(map[string]any)
		c := s["config"].(map[string]any)
		s["transport"] = "sealed"
		c["call"] = "shop.List"
		for _, name := range []string{"path", "method", "headers", "params", "pagination"} {
			delete(c, name)
		}
		op := map[string]any{"call": "shop.Add"}
		c["operations"] = map[string]any{"add": op}
		f(s, c, op)
	})
	return compileFS(m)
}

// Verifies: SEC-033.
func TestTransportRules(t *testing.T) {
	t.Parallel()
	const source = "/dataSources/0"
	const operation = source + "/config/operations/add"
	for name, tc := range map[string]struct {
		least string
		edit  func(s, c, op map[string]any)
		code  plxerr.Code
		ptr   string
	}{
		"a path":               {"", func(_, c, _ map[string]any) { c["path"] = "/items" }, plxerr.DataSourceConfigInvalid, source + "/config/path"},
		"a method":             {"", func(_, c, _ map[string]any) { c["method"] = "POST" }, plxerr.DataSourceConfigInvalid, source + "/config/method"},
		"headers":              {"", func(_, c, _ map[string]any) { c["headers"] = map[string]any{"x-a": "b"} }, plxerr.DataSourceConfigInvalid, source + "/config/headers"},
		"an outbox operation":  {"", func(_, _, op map[string]any) { op["offlineCapable"] = true }, plxerr.DataSourceConfigInvalid, operation + "/offlineCapable"},
		"a direct route":       {"", func(s, _, _ map[string]any) { s["route"] = "direct" }, plxerr.DataSourceConfigInvalid, source + "/config"},
		"a wrong call name":    {"", func(_, c, _ map[string]any) { c["call"] = "a b" }, plxerr.DataSourceConfigInvalid, source + "/config/call"},
		"no call name":         {"", func(_, c, _ map[string]any) { delete(c, "call"); delete(c, "operations") }, plxerr.DataSourceConfigInvalid, source + "/config/call"},
		"an operation's path":  {"", func(_, _, op map[string]any) { op["path"] = "/x" }, plxerr.DataSourceConfigInvalid, operation + "/path"},
		"an unnamed operation": {"", func(_, _, op map[string]any) { delete(op, "call") }, plxerr.DataSourceConfigInvalid, operation + "/call"},
		"an unknown transport": {"", func(_, _, op map[string]any) { op["transport"] = "open" }, plxerr.DataSourceConfigInvalid, operation + "/transport"},
		"a weaker operation":   {"sealed", func(_, _, op map[string]any) { op["transport"] = "direct" }, plxerr.TransportTooWeak, operation + "/transport"},
		"a weaker source": {"direct", func(s, c, _ map[string]any) {
			delete(s, "transport")
			delete(c, "operations")
			delete(c, "call")
			c["path"] = "/x"
		}, plxerr.TransportTooWeak, source + "/transport"},
		"a call name of a mapped source": {"", func(s, c, _ map[string]any) {
			delete(s, "transport")
			delete(c, "operations")
			c["path"] = "/x"
		}, plxerr.DataSourceConfigInvalid, source + "/config/call"},
		"a confirmation the server checks": {"", func(s, _, _ map[string]any) {
			s["confirmation"] = map[string]any{"content": "/c", "acts": []any{map[string]any{"act": "add", "rows": []any{map[string]any{"key": "name", "type": "text"}}}}}
		}, plxerr.DataSourceConfigInvalid, source + "/config"},
		"a transaction": {"", func(s, _, _ map[string]any) {
			s["transaction"] = map[string]any{"amount": "/a", "currency": "/b", "payee": "/c"}
		}, plxerr.DataSourceConfigInvalid, source + "/config"},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			wantDiag(t, sealedShop(t, tc.least, tc.edit), tc.code, shopFile, tc.ptr)
		})
	}
	t.Run("a sealed source raises the runtime", func(t *testing.T) {
		t.Parallel()
		res := sealedShop(t, "sealed", func(_, _, _ map[string]any) {})
		for _, d := range res.Diagnostics {
			if d.File == shopFile && (d.Code == plxerr.DataSourceConfigInvalid || d.Code == plxerr.RuntimeTooOld) {
				t.Errorf("unexpected %v", d)
			}
		}
	})
}
