// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops_test

import (
	"regexp"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// Paths and identifiers of the small shop the tests below edit.
const (
	appFile   = "app.json"
	shopFile  = "plugins/shop/plugin.json"
	homeFile  = "plugins/shop/pages/home.page.json"
	guardFile = "plugins/shop/actions/signed-in.graph.json"
	cardFile  = "components/card.component.json"
)

// id returns a fixed identifier.
func id(n string) string { return "0199e000-0000-7000-8000-" + strings.Repeat("0", 12-len(n)) + n }

// shop is a small project. Identifiers are written as <n>.
func shop(t *testing.T) *fixture {
	t.Helper()
	files := map[string]string{
		appFile: `{"kind":"app","id":"<1>","key":"shop-app","securityProfile":"high","plugins":["shop"],"environments":[{"name":"production"}],
			"capabilities":{"networkDomains":["api.shop.example","*.cdn.shop.example"]}}`,
		shopFile: `{"kind":"plugin","id":"<2>","key":"shop","entryPage":"<3>","pages":["<3>"],"capabilities":{"networkDomains":["api.shop.example"]},
			"state":[{"id":"<21>","name":"cart","type":"int","default":0},{"id":"<22>","name":"pin","type":"string","default":"","sensitive":true}]}`,
		homeFile: `{"kind":"page","id":"<3>","key":"home","route":"/","routeOptions":{"guards":[{"$graph":"<4>"}]},"security":{"secure":true,"requiresAssurance":"aal2"},
			"state":[{"id":"<31>","name":"count","type":"int","default":0},{"id":"<32>","name":"open","type":"bool","default":false}],
			"dataSources":[{"id":"<33>","name":"orders","kind":"rest","requiresAssurance":"aal2","config":{"path":"/orders"}}],
			"root":{"id":"<a0>","type":"Column","children":[
				{"id":"<a1>","type":"Text","props":{"data":{"$expr":"page.count"}}},
				{"id":"<a2>","type":"Row","children":[{"id":"<a3>","type":"Text","props":{"data":"three"}},{"id":"<a4>","type":"Text","props":{"data":"four"}}]},
				{"id":"<a5>","type":"FilledButton","slots":{"child":{"id":"<a6>","type":"Text","props":{"data":"Buy"}}}},
				{"id":"<a7>","component":{"id":"<5>","version":3},"slots":{"body":[{"id":"<a8>","type":"Column"}]}}]}}`,
		guardFile: `{"kind":"actionGraph","id":"<4>","key":"signed-in","steps":[{"id":"check","action":"setState"}]}`,
		cardFile: `{"kind":"component","id":"<5>","key":"card","version":3,"slots":[{"name":"body","multiple":true},{"name":"badge"}],
			"root":{"id":"<c0>","type":"Column","children":[{"id":"<c1>","type":"SlotOutlet"}]}}`,
	}
	raw := map[string][]byte{}
	for path, text := range files {
		raw[path] = []byte(mark.ReplaceAllStringFunc(text, func(m string) string { return id(m[1 : len(m)-1]) }))
	}
	return build(t, raw)
}

// mark is <n> in the texts below.
var mark = regexp.MustCompile(`<([0-9a-f]{1,3})>`)

// on writes operations with <n> for the alias of an existing entity.
func (f *fixture) on(operations string) string {
	return mark.ReplaceAllStringFunc(operations, func(m string) string { return f.aliases.Alias("n", id(m[1:len(m)-1])) })
}

// one applies operations and returns the only change they make.
func (f *fixture) one(t *testing.T, operations string) ops.Change {
	t.Helper()
	f.must(t, f.on(operations))
	changes := f.diff(t)
	if len(changes) != 1 {
		t.Fatalf("want one change:\n%s", summary(changes))
	}
	return changes[0]
}

// Verifies: AI-005.
//
// Each edit reads as the change a person would name.
func TestEditsBecomeTheChangesAPersonSees_AI_005(t *testing.T) {
	tests := []struct {
		name, operations string
		want             []string // op, path or name
	}{
		{"a property", `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"drei"}]`, []string{"setValue /props/data"}},
		{"two properties", `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"drei"},{"op":"setValue","target":"<a3>","path":"/props/maxLines","value":2}]`, []string{"setValue /props/data", "setValue /props/maxLines"}},
		{"set back", `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"drei"},{"op":"setValue","target":"<a3>","path":"/props/data","value":"three"}]`, nil},
		{"remove a property", `[{"op":"unsetValue","target":"<a3>","path":"/props/data"}]`, []string{"unsetValue /props/data"}},
		{"insert", `[{"op":"insertNode","parent":"<a2>","index":1,"node":{"type":"Text"}}]`, []string{"insertNode"}},
		{"insert and delete again", `[{"op":"insertNode","parent":"<a2>","node":{"type":"Text","id":"@x"}},{"op":"deleteNode","target":"@x"}]`, nil},
		{"edit an inserted node", `[{"op":"insertNode","parent":"<a2>","node":{"type":"Text","id":"@x"}},{"op":"setValue","target":"@x","path":"/props/data","value":"new"}]`, []string{"insertNode"}},
		{"reorder", `[{"op":"moveNode","target":"<a4>","parent":"<a2>","index":0}]`, []string{"moveNode"}},
		{"move to another parent", `[{"op":"moveNode","target":"<a4>","parent":"<a0>","index":0}]`, []string{"moveNode"}},
		{"move and change", `[{"op":"moveNode","target":"<a4>","parent":"<a0>"},{"op":"setValue","target":"<a4>","path":"/props/data","value":"vier"}]`, []string{"moveNode", "setValue /props/data"}},
		{"delete", `[{"op":"deleteNode","target":"<a2>"}]`, []string{"deleteNode"}},
		{"replace a node in a slot", `[{"op":"replaceNode","target":"<a6>","node":{"type":"Icon"}}]`, []string{"replaceNode"}},
		{"empty a slot and fill it", `[{"op":"deleteNode","target":"<a6>"},{"op":"insertNode","parent":"<a5>","slot":"child","node":{"type":"Icon"}}]`, []string{"replaceNode"}},
		{"wrap", `[{"op":"replaceNode","target":"<a1>","node":{"type":"Column","children":[{"id":"<a1>","type":"Text","props":{"data":{"$expr":"page.count"}}}]}}]`, []string{"replaceNode"}},
		{"a slot of a component that takes several", `[{"op":"insertNode","parent":"<a7>","slot":"body","index":0,"node":{"type":"Text"}}]`, []string{"insertNode"}},
		{"an entry", `[{"op":"upsertEntry","target":"<3>","list":"state","entry":{"name":"total","type":"int","default":0}}]`, []string{"upsertEntry total"}},
		{"change an entry", `[{"op":"upsertEntry","target":"<3>","list":"state","entry":{"name":"count","type":"int","default":1}}]`, []string{"upsertEntry count"}},
		{"remove an entry", `[{"op":"removeEntry","target":"<3>","list":"state","name":"open"}]`, []string{"removeEntry open"}},
		{"a step", `[{"op":"upsertEntry","target":"<4>","list":"steps","entry":{"id":"log","action":"setState"}}]`, []string{"upsertEntry log"}},
		{"a value of a new entry", `[{"op":"upsertEntry","target":"<3>","list":"state","entry":{"id":"@total","name":"total","type":"int","default":0}},{"op":"setValue","target":"@total","path":"/default","value":5}]`, []string{"upsertEntry total"}},
		{"a value inside an entry", `[{"op":"setValue","target":"<3>","path":"/dataSources/0/config/path","value":"/open"}]`, []string{"upsertEntry orders"}},
		{"a list grows", `[{"op":"setValue","target":"<2>","path":"/capabilities/networkDomains/-","value":"cdn.shop.example"},{"op":"setValue","target":"<2>","path":"/capabilities/networkDomains/0","value":"new.shop.example"}]`, []string{"setValue /capabilities/networkDomains"}},
		{"a whole value", `[{"op":"setValue","target":"<3>","path":"/title","value":"Home"}]`, []string{"setValue /title"}},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			f := shop(t)
			f.must(t, f.on(tt.operations))
			var got []string
			for _, c := range f.diff(t) {
				what := c.Op
				switch {
				case c.Name != "":
					what += " " + c.Name
				case c.Path != "":
					what += " " + c.Path
				}
				got = append(got, what)
			}
			if !slices.Equal(got, tt.want) {
				t.Errorf("got %q, want %q", got, tt.want)
			}
		})
	}
}

