// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrun_test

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

const testApp = "01f0c450-6c00-7000-8000-000000000501"

// documents are a bank with two plugins on USSD and one that is not. An
// identifier is written as "@" and a number.
var documents = map[string]string{
	"app.json": `{"id": "` + testApp + `", "key": "bank", "kind": "app", "name": "Bank", "schemaVersion": "1.0.0", "defaultLocale": "en", "supportedLocales": LOCALES,
		"minRuntimeVersion": "0.6.0", "entryRoute": "balance", "plugins": ["wallet", "loans", "maps"], "icon": {"monogram": {"background": "#0B6E4F", "text": "B"}},
		"channels": {"ussd": {"title": "Abay Bank", "consent": CONSENT, "appLink": "https://bank.example/app"}},
		"securityProfile": "standard", "sync": {"activation": "atSafePoint", "startup": {"mode": "useCacheThenSync"}}, "theme": "01f0c450-6c00-7000-8000-000000000502",
		"environments": [{"key": "production", "name": "Production"}]}`,
	"plugins/wallet/plugin.json": `{"id": "@10", "key": "wallet", "kind": "plugin", "name": "Wallet", "schemaVersion": "1.0.0", "team": "t",
		"icon": {"monogram": {"text": "W", "background": "#101010"}}, "entryPage": "@11", "pages": ["@11", "@12", "@13", "@14"], "channels": {"ussd": {"enabled": true, "label": "My money"}}}`,
	"plugins/wallet/pages/balance.page.json": `{"id": "@11", "key": "balance", "kind": "page", "pageKind": "screen", "route": "balance", "schemaVersion": "1.0.0", "title": "Balance",
		"root": {"id": "@110", "type": "Column", "children": [{"id": "@111", "type": "Text", "props": {"data": "FIRST"}}, LINKS]}}`,
	"plugins/wallet/pages/send.page.json": `{"id": "@12", "key": "send", "kind": "page", "pageKind": "screen", "route": "send", "schemaVersion": "1.0.0", "title": "Send",
		"params": [{"id": "@120", "name": "to", "type": "string", "default": "nobody", "mock": "x"}, {"id": "@121", "name": "code", "type": "string", "default": "", "sensitive": true, "mock": "x"}],
		"forms": [{"id": "@122", "name": "pay", "fields": [{"name": "amount", "type": "string", "initial": ""}, {"name": "word", "type": "string", "initial": "", "sensitive": true}]}],
		"root": {"id": "@123", "type": "FormScope", "props": {"form": "pay"}, "slots": {"child": {"id": "@124", "type": "Column", "children": [
			{"id": "@125", "type": "Text", "props": {"data": {"$expr": "\"To \" + params.to"}}},
			{"id": "@126", "type": "TextFormField", "props": {"value": {"$expr": "page.pay.values.amount"}, "decoration": {"labelText": "Amount"}},
				"events": {"onChanged": {"steps": [{"id": "w", "action": "setState", "input": {"path": "page.pay.values.amount", "value": {"$expr": "event"}}}]}}},
			{"id": "@127", "type": "TextFormField", "props": {"value": {"$expr": "page.pay.values.word"}, "obscureText": true, "decoration": {"labelText": "Word"}},
				"events": {"onChanged": {"steps": [{"id": "w", "action": "setState", "input": {"path": "page.pay.values.word", "value": {"$expr": "event"}}}]}}},
			{"id": "@128", "type": "FilledButton", "slots": {"child": {"id": "@129", "type": "Text", "props": {"data": "Pay"}}}, "events": {"onPressed": {"steps": [
				{"id": "note", "action": "trackEvent", "input": {"name": "paid", "props": {"to": {"$expr": "params.to"}}}, "next": "sure"},
				{"id": "sure", "action": "biometricAuth", "input": {"reason": "Sure?"}, "branches": {"success": "said"}},
				{"id": "said", "action": "showSnackbar", "input": {"message": "It was sent"}}]}}}
		]}}}}`,
	"plugins/wallet/pages/cards.page.json": `{"id": "@13", "key": "cards", "kind": "page", "pageKind": "screen", "route": "cards", "schemaVersion": "1.0.0", "title": "Cards",
		"channels": {"ussd": {"exclude": true}}, "root": {"id": "@130", "type": "Text", "props": {"data": "CARDS"}}}`,
	"plugins/wallet/pages/vault.page.json": `{"id": "@14", "key": "vault", "kind": "page", "pageKind": "screen", "route": "vault", "schemaVersion": "1.0.0", "title": "Vault",
		"routeOptions": {"guards": [{"$graph": "@15"}]}, "root": {"id": "@140", "type": "Text", "props": {"data": "VAULT"}}}`,
	"plugins/wallet/actions/refuse.graph.json": `{"id": "@15", "key": "refuse", "kind": "actionGraph", "schemaVersion": "1.0.0", "output": "GuardResult",
		"steps": [{"id": "a", "action": "stop", "input": {"result": {"decision": "fallback"}}}]}`,
	"plugins/loans/plugin.json": `{"id": "@20", "key": "loans", "kind": "plugin", "name": "Loans", "schemaVersion": "1.0.0", "team": "t",
		"icon": {"monogram": {"text": "L", "background": "#101010"}}, "entryPage": "@21", "pages": ["@21"], "channels": {"ussd": {"enabled": true}}}`,
	"plugins/loans/pages/loans.page.json": `{"id": "@21", "key": "loans", "kind": "page", "pageKind": "screen", "route": "loans", "schemaVersion": "1.0.0", "title": "Loans",
		"root": {"id": "@210", "type": "Variant", "experiment": "offer", "control": {"id": "@211", "type": "Text", "props": {"data": "Plain offer"}},
			"variants": {"bold": {"id": "@212", "type": "Text", "props": {"data": "Bold offer"}}}}}`,
	"plugins/maps/plugin.json": `{"id": "@30", "key": "maps", "kind": "plugin", "name": "Maps", "schemaVersion": "1.0.0", "team": "t",
		"icon": {"monogram": {"text": "M", "background": "#101010"}}, "entryPage": "@31", "pages": ["@31"]}`,
	"plugins/maps/pages/maps.page.json": `{"id": "@31", "key": "maps", "kind": "page", "pageKind": "screen", "route": "maps", "schemaVersion": "1.0.0", "title": "Maps",
		"root": {"id": "@310", "type": "Text", "props": {"data": "MAPS"}}}`,
	"experiments/offer.experiment.json": `{"id": "@40", "key": "offer", "kind": "experiment", "schemaVersion": "1.0.0", "scope": "subtree", "salt": "offer-1",
		"primaryMetric": {"direction": "increase", "event": "purchase", "kind": "proportion"},
		"variants": [{"name": "control", "control": true, "weight": 50}, {"name": "bold", "weight": 50}]}`,
}

