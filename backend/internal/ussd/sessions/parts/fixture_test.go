// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package parts_test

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

// documents are a bank with one plugin that may send SMS. An identifier is
// written as "@" and a number.
var documents = map[string]string{
	"app.json": `{"id": "@500", "key": "bank", "kind": "app", "name": "Bank", "schemaVersion": "1.0.0", "defaultLocale": "en", "supportedLocales": ["en"],
		"minRuntimeVersion": "0.6.0", "entryRoute": "vault", "plugins": ["vault"], "icon": {"monogram": {"background": "#0B6E4F", "text": "B"}},
		"channels": {"ussd": {"title": "Abay Bank", USERDATA "riskLimits": []}},
		"securityProfile": "standard", "sync": {"activation": "atSafePoint", "startup": {"mode": "useCacheThenSync"}}, "theme": "01f0c450-6c00-7000-8000-000000000502",
		"environments": [{"key": "production", "name": "Production", "values": {}}]}`,
	"plugins/vault/plugin.json": `{"id": "@30", "key": "vault", "kind": "plugin", "name": "Vault", "schemaVersion": "1.0.0", "team": "t",
		"icon": {"monogram": {"text": "V", "background": "#101010"}}, "entryPage": "@31", "pages": ["@31"], "channels": {"ussd": {"enabled": true}},
		"capabilities": {"messaging": ["sms"]},
		"smsTemplates": [{"id": "@33", "key": "receipt", "params": [], "text": "Receipt"}]}`,
	"plugins/vault/pages/vault.page.json": `{"id": "@31", "key": "vault", "kind": "page", "pageKind": "screen", "route": "vault", "schemaVersion": "1.0.0", "title": "Vault",
		"root": {"id": "@320", "type": "Column", "children": [
			{"id": "@328", "type": "FilledButton", "slots": {"child": {"id": "@329", "type": "Text", "props": {"data": "Text me"}}}, "events": {"onPressed": {"steps": [
				{"id": "sms", "action": "sendSms", "input": {"template": "receipt"}}]}}}
		]}}`,
}

var identifier = regexp.MustCompile(`"@(\d+)"`)

// releaseOf compiles the bank that keeps user data with userData.
func releaseOf(t testing.TB, userData string) *textrt.Release {
	t.Helper()
	theme, err := os.ReadFile(filepath.Join("..", "..", "..", "..", "..", "schema", "testdata", "documents", "state", "theme.json"))
	if err != nil {
		t.Fatal(err)
	}
	if userData != "" {
		userData = `"userData": "` + userData + `",`
	}
	project := fstest.MapFS{"theme.json": {Data: theme}}
	for name, text := range documents {
		project[name] = &fstest.MapFile{Data: []byte(identifier.ReplaceAllStringFunc(strings.ReplaceAll(text, "USERDATA", userData), func(m string) string {
			n := strings.Trim(m, `"@`)
			return `"01f0c450-6c00-7000-8000-` + strings.Repeat("0", 12-len(n)) + n + `"`
		}))}
	}
	res := compiler.Compile(project, compiler.DefaultOptions())
	if res.App == nil {
		for _, d := range res.Diagnostics {
			t.Log(d.String())
		}
		t.Fatal("the bank does not compile")
	}
	src := textrt.Source{App: textrt.Bundle{Hash: res.App.Hash, Data: res.App.Data}, Sequence: 1, Environment: "production"}
	for _, b := range res.Plugins {
		src.Plugins = append(src.Plugins, textrt.Bundle{Key: b.Key, Hash: b.Hash, Data: b.Data})
	}
	rel, err := textrt.Open(src, textrt.Options{Limits: limits.Defaults(), Features: func(string) bool { return true }})
	if err != nil {
		t.Fatal(err)
	}
	return rel
}