// Verifies: AI-005.
func TestAnEntryThatChangesKeepsItsIdentifier_AI_005(t *testing.T) {
	f := shop(t)
	c := f.one(t, `[{"op":"upsertEntry","target":"<3>","list":"state","entry":{"name":"count","type":"int","default":1}}]`)
	after, _ := c.After.(map[string]any)
	if after["id"] != id("31") {
		t.Errorf("the identifier became %v", after["id"])
	}
}

// Verifies: AI-010.
func TestANewPageIsListedAndGrouped_AI_010(t *testing.T) {
	f := shop(t)
	f.must(t, f.on(`[
		{"op":"createDocument","plugin":"shop","document":{"kind":"page","id":"@zoo","key":"zoo","route":"/zoo","root":{"type":"Column"}}},
		{"op":"createDocument","plugin":"shop","document":{"kind":"page","id":"@detail","key":"detail","route":"/detail","root":{"type":"Column","children":[{"component":{"id":"@badge"}}]}}},
		{"op":"createDocument","document":{"kind":"component","id":"@badge","key":"badge","root":{"type":"Text"}}},
		{"op":"setValue","target":"<2>","path":"/entryPage","value":"@detail"},
		{"op":"setValue","target":"<a3>","path":"/props/data","value":"drei"}]`))
	changes := f.diff(t)
	groups := map[string]int{}
	for _, c := range changes {
		groups[c.File+c.Path] = c.Group
	}
	detail := groups["plugins/shop/pages/detail.page.json"]
	if detail != groups["components/badge.component.json"] || detail != groups[shopFile+"/entryPage"] {
		t.Errorf("what refers to a new document must be in its group:\n%s", summary(changes))
	}
	if detail == groups[homeFile+"/props/data"] || detail == groups["plugins/shop/pages/zoo.page.json"] {
		t.Errorf("unrelated changes must stand alone:\n%s", summary(changes))
	}
	manifest := f.editor.Project().Document(shopFile).Tree
	pages, _ := manifest["pages"].([]any)
	page := f.editor.Project().Document("plugins/shop/pages/detail.page.json")
	if len(pages) != 3 || pages[2] != page.ID() {
		t.Errorf("the manifest lists %v", pages)
	}
	if badge := f.editor.Project().Document("components/badge.component.json").Tree; badge["version"] == nil || badge["schemaVersion"] == nil {
		t.Errorf("the server fills the versions, got %v", badge)
	}
}

