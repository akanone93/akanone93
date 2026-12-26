// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops_test

import (
	"encoding/json"
	"fmt"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

// guardedShop holds a value a model must not see in every place a document
// has for one. Each such value contains the word HIDDEN.
func guardedShop(t *testing.T) *fixture {
	t.Helper()
	return build(t, map[string][]byte{
		appFile: []byte(`{"kind":"app","id":"` + id("1") + `","key":"app","securityProfile":"HIDDEN","security":{"settings":{"a":"HIDDEN"}},
			"environments":[{"key":"prod","values":{"apiKey":"HIDDEN"}}],"telemetry":{"a":"HIDDEN"},"push":{"a":"HIDDEN"},"nativeCatalogue":"` + id("9") + `","x-note":"HIDDEN",
			"types":[{"name":"Card","fields":[{"name":"number","type":"string","sensitive":true}]},{"name":"Wallet","fields":[{"name":"cards","type":"list<Card>"}]}]}`),
		shopFile: []byte(`{"kind":"plugin","id":"` + id("2") + `","key":"shop","pages":["` + id("3") + `"],"state":[
			{"id":"` + id("21") + `","name":"pin","type":"string","default":"HIDDEN","sensitive":true},
			{"id":"` + id("22") + `","name":"card","type":"Card?","default":{"number":"HIDDEN"}},
			{"id":"` + id("23") + `","name":"cart","type":"int","default":7}]}`),
		homeFile: []byte(`{"kind":"page","id":"` + id("3") + `","key":"home",
			"params":[{"name":"token","type":"string","default":"HIDDEN","mock":"HIDDEN","sensitive":true}],
			"dataSources":[{"id":"` + id("33") + `","name":"wallets","kind":"rest","type":"list<Wallet>","mock":[{"cards":[{"number":"HIDDEN"}]}]}],
			"forms":[{"id":"` + id("34") + `","name":"login","fields":[{"name":"password","type":"string","initial":"HIDDEN","sensitive":true}]}],
			"a11yWaivers":[{"reason":"HIDDEN"}],
			"root":{"id":"` + id("a0") + `","type":"Column","x-owner":"HIDDEN","children":[
				{"id":"` + id("a1") + `","type":"Text","x-owner":"HIDDEN","props":{"data":"one","x-raw":"seen"}},
				{"id":"` + id("a2") + `","type":"Variant","experiment":"HIDDEN","control":{"id":"` + id("a3") + `","type":"Text","props":{"data":"HIDDEN"}}}]}}`),
	})
}

// Verifies: AI-040.
func TestAModelDoesNotSeeWithheldValues_AI_040(t *testing.T) {
	f := guardedShop(t)
	for _, path := range f.base.Paths() {
		d := f.base.Document(path)
		shown, err := jcs.Marshal(f.aliases.Show(d.Place.Kind, d.Tree))
		if err != nil {
			t.Fatal(err)
		}
		if strings.Contains(string(shown), "HIDDEN") {
			t.Errorf("%s shows a withheld value: %s", path, shown)
		}
		if whole, _ := jcs.Marshal(d.Tree); !strings.Contains(string(whole), "HIDDEN") {
			t.Errorf("%s: showing a document changed it", path)
		}
	}
}

// Verifies: AI-005, AI-040.
//
// An edit that says an entity again does not lose what the model could not
// see.
func TestWithheldValuesSurviveAnEdit_AI_005(t *testing.T) {
	f := guardedShop(t)
	page := f.aliases.Show("page", f.base.Document(homeFile).Tree)
	entry := func(list string) string {
		items, _ := page[list].([]any)
		data, err := jcs.Marshal(items[0])
		if err != nil {
			t.Fatal(err)
		}
		return string(data)
	}
	root, err := jcs.Marshal(page["root"])
	if err != nil {
		t.Fatal(err)
	}
	f.must(t, f.on(`[
		{"op":"replaceNode","target":"<a0>","node":{"type":"Card","slots":{"child":`+string(root)+`}}},
		{"op":"upsertEntry","target":"<3>","list":"params","entry":`+entry("params")+`},
		{"op":"upsertEntry","target":"<3>","list":"dataSources","entry":`+entry("dataSources")+`},
		{"op":"upsertEntry","target":"<3>","list":"forms","entry":`+entry("forms")+`},
		{"op":"upsertEntry","target":"<2>","list":"state","entry":{"name":"pin","type":"string","sensitive":true}},
		{"op":"upsertEntry","target":"<2>","list":"state","entry":{"name":"card","type":"Card?"}}]`))
	for _, path := range []string{homeFile, shopFile} {
		before, _ := jcs.Marshal(f.base.Document(path).Tree)
		after, _ := jcs.Marshal(f.editor.Project().Document(path).Tree)
		if a, b := strings.Count(string(before), "HIDDEN"), strings.Count(string(after), "HIDDEN"); a != b {
			t.Errorf("%s: %d withheld values became %d:\n%s", path, a, b, after)
		}
	}
	if changes := f.diff(t); len(changes) != 1 || changes[0].Op != "replaceNode" {
		t.Errorf("entries said again unchanged must not be changes:\n%s", summary(changes))
	}
}

// BenchmarkApply edits a page of the largest size, as a long answer does.
func BenchmarkApply(b *testing.B) {
	t := &testing.T{}
	children := make([]string, 4999)
	for i := range children {
		children[i] = fmt.Sprintf(`{"id":"%s","type":"Text","props":{"data":"x"}}`, id(fmt.Sprintf("b%d", i)))
	}
	f := build(t, map[string][]byte{homeFile: []byte(`{"kind":"page","id":"` + id("3") + `","root":{"id":"` + id("a0") + `","type":"Column","children":[` + strings.Join(children, ",") + `]}}`)})
	parent := f.aliases.Alias("n", id("a0"))
	for b.Loop() {
		for range 20 {
			problems, err := f.editor.Apply([]any{map[string]any{
				"op": "insertNode", "parent": parent, "index": json.Number("0"), "node": map[string]any{"type": "Text"},
			}})
			if err != nil || len(problems) > 0 {
				b.Fatal(err, problems)
			}
		}
	}
}
