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

// documents are a bank with three plugins. An identifier is written as "@" and
// a number.
var documents = map[string]string{
	"app.json": `{"id": "@500", "key": "bank", "kind": "app", "name": "Bank", "schemaVersion": "1.0.0", "defaultLocale": "en", "supportedLocales": LOCALES,
		"minRuntimeVersion": "0.6.0", "entryRoute": "balance", "plugins": ["wallet", "loans", "vault"], "icon": {"monogram": {"background": "#0B6E4F", "text": "B"}},
		"channels": {"ussd": {"title": "Abay Bank", "userData": "USERDATA", CHANNEL"riskLimits": [{"dataSource": "payments", "operation": "pay", "currency": "ETB", "maxAmount": "500", "maxAmountUnverifiedSim": "50", "perDay": 2}]}},
		"variables": [{"name": "api", "type": "string"}], "userContext": [{"name": "tier", "type": "int?"}],
		"securityProfile": "standard", "sync": {"activation": "atSafePoint", "startup": {"mode": "useCacheThenSync"}}, "theme": "01f0c450-6c00-7000-8000-000000000502",
		"environments": [{"key": "production", "name": "Production", "values": {"api": "https://api.example.com"}}]}`,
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
	// The vault needs what a person can do only after signing in.
	"plugins/vault/plugin.json": `{"id": "@30", "key": "vault", "kind": "plugin", "name": "Vault", "schemaVersion": "1.0.0", "team": "t",
		"icon": {"monogram": {"text": "V", "background": "#101010"}}, "entryPage": "@31", "pages": ["@31"], "channels": {"ussd": {"enabled": true}},
		"capabilities": {"messaging": ["sms"], "networkDomains": ["api.example.com"]},
		"types": [{"name": "Payment", "fields": [{"name": "amount", "type": "string"}, {"name": "currency", "type": "string"}, {"name": "payee", "type": "string"}]},
			{"name": "Receipt", "fields": [{"name": "ref", "type": "string"}]}],
		"dataSources": [{"id": "@32", "name": "payments", "kind": "rest", "type": "Receipt", "mock": {"ref": "x"}, "route": "plux",
			"transaction": {"amount": "/amount", "currency": "/currency", "payee": "/payee"},
			"config": {"baseUrl": "api", "path": "/last", "auth": true, "operations": {"pay": {"method": "POST", "path": "/pay", "input": "Payment", "output": "Receipt"}}}}],
		"smsTemplates": [{"id": "@33", "key": "receipt", "params": [{"id": "@34", "name": "ref", "type": "string", "required": true}], "text": {"$expr": "\"Receipt \" + params.ref"}}]}`,
	"plugins/vault/pages/vault.page.json": `{"id": "@31", "key": "vault", "kind": "page", "pageKind": "screen", "route": "vault", "schemaVersion": "1.0.0", "title": "Vault",
		"state": [{"id": "@319", "name": "said", "type": "string", "default": "nothing"}],
		"root": {"id": "@320", "type": "Column", "children": [
			{"id": "@321", "type": "Text", "props": {"data": {"$expr": "\"Tier \" + string(user.tier ?? 0) + \", \" + page.said"}}},
			{"id": "@322", "type": "FilledButton", "slots": {"child": {"id": "@323", "type": "Text", "props": {"data": "Sign in"}}}, "events": {"onPressed": {"steps": [
				{"id": "prove", "action": "biometricAuth", "input": {"reason": "To open the vault"}, "branches": {"success": "say", "failure": "left"}, "onError": "left"},
				{"id": "say", "action": "setState", "input": {"path": "page.said", "value": "signed in"}},
				{"id": "left", "action": "setState", "input": {"path": "page.said", "value": "not signed in"}}]}}},
			{"id": "@324", "type": "FilledButton", "slots": {"child": {"id": "@325", "type": "Text", "props": {"data": "Pay"}}}, "events": {"onPressed": {"steps": [
				{"id": "pay", "action": "apiCall", "input": {"operation": "payments.pay", "input": {"amount": "5.00", "currency": "ETB", "payee": "Plux"}}, "onSuccess": "say", "onError": "left"},
				{"id": "say", "action": "setState", "input": {"path": "page.said", "value": {"$expr": "\"paid \" + steps.pay.output.ref"}}},
				{"id": "left", "action": "setState", "input": {"path": "page.said", "value": "not paid"}}]}}},
			{"id": "@326", "type": "FilledButton", "slots": {"child": {"id": "@327", "type": "Text", "props": {"data": "Keep"}}}, "events": {"onPressed": {"steps": [
				{"id": "keep", "action": "kvSet", "input": {"key": "last", "value": "kept"}, "onSuccess": "read", "onError": "left"},
				{"id": "read", "action": "kvGet", "input": {"key": "last"}, "onSuccess": "say", "onError": "left"},
				{"id": "say", "action": "setState", "input": {"path": "page.said", "value": {"$expr": "steps.read.output ?? \"gone\""}}},
				{"id": "left", "action": "setState", "input": {"path": "page.said", "value": "not kept"}}]}}},
			{"id": "@328", "type": "FilledButton", "slots": {"child": {"id": "@329", "type": "Text", "props": {"data": "Text me"}}}, "events": {"onPressed": {"steps": [
				{"id": "sms", "action": "sendSms", "input": {"template": "receipt", "params": {"ref": "r-1"}}, "onSuccess": "say", "onError": "left"},
				{"id": "say", "action": "setState", "input": {"path": "page.said", "value": "sent"}},
				{"id": "left", "action": "setState", "input": {"path": "page.said", "value": "not sent"}}]}}}
		]}}`,
}

var identifier = regexp.MustCompile(`"@(\d+)"`)

// fixture says how a release of the bank differs from the plain one.
type fixture struct {
	sequence int64
	// locales is a JSON list; the default is English only.
	locales string
	// balance is the text of the first page.
	balance string
	// channel are more settings of the app on the channel, each followed by a
	// comma.
	channel string
	// userData is where the app keeps what it stores of people; the default is
	// Plux.
	userData string
	// words gives the app the words of a page with a secret, and a payment that
	// is confirmed in the general form.
	words bool
}

func (f fixture) release(t testing.TB) *textrt.Release {
	t.Helper()
	if f.locales == "" {
		f.locales = `["en"]`
	}
	if f.balance == "" {
		f.balance = "Birr 100"
	}
	if f.userData == "" {
		f.userData = textrt.UserDataPlux
	}
	theme, err := os.ReadFile(filepath.Join("..", "..", "..", "..", "schema", "testdata", "documents", "state", "theme.json"))
	if err != nil {
		t.Fatal(err)
	}
	fill := strings.NewReplacer("LOCALES", f.locales, "BALANCE", f.balance, "CHANNEL", f.channel, "USERDATA", f.userData)
	project := fstest.MapFS{"theme.json": {Data: theme}}
	for name, text := range documents {
		project[name] = &fstest.MapFile{Data: []byte(identifier.ReplaceAllStringFunc(fill.Replace(text), func(m string) string {
			n := strings.Trim(m, `"@`)
			return `"01f0c450-6c00-7000-8000-` + strings.Repeat("0", 12-len(n)) + n + `"`
		}))}
	}
	if f.words {
		withWords(t, project)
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