// Verifies: AI-005.
func TestChangesThatNeedEachOtherFormAGroup_AI_005(t *testing.T) {
	tests := []struct {
		name, operations string
		groups           int
	}{
		{"a new entry and its use", `[{"op":"upsertEntry","target":"<3>","list":"state","entry":{"name":"total","type":"int","default":0}},{"op":"setValue","target":"<a3>","path":"/props/data","value":{"$expr":"page.total + 1"}}]`, 1},
		{"an entry of the plugin used in a page", `[{"op":"upsertEntry","target":"<2>","list":"state","entry":{"name":"total","type":"int","default":0}},{"op":"setValue","target":"<a3>","path":"/props/data","value":{"$expr":"plugin.total"}}]`, 1},
		{"a removed entry and its former use", `[{"op":"removeEntry","target":"<3>","list":"state","name":"count"},{"op":"setValue","target":"<a1>","path":"/props/data","value":"none"}]`, 1},
		{"another widget with its properties", `[{"op":"setValue","target":"<a3>","path":"/type","value":"Icon"},{"op":"unsetValue","target":"<a3>","path":"/props/data"},{"op":"setValue","target":"<a3>","path":"/props/icon","value":"star"}]`, 1},
		{"parent and child swap", `[{"op":"moveNode","target":"<a8>","parent":"<a0>"},{"op":"moveNode","target":"<a7>","parent":"<a8>"}]`, 1},
		{"a move and a removal", `[{"op":"moveNode","target":"<a4>","parent":"<a0>"},{"op":"deleteNode","target":"<a3>"}]`, 2},
		{"two properties of one node", `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"x"},{"op":"setValue","target":"<a3>","path":"/props/maxLines","value":2}]`, 2},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			f := shop(t)
			f.must(t, f.on(tt.operations))
			changes := f.diff(t)
			groups := map[int]bool{}
			for _, c := range changes {
				groups[c.Group] = true
			}
			if len(groups) != tt.groups {
				t.Errorf("want %d groups:\n%s", tt.groups, summary(changes))
			}
		})
	}
}

