// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import (
	"encoding/json"
	"fmt"
	"maps"
	"slices"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// archiveWords are the words of "Delete archive" with its rows, by language.
var archiveWords = map[string]map[string]string{
	"en": {
		"confirm.archive-delete": "Delete archive", "confirm.name": "Name", "confirm.files": "Files",
		"confirm.state": "State", "confirm.state.in-use": "In use", "confirm.state.empty": "Empty",
	},
	"de": {
		"confirm.archive-delete": "Archiv löschen", "confirm.name": "Name", "confirm.files": "Dateien",
		"confirm.state": "Zustand", "confirm.state.in-use": "In Gebrauch", "confirm.state.empty": "Leer",
	},
}

const confirmationPtr = "/dataSources/0/confirmation"

// withConfirmation lets the plugin's first source ask for "Delete archive" in
// two languages. change may alter the declaration, the words, or the keys.
func withConfirmation(t *testing.T, change func(src, conf map[string]any, words map[string]map[string]string, key func(name string) map[string]any)) *Result {
	t.Helper()
	m := project(t, dataDir)
	words := map[string]map[string]string{}
	for lang, w := range archiveWords {
		words[lang] = maps.Clone(w)
	}
	ids := map[string]string{}
	keys := []any{}
	byName := map[string]map[string]any{}
	for i, name := range slices.Sorted(maps.Keys(archiveWords["en"])) {
		ids[name] = fmt.Sprintf("01a0c450-6c00-7002-8000-0000000c%04x", i+1)
		byName[name] = map[string]any{"id": ids[name], "key": name}
		keys = append(keys, byName[name])
	}
	onSource("0", func(t *testing.T, src, _ map[string]any) {
		conf := map[string]any{
			"content": "/content", "evidence": "/evidence", "challenge": "application", "verify": "application",
			"acts": []any{map[string]any{"act": "archive_delete", "rows": []any{
				map[string]any{"key": "name", "type": "text"},
				map[string]any{"key": "files", "type": "number"},
				map[string]any{"key": "state", "type": "code", "codes": []any{"in_use", "empty"}},
			}}},
		}
		src["confirmation"] = conf
		if change != nil {
			change(src, conf, words, func(name string) map[string]any { return byName[name] })
		}
	})(t, m)
	put := func(file string, doc map[string]any) {
		data, err := json.Marshal(doc)
		if err != nil {
			t.Fatal(err)
		}
		m[file] = &fstest.MapFile{Data: data}
	}
	put("translations/keys.json", map[string]any{"schemaVersion": "1.0.0", "kind": "translationKeys", "id": "01a0c450-6c00-7001-8000-0000000c0000", "keys": keys})
	for i, lang := range []string{"en", "de"} {
		messages := map[string]any{}
		for name, text := range words[lang] {
			messages[ids[name]] = text
		}
		put("translations/"+lang+".json", map[string]any{
			"schemaVersion": "1.0.0", "kind": "translations", "id": fmt.Sprintf("01a0c450-6c00-7001-8000-0000000d%04x", i), "locale": lang, "messages": messages,
		})
	}
	edit(t, m, "app.json", func(app map[string]any) { app["supportedLocales"] = []any{"en", "de"} })
	return compileFS(m)
}

// Verifies: SEC-028.
// The declaration travels with its words in every language, so that the digest
// of the bundle covers them, and the server learns who checks the signature.
func TestConfirmationIsEncoded_SEC_028(t *testing.T) {
	t.Parallel()
	res := withConfirmation(t, nil)
	for _, d := range res.Diagnostics {
		if d.Code != plxerr.RequiredFeaturesRaised && d.Code != plxerr.LiteralTextUntranslated {
			t.Fatalf("diagnostics:\n%s", list(res.Diagnostics))
		}
	}
	if !strings.Contains(list(res.Diagnostics), "data.confirmation.v1") {
		t.Error("a runtime that does not know the confirmation would take the release")
	}
	cfg, strs := sourceConfig(t, readAll(t, res)[1], "tasks")
	conf := valueEntry(cfg, strs, "confirmation")
	if conf == nil {
		t.Fatal("the bundle carries no confirmation")
	}
	act := valueEntry(valueEntry(conf, strs, "acts"), strs, "archive_delete")
	state := valueEntry(valueEntry(act, strs, "rows"), strs, "state")
	if strs(valueEntry(state, strs, "type").S()) != "code" {
		t.Error("the row of a code lost its type")
	}
	for lang, want := range map[string]string{"en": "In use", "de": "In Gebrauch"} {
		if v := valueEntry(valueEntry(valueEntry(state, strs, "codes"), strs, "in_use"), strs, lang); v == nil || strs(v.S()) != want {
			t.Errorf("the word in %s is %v", lang, v)
		}
		if v := valueEntry(valueEntry(act, strs, "title"), strs, lang); v == nil || strs(v.S()) != archiveWords[lang]["confirm.archive-delete"] {
			t.Errorf("the title in %s is %v", lang, v)
		}
	}
	if len(res.GatewaySources) == 0 || res.GatewaySources[0].Confirmation == nil || *res.GatewaySources[0].Confirmation != (GatewayConfirmation{Content: "/content", Evidence: "/evidence", ByApplication: true, OwnChallenge: true}) {
		t.Errorf("the gateway's sources are %+v", res.GatewaySources)
	}
}

