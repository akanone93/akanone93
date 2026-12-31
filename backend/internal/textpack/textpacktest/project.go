// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Package textpacktest is a small app whose secrets the institution's own
// gateway takes, for the tests of its words (ADR-0146).
package textpacktest

import (
	"encoding/json"
	"fmt"
	"maps"
	"os"
	"path/filepath"
	"regexp"
	"runtime"
	"slices"
	"strings"
	"testing"
	"testing/fstest"
)

// Words are the texts of the app by language and key.
func Words() map[string]map[string]string {
	return map[string]map[string]string{
		"en": {
			"confirm-text.secrets": "code, pin", "confirm-text.asks": "enter", "confirm-text.negations": "never",
			"confirm-text.ask.view": "Enter code to see this page", "confirm-text.more": "1 Next",
			"confirm-text.act.archive-delete": "Delete archive", "confirm-text.ask.archive-delete": "Enter code. 0 Back",
			"confirm-text.row.name": "{v}.", "confirm-text.row.state": "It is {v}.",
			"confirm.archive-delete": "Delete archive", "confirm.name": "Name", "confirm.state": "State", "confirm.state.in-use": "in use", "confirm.state.empty": "empty",
			"menu.title": "Archives",
		},
		"de": {
			"confirm-text.secrets": "Code", "confirm-text.asks": "eingeben", "confirm-text.negations": "nie",
			"confirm-text.ask.view": "Code eingeben, um die Seite zu sehen", "confirm-text.more": "1 Weiter",
			"confirm-text.act.archive-delete": "Archiv löschen", "confirm-text.ask.archive-delete": "Code eingeben. 0 Zurück",
			"confirm-text.row.name": "{v}.", "confirm-text.row.state": "Es ist {v}.",
			"confirm.archive-delete": "Archiv löschen", "confirm.name": "Name", "confirm.state": "Zustand", "confirm.state.in-use": "in Gebrauch", "confirm.state.empty": "leer",
			"menu.title": "Archive",
		},
	}
}

var documents = map[string]string{
	"app.json": `{"id": "@500", "key": "archive", "kind": "app", "name": "Archive", "schemaVersion": "1.0.0", "defaultLocale": "en", "supportedLocales": ["en", "de"],
		"minRuntimeVersion": "0.6.0", "entryRoute": "archives", "plugins": ["archives"], "icon": {"monogram": {"background": "#0B6E4F", "text": "A"}},
		"channels": {"ussd": {"title": "Archive", "riskLimits": [{"dataSource": "archives", "operation": "delete", "currency": "ETB", "maxAmount": "0", "perDay": 3}]}},
		"variables": [{"name": "api", "type": "string"}], "securityProfile": "standard",
		"sync": {"activation": "atSafePoint", "startup": {"mode": "useCacheThenSync"}}, "theme": "THEME",
		"environments": [{"key": "production", "name": "Production", "values": {"api": "https://api.example.com"}}]}`,
	"plugins/archives/plugin.json": `{"id": "@10", "key": "archives", "kind": "plugin", "name": "Archives", "schemaVersion": "1.0.0", "team": "t",
		"icon": {"monogram": {"text": "A", "background": "#101010"}}, "entryPage": "@11", "pages": ["@11"], "channels": {"ussd": {"enabled": true}},
		"capabilities": {"networkDomains": ["api.example.com"]},
		"types": [{"name": "Deletion", "fields": [{"name": "content", "type": "string"}]}, {"name": "Receipt", "fields": [{"name": "ref", "type": "string"}]}],
		"dataSources": [{"id": "@12", "name": "archives", "kind": "rest", "type": "Receipt", "mock": {"ref": "x"}, "route": "plux",
			"confirmation": {"content": "/content", "acts": [{"act": "archive_delete", "rows": [{"key": "name", "type": "text"}, {"key": "state", "type": "code", "codes": ["in_use", "empty"]}]}]},
			"config": {"baseUrl": "api", "path": "/last", "operations": {"delete": {"method": "POST", "path": "/deletions", "input": "Deletion", "output": "Receipt"}}}}]}`,
	"plugins/archives/pages/archives.page.json": `{"id": "@11", "key": "archives", "kind": "page", "pageKind": "screen", "route": "archives", "schemaVersion": "1.0.0", "title": "Archives",
		"root": {"id": "@110", "type": "Text", "props": {"data": "Archives"}}}`,
}

var identifier = regexp.MustCompile(`"@(\d+)"`)

func id(n string) string { return "01f0c450-6c00-7000-8000-" + strings.Repeat("0", 12-len(n)) + n }

// Project is the app with these words. The keys are those of English; one whose
// text has the placeholder {v} takes it as an argument.
func Project(t testing.TB, words map[string]map[string]string) fstest.MapFS {
	t.Helper()
	_, here, _, _ := runtime.Caller(0)
	theme, err := os.ReadFile(filepath.Join(filepath.Dir(here), "..", "..", "..", "..", "schema", "testdata", "documents", "state", "theme.json"))
	if err != nil {
		t.Fatal(err)
	}
	out := fstest.MapFS{"theme.json": {Data: theme}}
	fill := strings.NewReplacer("THEME", id("502"))
	for name, text := range documents {
		out[name] = &fstest.MapFile{Data: []byte(identifier.ReplaceAllStringFunc(fill.Replace(text), func(m string) string { return `"` + id(strings.Trim(m, `"@`)) + `"` }))}
	}
	put := func(file string, doc map[string]any) {
		data, err := json.Marshal(doc)
		if err != nil {
			t.Fatal(err)
		}
		out[file] = &fstest.MapFile{Data: data}
	}
	ids, keys := map[string]string{}, []any{}
	for i, name := range slices.Sorted(maps.Keys(words["en"])) {
		ids[name] = id(fmt.Sprint(9000 + i))
		key := map[string]any{"id": ids[name], "key": name}
		if strings.Contains(words["en"][name], "{v}") {
			key["args"] = []any{map[string]any{"name": "v", "type": "string"}}
		}
		keys = append(keys, key)
	}
	put("translations/keys.json", map[string]any{"schemaVersion": "1.0.0", "kind": "translationKeys", "id": id("8000"), "keys": keys})
	for i, tag := range []string{"en", "de"} {
		messages := map[string]any{}
		for name, text := range words[tag] {
			messages[ids[name]] = text
		}
		put("translations/"+tag+".json", map[string]any{"schemaVersion": "1.0.0", "kind": "translations", "id": id(fmt.Sprint(8001 + i)), "locale": tag, "messages": messages})
	}
	return out
}