// Verifies: AI-042.
func TestSecurityRelevantChangesAreMarked_AI_042(t *testing.T) {
	tests := []struct{ name, operations, reason string }{
		{"a host for the plugin", `[{"op":"setValue","target":"<2>","path":"/capabilities/networkDomains","value":["api.shop.example","evil.example"]}]`, "reach the network host evil.example"},
		{"a function grant", `[{"op":"setValue","target":"<2>","path":"/capabilities/functions","value":[{"id":"<5>","function":"shop.pay"}]}]`, "call the function"},
		{"a device API", `[{"op":"setValue","target":"<2>","path":"/capabilities/deviceApis","value":["camera"]}]`, "use the device's camera"},
		{"a host in a property", `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"see HTTPS://Evil.example:8443/x?y=1"}]`, "network host evil.example"},
		{"a host in an expression", `[{"op":"setValue","target":"<a3>","path":"/props/data","value":{"$expr":"\"https://evil.example/\" + page.count"}}]`, "network host evil.example"},
		{"a host in a new subtree", `[{"op":"insertNode","parent":"<a2>","node":{"type":"Image","props":{"src":"https://user@evil.example/a.png"}}}]`, "network host evil.example"},
		{"a host in a new page", `[{"op":"createDocument","plugin":"shop","document":{"kind":"page","key":"new","route":"/new","root":{"type":"Image","props":{"src":"wss://evil.example"}}}}]`, "network host evil.example"},
		{"the guards of a page", `[{"op":"setValue","target":"<3>","path":"/routeOptions/guards","value":[]}]`, "changes a guard"},
		{"no guards at all", `[{"op":"unsetValue","target":"<3>","path":"/routeOptions/guards"}]`, "changes a guard"},
		{"the graph of a guard", `[{"op":"removeEntry","target":"<4>","list":"steps","name":"check"}]`, "changes a guard"},
		{"the assurance of a page", `[{"op":"setValue","target":"<3>","path":"/security/requiresAssurance","value":"aal1"}]`, "signed in"},
		{"no assurance for a page", `[{"op":"unsetValue","target":"<3>","path":"/security/requiresAssurance"}]`, "signed in"},
		{"no assurance for a data source", `[{"op":"upsertEntry","target":"<3>","list":"dataSources","entry":{"name":"orders","kind":"rest","config":{"path":"/orders"}}}]`, "signed in"},
		{"a value no longer sensitive", `[{"op":"upsertEntry","target":"<2>","list":"state","entry":{"name":"pin","type":"string","default":""}}]`, "out of logs"},
		{"a sensitive value renamed", `[{"op":"removeEntry","target":"<2>","list":"state","name":"pin"}]`, "out of logs"},
		{"screenshots", `[{"op":"setValue","target":"<3>","path":"/security/secure","value":false}]`, "screenshots"},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			c := shop(t).one(t, tt.operations)
			if !slices.ContainsFunc(c.Security, func(r string) bool { return strings.Contains(r, tt.reason) }) {
				t.Errorf("%q is not marked with %q", c.Security, tt.reason)
			}
		})
	}
}

// Verifies: AI-042.
func TestOrdinaryChangesAreNotMarked_AI_042(t *testing.T) {
	for _, operations := range []string{
		`[{"op":"setValue","target":"<a3>","path":"/props/data","value":"https://api.shop.example/orders"}]`,
		`[{"op":"setValue","target":"<a3>","path":"/props/data","value":"https://img.cdn.shop.example/logo.png"}]`,
		`[{"op":"unsetValue","target":"<2>","path":"/capabilities/networkDomains"}]`,
		`[{"op":"upsertEntry","target":"<2>","list":"state","entry":{"name":"pin","type":"string","default":"0","sensitive":true}}]`,
		`[{"op":"upsertEntry","target":"<3>","list":"state","entry":{"name":"secret","type":"string","default":"","sensitive":true}}]`,
		`[{"op":"createDocument","plugin":"shop","document":{"kind":"page","key":"new","route":"/new","security":{"secure":true,"requiresAssurance":"aal2"},"root":{"type":"Column"}}}]`,
	} {
		if c := shop(t).one(t, operations); len(c.Security) > 0 {
			t.Errorf("%s is marked: %q", operations, c.Security)
		}
	}
}

// Verifies: AI-042.
func TestTheAppsProtectionIsOutOfReach_AI_042(t *testing.T) {
	tests := []string{
		`{"op":"setValue","target":"<1>","path":"/securityProfile","value":"standard"}`,
		`{"op":"setValue","target":"<1>","path":"/security/settings","value":{}}`,
		`{"op":"unsetValue","target":"<1>","path":"/security"}`,
		`{"op":"setValue","target":"<1>","path":"/capabilities/networkDomains","value":["evil.example"]}`,
		`{"op":"upsertEntry","target":"<1>","list":"environments","entry":{"name":"production"}}`,
		`{"op":"removeEntry","target":"<1>","list":"environments","name":"production"}`,
		`{"op":"setValue","target":"<1>","path":"/telemetry","value":{}}`,
		`{"op":"setValue","target":"<1>","path":"/push","value":{}}`,
		`{"op":"unsetValue","target":"<1>","path":"/nativeCatalogue"}`,
	}
	for _, operation := range tests {
		f := shop(t)
		problems := f.apply(t, f.on("["+operation+"]"))
		if len(problems) != 1 || !problems[0].Forbidden || !strings.Contains(problems[0].Message, "never by AI") {
			t.Errorf("%s: %+v", operation, problems)
		}
		if changes := f.diff(t); len(changes) > 0 {
			t.Errorf("%s changed something:\n%s", operation, summary(changes))
		}
	}
}