// Verifies: SEC-028.
// A release in which the sheet could not say what is confirmed, or nobody could
// check the signature, does not compile.
func TestConfirmationWithoutItsWordsIsAnError_SEC_028(t *testing.T) {
	t.Parallel()
	type edits = func(src, conf map[string]any, words map[string]map[string]string, key func(string) map[string]any)
	act := func(conf map[string]any) map[string]any { return conf["acts"].([]any)[0].(map[string]any) }
	row := func(conf map[string]any, i int) map[string]any { return act(conf)["rows"].([]any)[i].(map[string]any) }
	for name, c := range map[string]struct {
		change edits
		at     string
	}{
		"no title in German": {func(_, _ map[string]any, w map[string]map[string]string, _ func(string) map[string]any) {
			delete(w["de"], "confirm.archive-delete")
		}, "/acts/0/act"},
		"no label in English": {func(_, _ map[string]any, w map[string]map[string]string, _ func(string) map[string]any) {
			delete(w["en"], "confirm.files")
		}, "/acts/0/rows/1/key"},
		"no word for a code": {func(_, _ map[string]any, w map[string]map[string]string, _ func(string) map[string]any) {
			delete(w["de"], "confirm.state.empty")
		}, "/acts/0/rows/2/codes"},
		"an empty label": {func(_, _ map[string]any, w map[string]map[string]string, _ func(string) map[string]any) {
			w["de"]["confirm.name"] = ""
		}, "/acts/0/rows/0/key"},
		"a label of two lines": {func(_, _ map[string]any, w map[string]map[string]string, _ func(string) map[string]any) {
			w["en"]["confirm.name"] = "Name\nAll files"
		}, "/acts/0/rows/0/key"},
		"a label that turns text": {func(_, _ map[string]any, w map[string]map[string]string, _ func(string) map[string]any) {
			w["en"]["confirm.name"] = "Name\u202e"
		}, "/acts/0/rows/0/key"},
		"a label with a value": {func(_, _ map[string]any, w map[string]map[string]string, key func(string) map[string]any) {
			key("confirm.name")["args"] = []any{map[string]any{"name": "x", "type": "string"}}
			w["en"]["confirm.name"] = "Name {x}"
		}, "/acts/0/rows/0/key"},
		"no key": {func(_, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			act(conf)["act"] = "archive_keep"
		}, "/acts/0/act"},
		"a code without any": {func(_, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			delete(row(conf, 2), "codes")
		}, "/acts/0/rows/2/codes"},
		"codes of a text": {func(_, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			row(conf, 0)["codes"] = []any{"a"}
		}, "/acts/0/rows/0/codes"},
		"no such rhythm": {func(_, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			row(conf, 0)["type"], row(conf, 0)["codes"] = "schedule", []any{"hourly"}
		}, "/acts/0/rows/0/codes"},
		"one row twice": {func(_, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			row(conf, 1)["key"] = "name"
		}, "/acts/0/rows/1/key"},
		"one act twice": {func(_, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			conf["acts"] = append(conf["acts"].([]any), act(conf))
		}, "/acts/1/act"},
		"nobody checks it": {func(_, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			delete(conf, "verify")
		}, "/verify"},
		"no place for evidence": {func(_, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			delete(conf, "evidence")
		}, ""},
		"evidence for nobody": {func(_, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			delete(conf, "verify")
			delete(conf, "challenge")
		}, "/evidence"},
		"two forms": {func(src, _ map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			src["transaction"] = map[string]any{"amount": "/amount", "currency": "/currency", "payee": "/payee"}
		}, ""},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			res := withConfirmation(t, c.change)
			wantDiag(t, res, plxerr.ConfirmationInvalid, shopFile, confirmationPtr+c.at)
			if strings.Contains(list(res.Diagnostics), "All files") {
				t.Error("the diagnostic repeats the text")
			}
		})
	}
}

// Verifies: SEC-030, SEC-032.
// The server's challenge needs the gateway; one that the phone computes does
// not, because the server takes no part.
func TestDirectConfirmation_SEC_032(t *testing.T) {
	t.Parallel()
	direct := func(own bool) *Result {
		return withConfirmation(t, func(src, conf map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
			src["route"] = "direct"
			if !own {
				conf["challenge"] = "platform"
			}
		})
	}
	wantDiag(t, direct(false), plxerr.TransactionRequiresGateway, shopFile, "/dataSources/0/route")
	if hasDiag(direct(true).Diagnostics, plxerr.TransactionRequiresGateway, shopFile, "/dataSources/0/route") {
		t.Error("a confirmation without the server needs the gateway")
	}
}

// Verifies: SEC-028.
// Nobody can confirm what is in a file, so an upload would pass the sheet by.
func TestConfirmationUploadsNoFile_SEC_028(t *testing.T) {
	t.Parallel()
	upload := map[string]any{
		"method": "POST", "path": "/files", "input": "Json",
		"transfer": map[string]any{"kind": "upload", "fileParam": "path", "field": "file"},
	}
	res := withConfirmation(t, func(src, _ map[string]any, _ map[string]map[string]string, _ func(string) map[string]any) {
		src["config"].(map[string]any)["operations"].(map[string]any)["attach"] = upload
	})
	wantDiag(t, res, plxerr.DataTransferInvalid, shopFile, "/dataSources/0/config/operations/attach/transfer/kind")
}