var identifier = regexp.MustCompile(`"@(\d+)"`)

// fixture says how a release of the bank differs from the plain one.
type fixture struct {
	sequence int64
	// locales is a JSON list; the default is English only.
	locales string
	consent bool
	// balance is the text of the first page.
	balance string
}

func link(id, label, route string) string {
	return `{"id": "@` + id + `0", "type": "FilledButton", "slots": {"child": {"id": "@` + id + `1", "type": "Text", "props": {"data": "` + label + `"}}},
		"events": {"onPressed": {"steps": [{"id": "go", "action": "navigate", "input": {"route": "` + route + `"}}]}}}`
}

func (f fixture) release(t testing.TB) *textrt.Release {
	t.Helper()
	consent, locales, balance := "false", `["en"]`, "Birr 100"
	if f.consent {
		consent = "true"
	}
	if f.locales != "" {
		locales = f.locales
	}
	if f.balance != "" {
		balance = f.balance
	}
	links := []string{link("112", "Send", "send"), link("113", "Cards", "cards"), link("114", "Vault", "vault")}
	fill := strings.NewReplacer("LOCALES", locales, "CONSENT", consent, "FIRST", balance, "LINKS", strings.Join(links, ", "))
	theme, err := os.ReadFile(filepath.Join("..", "..", "..", "schema", "testdata", "documents", "state", "theme.json"))
	if err != nil {
		t.Fatal(err)
	}
	project := fstest.MapFS{"theme.json": {Data: theme}}
	for name, text := range documents {
		text = identifier.ReplaceAllStringFunc(fill.Replace(text), func(m string) string {
			n := strings.Trim(m, `"@`)
			return `"01f0c450-6c00-7000-8000-` + strings.Repeat("0", 12-len(n)) + n + `"`
		})
		project[name] = &fstest.MapFile{Data: []byte(text)}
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