// Verifies: AI-042.
//
// The result is checked too, however a change came about.
func TestForbiddenFindsAProtectedFieldInTheResult_AI_042(t *testing.T) {
	f := shop(t)
	f.editor.Project().Document(appFile).Tree["securityProfile"] = "standard"
	c, found := ops.Forbidden(ops.Diff(f.base, f.editor.Project()))
	if !found || c.Path != "/securityProfile" {
		t.Errorf("got %+v, %v", c, found)
	}
	f = shop(t)
	f.must(t, f.on(`[{"op":"setValue","target":"<1>","path":"/entryRoute","value":"home"},{"op":"setValue","target":"<2>","path":"/capabilities/networkDomains","value":["x.example"]}]`))
	if c, found := ops.Forbidden(f.diff(t)); found {
		t.Errorf("%+v is allowed", c)
	}
}

// Verifies: AI-003.
//
// A refusal changes nothing, says what is wrong and what to do instead.
func TestRefusalsTellTheModelWhatToDo_AI_003(t *testing.T) {
	tests := []struct{ operation, message string }{
		{`"text"`, "an operation is an object, not a string"},
		{`{"op":"deletePage"}`, `there is no operation "deletePage"; use one of createDocument`},
		{`{"op":"insertNode","node":{}}`, `insertNode needs "parent"`},
		{`{"op":"deleteNode","target":"<a1>","slot":"x"}`, `deleteNode takes no "slot"`},
		{`{"op":"deleteNode","target":4}`, `"target" must be a string, not a number`},
		{`{"op":"insertNode","parent":"<a0>","node":[]}`, `"node" must be an object, not a list`},
		{`{"op":"insertNode","parent":"<a0>","index":-1,"node":{}}`, "whole number from 0"},
		{`{"op":"insertNode","parent":"n999","node":{"type":"Text"}}`, `parent: there is no "n999"`},
		{`{"op":"insertNode","parent":"<3>","node":{"type":"Text"}}`, "is not a node"},
		{`{"op":"insertNode","parent":"<a1>","node":{"type":"Text"}}`, "Text takes no children and has no slots; wrap it instead"},
		{`{"op":"insertNode","parent":"<a5>","node":{"type":"Text"}}`, "FilledButton takes no children; name one of its slots: child, icon"},
		{`{"op":"insertNode","parent":"<a0>","slot":"child","node":{"type":"Text"}}`, `Column has no slot "child"; leave out "slot"`},
		{`{"op":"insertNode","parent":"<a5>","slot":"child","node":{"type":"Text"}}`, `slot "child" holds a node already`},
		{`{"op":"insertNode","parent":"<a7>","slot":"footer","node":{"type":"Text"}}`, `the component has no slot "footer"`},
		{`{"op":"insertNode","parent":"<a0>","node":{"type":"Text","id":"<a1>"}}`, "exists already; say it again with replaceNode"},
		{`{"op":"insertNode","parent":"<a0>","node":{"type":"Column","children":[{"id":"@x"},{"id":"@x"}]}}`, "@x names two entities"},
		{`{"op":"insertNode","parent":"<a0>","node":{"type":"Text","id":"header"}}`, `id: there is no "header"; use the alias of an existing entity, or @name`},
		{`{"op":"insertNode","parent":"<a0>","node":{"type":"Text","id":7}}`, "id must be an alias, not 7"},
		{`{"op":"insertNode","parent":"<a0>","node":{"type":"Text","id":"@"}}`, "needs a name after the @"},
		{`{"op":"insertNode","parent":"<a0>","node":{"type":"Text","a11yWaivers":[]}}`, `"a11yWaivers" is set by a person`},
		{`{"op":"replaceNode","target":"<a0>","node":{"type":"Column","control":{"type":"Text"}}}`, `"control" is set by a person`},
		{`{"op":"moveNode","target":"<a0>","parent":"<a2>"}`, "the root of a tree cannot be moved"},
		{`{"op":"moveNode","target":"<a2>","parent":"<a2>"}`, "a node cannot move into itself"},
		{`{"op":"moveNode","target":"<a1>","parent":"<c0>"}`, "a node stays in its document"},
		{`{"op":"deleteNode","target":"<a0>"}`, "the root of a tree cannot be deleted; replace it"},
		{`{"op":"setValue","target":"<a3>","path":"props","value":1}`, "must be a JSON Pointer"},
		{`{"op":"setValue","target":"<a3>","path":"/colour","value":1}`, `a node has no "/colour"`},
		{`{"op":"setValue","target":"<a3>","path":"/children","value":[]}`, "use insertNode, moveNode and deleteNode"},
		{`{"op":"setValue","target":"<a3>","path":"/id","value":"@x"}`, "an identifier never changes"},
		{`{"op":"setValue","target":"<2>","path":"/pages","value":[]}`, "the server lists the pages"},
		{`{"op":"setValue","target":"<3>","path":"/state","value":[]}`, "use upsertEntry and removeEntry"},
		{`{"op":"setValue","target":"<3>","path":"/state/7/default","value":1}`, `"state" has no item 7`},
		{`{"op":"setValue","target":"<2>","path":"/capabilities/networkDomains/x","value":"a.example"}`, `"networkDomains" has no item x`},
		{`{"op":"setValue","target":"<2>","path":"/capabilities/networkDomains/0/x","value":"a.example"}`, `a plugin has no`},
		{`{"op":"createDocument","document":true}`, `"document" must be an object, not a boolean`},
		{`{"op":"deleteNode","target":[]}`, `"target" must be a string, not a list`},
		{`{"op":"setValue","target":"<a3>","path":"/props/data/x","value":1}`, `a node has no "/props/data/x"`},
		{`{"op":"unsetValue","target":"<a3>","path":"/props/color"}`, `there is nothing at "/props/color"`},
		{`{"op":"upsertEntry","target":"<a3>","list":"state","entry":{}}`, `a node has no list "state"`},
		{`{"op":"upsertEntry","target":"<3>","list":"state","entry":{"type":"int"}}`, `"name" names the entry and is missing`},
		{`{"op":"removeEntry","target":"<3>","list":"state","name":"x"}`, `"state" has no entry "x"`},
		{`{"op":"createDocument","document":{"kind":"page","key":"a"}}`, `createDocument needs "plugin"`},
		{`{"op":"createDocument","plugin":"none","document":{"kind":"page","key":"a"}}`, `there is no plugin "none"`},
		{`{"op":"createDocument","plugin":"shop","document":{"kind":"page","key":"A b"}}`, "must be lower-case words"},
		{`{"op":"createDocument","plugin":"shop","document":{"kind":"page","key":"home"}}`, "exists already; choose another key"},
		{`{"op":"createDocument","plugin":"shop","document":{"kind":"theme","key":"x"}}`, `not "theme"`},
	}
	for _, tt := range tests {
		f := shop(t)
		problems := f.apply(t, f.on("["+tt.operation+"]"))
		if len(problems) != 1 || !strings.Contains(problems[0].Message, tt.message) || problems[0].Forbidden || problems[0].Operation != 1 {
			t.Errorf("%s:\n got %+v\nwant %q", tt.operation, problems, tt.message)
		}
		if changes := f.diff(t); len(changes) > 0 {
			t.Errorf("%s changed something:\n%s", tt.operation, summary(changes))
		}
	}
}

