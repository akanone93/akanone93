// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// documents are a bank with two plugins. An identifier is written as "@" and
// a number.
var documents = map[string]string{
	"app.json": `{"id": "@500", "key": "bank", "kind": "app", "name": "Bank", "schemaVersion": "1.0.0", "defaultLocale": "en", "supportedLocales": LOCALES,
		"minRuntimeVersion": "0.6.0", "entryRoute": "balance", "plugins": ["wallet", "loans"], "icon": {"monogram": {"background": "#0B6E4F", "text": "B"}},
		"channels": {"ussd": {"title": "Abay Bank"}},
		"securityProfile": "standard", "sync": {"activation": "atSafePoint", "startup": {"mode": "useCacheThenSync"}}, "theme": "01f0c450-6c00-7000-8000-000000000502",
		"environments": [{"key": "production", "name": "Production"}]}`,
	"plugins/wallet/plugin.json": `{"id": "@10", "key": "wallet", "kind": "plugin", "name": "Wallet", "schemaVersion": "1.0.0", "team": "t",
		"icon": {"monogram": {"text": "W", "background": "#101010"}}, "entryPage": "@11", "pages": ["@11", "@12"], "channels": {"ussd": {"enabled": true, "label": "My money"}}}`,
	"plugins/wallet/pages/balance.page.json": `{"id": "@11", "key": "balance", "kind": "page", "pageKind": "screen", "route": "balance", "schemaVersion": "1.0.0", "title": "Balance",
		"root": {"id": "@110", "type": "Column", "children": [{"id": "@111", "type": "Text", "props": {"data": "BALANCE"}},
			{"id": "@112", "type": "FilledButton", "slots": {"child": {"id": "@113", "type": "Text", "props": {"data": "Send"}}},
				"events": {"onPressed": {"steps": [{"id": "go", "action": "navigate", "input": {"route": "send"}}]}}}]}}`,
	"plugins/wallet/pages/send.page.json": `{"id": "@12", "key": "send", "kind": "page", "pageKind": "screen", "route": "send", "schemaVersion": "1.0.0", "title": "Send",
		"state": [{"id": "@119", "name": "sent", "type": "int", "default": 0}],
		"forms": [{"id": "@122", "name": "pay", "fields": [{"name": "amount", "type": "string", "initial": ""}]}],
		"root": {"id": "@123", "type": "FormScope", "props": {"form": "pay"}, "slots": {"child": {"id": "@124", "type": "Column", "children": [
			{"id": "@125", "type": "Text", "props": {"data": {"$expr": "\"Sent \" + string(page.sent) + \" times\""}}},
			{"id": "@126", "type": "TextFormField", "props": {"value": {"$expr": "page.pay.values.amount"}, "decoration": {"labelText": "Amount"}},
				"events": {"onChanged": {"steps": [{"id": "w", "action": "setState", "input": {"path": "page.pay.values.amount", "value": {"$expr": "event"}}}]}}},
			{"id": "@128", "type": "FilledButton", "slots": {"child": {"id": "@129", "type": "Text", "props": {"data": "Pay"}}}, "events": {"onPressed": {"steps": [
				{"id": "count", "action": "setState", "input": {"path": "page.sent", "value": {"$expr": "page.sent + 1"}}}]}}}
		]}}}}`,
	"plugins/loans/plugin.json": `{"id": "@20", "key": "loans", "kind": "plugin", "name": "Loans", "schemaVersion": "1.0.0", "team": "t",
		"icon": {"monogram": {"text": "L", "background": "#101010"}}, "entryPage": "@21", "pages": ["@21"], "channels": {"ussd": {"enabled": true}}}`,
	"plugins/loans/pages/loans.page.json": `{"id": "@21", "key": "loans", "kind": "page", "pageKind": "screen", "route": "loans", "schemaVersion": "1.0.0", "title": "Loans",
		"root": {"id": "@210", "type": "Text", "props": {"data": "No loans"}}}`,
}

var identifier = regexp.MustCompile(`"@(\d+)"`)

// fixture says how a release of the bank differs from the plain one.
type fixture struct {
	sequence int64
	// locales is a JSON list; the default is English only.
	locales string
	// balance is the text of the first page.
	balance string
}

func (f fixture) release(t testing.TB) *textrt.Release {
	t.Helper()
	if f.locales == "" {
		f.locales = `["en"]`
	}
	if f.balance == "" {
		f.balance = "Birr 100"
	}
	theme, err := os.ReadFile(filepath.Join("..", "..", "..", "..", "schema", "testdata", "documents", "state", "theme.json"))
	if err != nil {
		t.Fatal(err)
	}
	fill := strings.NewReplacer("LOCALES", f.locales, "BALANCE", f.balance)
	project := fstest.MapFS{"theme.json": {Data: theme}}
	for name, text := range documents {
		project[name] = &fstest.MapFile{Data: []byte(identifier.ReplaceAllStringFunc(fill.Replace(text), func(m string) string {
			n := strings.Trim(m, `"@`)
			return `"01f0c450-6c00-7000-8000-` + strings.Repeat("0", 12-len(n)) + n + `"`
		}))}
	}
	res := compiler.Compile(project, compiler.DefaultOptions())
	if res.App == nil {
		for _, d := range res.Diagnostics {
			if text := d.String(); strings.Contains(text, ": error ") {
				t.Log(text)
			}
		}
		t.Fatal("the bank does not compile")
	}
	src := textrt.Source{App: textrt.Bundle{Hash: res.App.Hash, Data: res.App.Data}, Sequence: f.sequence, Environment: "production"}
	for _, b := range res.Plugins {
		src.Plugins = append(src.Plugins, textrt.Bundle{Key: b.Key, Hash: b.Hash, Data: b.Data})
	}
	rel, err := textrt.Open(src, textrt.Options{Limits: limits.Defaults(), Features: func(string) bool { return true }})
	if err != nil {
		t.Fatal(err)
	}
	return rel
}