// Verifies: AI-003.
func TestOneRefusalDoesNotStopTheOthers_AI_003(t *testing.T) {
	f := shop(t)
	problems := f.apply(t, f.on(`[{"op":"deleteNode","target":"n999"},{"op":"deleteNode","target":"<a3>"},{"op":"nothing"}]`))
	if len(problems) != 2 || problems[0].Operation != 1 || problems[1].Operation != 3 {
		t.Errorf("got %+v", problems)
	}
	if changes := f.diff(t); len(changes) != 1 {
		t.Errorf("got:\n%s", summary(changes))
	}
}

// Verifies: AI-004.
func TestComponentInstancesGetTheirVersion_AI_004(t *testing.T) {
	c := shop(t).one(t, `[{"op":"insertNode","parent":"<a0>","node":{"component":{"id":"<5>"}}}]`)
	after, _ := c.After.(map[string]any)
	ref, _ := after["component"].(map[string]any)
	if ref["id"] != id("5") || ref["version"] == nil {
		t.Errorf("got %v", ref)
	}
}

// Verifies: AI-003.
func TestDiagnosticsNameAliases_AI_003(t *testing.T) {
	f := shop(t)
	f.must(t, f.on(`[{"op":"setValue","target":"<a3>","path":"/props/data","value":{"$t":"@greeting"}}]`))
	c := f.diff(t)[0]
	after, _ := c.After.(map[string]any)
	missing, _ := after["$t"].(string)
	if got := f.aliases.Describe("no key " + missing + " at " + id("a3")); got != "no key @greeting at "+f.on("<a3>") {
		t.Errorf("got %q", got)
	}
}

// Verifies: AI-005.
//
// A draft that moved on is never overwritten; the rest still lands.
func TestLaterEditsWinOverAProposal_AI_005(t *testing.T) {
	tests := []struct{ name, proposal, meanwhile, reason string }{
		{"the value", `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"ai"}]`, `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"me"}]`, "has changed"},
		{"the value is gone", `[{"op":"unsetValue","target":"<a3>","path":"/props/data"}]`, `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"me"}]`, "has changed"},
		{"the node is gone", `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"ai"}]`, `[{"op":"deleteNode","target":"<a2>"}]`, "is gone"},
		{"the parent is gone", `[{"op":"insertNode","parent":"<a2>","node":{"type":"Text"}}]`, `[{"op":"deleteNode","target":"<a2>"}]`, "goes into is gone"},
		{"the deleted node changed", `[{"op":"deleteNode","target":"<a2>"}]`, `[{"op":"setValue","target":"<a3>","path":"/props/data","value":"me"}]`, "inside it has changed"},
		{"the replaced node changed", `[{"op":"replaceNode","target":"<a6>","node":{"type":"Icon"}}]`, `[{"op":"setValue","target":"<a6>","path":"/props/data","value":"me"}]`, "has changed"},
		{"the node moved", `[{"op":"moveNode","target":"<a4>","parent":"<a0>"}]`, `[{"op":"moveNode","target":"<a4>","parent":"<a7>","slot":"body"}]`, "has been moved"},
		{"the new parent moved below", `[{"op":"moveNode","target":"<a2>","parent":"<a7>","slot":"body"}]`, `[{"op":"moveNode","target":"<a7>","parent":"<a2>"}]`, "now inside it"},
		{"the slot is taken", `[{"op":"insertNode","parent":"<a5>","slot":"icon","node":{"type":"Icon"}}]`, `[{"op":"insertNode","parent":"<a5>","slot":"icon","node":{"type":"Icon"}}]`, "holds another element"},
		{"the entry changed", `[{"op":"removeEntry","target":"<3>","list":"state","name":"count"}]`, `[{"op":"upsertEntry","target":"<3>","list":"state","entry":{"name":"count","type":"int","default":5}}]`, "has changed"},
		{"the page exists", `[{"op":"createDocument","plugin":"shop","document":{"kind":"page","key":"new","route":"/new","root":{"type":"Column"}}}]`, `[{"op":"createDocument","plugin":"shop","document":{"kind":"page","key":"new","route":"/mine","root":{"type":"Column"}}}]`, "exists already"},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			f := shop(t)
			f.must(t, f.on(strings.TrimSuffix(tt.proposal, "]")+`,{"op":"setValue","target":"<3>","path":"/title","value":"Untouched"}]`))
			changes := f.diff(t)

			me := &fixture{schemas: f.schemas, base: f.base, aliases: f.aliases, editor: ops.NewEditor(f.base, f.aliases)}
			me.must(t, f.on(tt.meanwhile))
			current := me.editor.Project()
			before := current.Clone()
			got, conflicts := ops.Accept(current, changes, func(ops.Change) bool { return true })
			if len(conflicts) != 1 || !strings.Contains(conflicts[0].Reason, tt.reason) {
				t.Errorf("conflicts %+v, want %q", conflicts, tt.reason)
			}
			if got.Document(homeFile).Tree["title"] != "Untouched" {
				t.Error("the change without a conflict is missing")
			}
			delete(got.Document(homeFile).Tree, "title")
			equal(t, got, before, changes)
			equal(t, current, before, changes)
		})
	}
}

// Verifies: AI-005.
func TestAConflictTakesItsGroupAlong_AI_005(t *testing.T) {
	f := shop(t)
	f.must(t, f.on(`[
		{"op":"upsertEntry","target":"<3>","list":"state","entry":{"name":"total","type":"int","default":0}},
		{"op":"setValue","target":"<a3>","path":"/props/data","value":{"$expr":"page.total"}},
		{"op":"setValue","target":"<a4>","path":"/props/data","value":"ok"}]`))
	changes := f.diff(t)
	current := f.base.Clone()
	me := &fixture{schemas: f.schemas, base: current, aliases: f.aliases, editor: ops.NewEditor(current, f.aliases)}
	me.must(t, f.on(`[{"op":"deleteNode","target":"<a3>"}]`))
	got, conflicts := ops.Accept(me.editor.Project(), changes, func(ops.Change) bool { return true })
	if len(conflicts) != 1 {
		t.Fatalf("conflicts %+v", conflicts)
	}
	me.must(t, f.on(`[{"op":"setValue","target":"<a4>","path":"/props/data","value":"ok"}]`))
	equal(t, got, me.editor.Project(), changes)
}

// Verifies: AI-005.
func TestAcceptingTwiceChangesNothing_AI_005(t *testing.T) {
	f := shop(t)
	f.must(t, f.on(`[{"op":"setValue","target":"<a3>","path":"/props/data","value":"ai"},{"op":"removeEntry","target":"<3>","list":"state","name":"open"},{"op":"unsetValue","target":"<a4>","path":"/props/data"}]`))
	changes := f.diff(t)
	got, conflicts := ops.Accept(f.editor.Project(), changes, func(ops.Change) bool { return true })
	if len(conflicts) > 0 {
		t.Errorf("conflicts %+v", conflicts)
	}
	equal(t, got, f.editor.Project(), changes)
}

// Verifies: AI-004.
func TestProjectsIgnoreOtherFilesAndRefuseBrokenOnes_AI_004(t *testing.T) {
	f := build(t, map[string][]byte{"README.md": []byte("x"), "themes/main.theme.json": []byte("{}"), appFile: []byte(`{"kind":"app","id":"` + id("1") + `"}`)})
	if got := f.base.Paths(); !slices.Equal(got, []string{appFile}) {
		t.Errorf("got %v", got)
	}
	if d := f.base.ByID(id("1")); d == nil || d.Place.Kind != schema.KindApp {
		t.Errorf("got %+v", d)
	}
}

// Verifies: AI-003.
func TestPlacesNameTheNearestEntity_AI_003(t *testing.T) {
	t.Parallel()
	f := shop(t)
	f.must(t, f.on(`[{"op":"setValue","target":"<a5>","path":"/events/onPressed","value":{"steps":[{"id":"go","action":"navigate","input":{}}]}}]`))
	p := f.editor.Project()
	for pointer, want := range map[string]ops.Spot{
		"/route":                      {Alias: f.on("<3>"), Path: "/route"},
		"/state/1/default":            {Alias: f.on("<32>"), Path: "/default"},
		"/root/children/1/children/0": {Alias: f.on("<a3>"), Type: "Text"},
		"/root/children/1/children/0/props/da~1ta":       {Alias: f.on("<a3>"), Path: "/props/da~1ta", Type: "Text"},
		"/root/children/2/events/onPressed/steps/0/next": {Alias: f.on("<a5>"), Path: "/events/onPressed/steps/0/next", Type: "FilledButton", Action: "navigate"},
		"/root/children/9/props":                         {Alias: f.on("<a0>"), Path: "/children/9/props", Type: "Column"},
	} {
		if got := f.aliases.Locate(p, homeFile, pointer); got != want {
			t.Errorf("%s: got %+v, want %+v", pointer, got, want)
		}
	}
	if got := f.aliases.Locate(p, "theme.json", "/tokens"); got != (ops.Spot{Path: "/tokens"}) {
		t.Errorf("got %+v", got)
	}
}

// Verifies: AI-003.
//
// A model that repairs its new page often says all of it again.
func TestANewDocumentCanBeSaidAgain_AI_003(t *testing.T) {
	t.Parallel()
	page := func(alias, text string) string {
		return `[{"op":"createDocument","plugin":"shop","document":{"kind":"page","id":"` + alias + `","key":"about","title":"About","pageKind":"screen","root":{"id":"@root","type":"Text","props":{"data":"` + text + `"}}}}]`
	}
	f := shop(t)
	f.must(t, page("@about", "first"))
	f.must(t, page("@about", "second"))
	f.must(t, page("@other", "third"))
	about := f.editor.Project().Document("plugins/shop/pages/about.page.json")
	root, _ := about.Tree["root"].(map[string]any)
	if props, _ := root["props"].(map[string]any); props["data"] != "third" {
		t.Errorf("the page says %v", root)
	}
	pages, _ := f.editor.Project().Document(shopFile).Tree["pages"].([]any)
	if len(pages) != 2 || pages[1] != about.ID() {
		t.Errorf("the plugin lists %v, the new page is %s", pages, about.ID())
	}
	if problems := f.apply(t, `[{"op":"createDocument","plugin":"shop","document":{"kind":"page","key":"home","title":"Home","pageKind":"screen","root":{"type":"Text"}}}]`); len(problems) != 1 {
		t.Errorf("a page that was there before must stay: %v", problems)
	}
}
