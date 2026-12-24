// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
)

// Verifies: CHN-009.
func TestStateStartsFromItsDefaults_CHN_009(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{})
	e := openDetail(t, s, nil).state.view()
	for path, want := range map[string]pxl.Value{
		"app.counter": int64(0), "app.theme": "light", "app.price": decimal.New(150, 2), "app.doubled": int64(0),
		"plugin.visits": int64(0), "plugin.draft": pxl.Map{"title": "first", "done": false},
		"page.n": int64(1), "page.twice": int64(2), "page.chain": int64(2), "page.tags": pxl.List{}, "page.cost": nil,
		"page.send.values.to": "", "page.send.valid": false, "page.send.status": "idle",
		"params.itemId": "i-1", "params.count": int64(2), "params.day": nil,
		"env.base": "https://a.example", "flags.rate": 0.5, "user.authenticated": false, "user.tier": nil,
		"device.locale": "en", "device.textDirection": "ltr", "nothing.at.all": nil, "page.n.deeper": nil,
	} {
		if got := e.read(strings.Split(path, ".")); !sameValue(got, want) {
			t.Errorf("%s is %v, want %v", path, got, want)
		}
	}
	if len(s.takeProblems()) != 0 || len(s.app.takeChanges()) != 0 {
		t.Error("a fresh session reports problems or changes")
	}
}

// Writes are typed, and a refusal has the code of the device runtime and
// does not show the value.
// Verifies: CHN-009.
func TestWritesAreTyped_CHN_009(t *testing.T) {
	t.Parallel()
	const secret = "0911223344"
	s := startSession(t, openState(t), sessionOptions{})
	e := openDetail(t, s, nil).state.view()
	for _, c := range []struct {
		path  string
		value pxl.Value
		code  plxerr.Code
	}{
		{"page.n", int64(4), 0},
		{"page.ratio", int64(2), 0},
		{"page.tags", pxl.List{"a", "b"}, 0},
		{"page.cost", pxl.Money{Amount: decimal.New(1250, 2), Currency: "ETB"}, 0},
		{"plugin.draft", pxl.Map{"title": "x", "done": true}, 0},
		{"app.price", decimal.New(2, 0), 0},
		{"page.send.values.to", "Abebe", 0},
		{"page.send.values", pxl.Map{"to": "Sara", "amount": decimal.New(5, 0)}, 0},
		{"page.send.touched.to", true, 0},
		{"page.n", secret, plxerr.StateWriteTypeMismatch},
		{"page.n", 3.0, plxerr.StateWriteTypeMismatch},
		{"page.n", nil, plxerr.StateWriteTypeMismatch},
		{"page.tags", pxl.List{int64(1)}, plxerr.StateWriteTypeMismatch},
		{"plugin.draft", pxl.Map{"title": secret, "other": 1.5}, plxerr.StateWriteTypeMismatch},
		{"page.send.values.amount", secret + "x", plxerr.StateWriteTypeMismatch},
		{"page.send.values", secret, plxerr.StateWriteTypeMismatch},
		{"page.send.values", pxl.Map{"unknown": secret}, plxerr.StateWriteTypeMismatch},
		{"page.send.touched.to", secret, plxerr.StateWriteTypeMismatch},
		{"page.send.status", "submitting", plxerr.StateWriteRefused},
		{"page.send.errors.to", nil, plxerr.StateWriteRefused},
		{"page.twice", int64(1), plxerr.StateWriteRefused},
		{"page.missing", int64(1), plxerr.StateWriteRefused},
		{"run.step", int64(1), plxerr.StateWriteRefused},
		{"component.taps", int64(1), plxerr.StateWriteRefused},
		{"page", int64(1), plxerr.StateWriteRefused},
	} {
		err := e.write(c.path, c.value, false)
		wantCode(t, err, c.code)
		if err != nil && strings.Contains(err.Error(), secret) {
			t.Errorf("%s: the error shows the value", c.path)
		}
	}
	if got := e.read([]string{"page", "ratio"}); got != 2.0 {
		t.Errorf("an int written to a double is %v", got)
	}
	form := []string{"page", "send"}
	if got := e.read(append(form, "values", "to")); got != "Sara" {
		t.Errorf("field is %v", got)
	}
	if e.read(append(form, "dirty", "to")) != true || e.read(append(form, "dirty", "pin")) != false || e.read(append(form, "touched", "to")) != true {
		t.Error("the marks of the form are wrong")
	}
}

// Verifies: CHN-009.
func TestPatchAndReset_CHN_009(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{})
	e := openDetail(t, s, nil).state.view()
	if err := e.patch("plugin.draft", pxl.Map{"done": true}, false); err != nil {
		t.Fatal(err)
	}
	if got := e.read([]string{"plugin", "draft"}); !sameValue(got, pxl.Map{"title": "first", "done": true}) {
		t.Errorf("patched draft %v", got)
	}
	wantCode(t, e.patch("plugin.draft", pxl.Map{"done": "no"}, false), plxerr.StateWriteTypeMismatch)
	wantCode(t, e.patch("page.n", pxl.Map{}, false), plxerr.StateWriteRefused)
	wantCode(t, e.patch("page.twice", pxl.Map{}, false), plxerr.StateWriteRefused)
	wantCode(t, e.patch("page.none", pxl.Map{}, false), plxerr.StateWriteRefused)
	wantCode(t, e.patch("draft", pxl.Map{}, false), plxerr.StateWriteRefused)
	if err := e.patch("plugin.draft", pxl.Map{"title": "copied"}, true); err != nil {
		t.Fatal(err)
	}
	if err := e.patch("plugin.draft", pxl.Map{"done": false}, false); err != nil {
		t.Fatal(err)
	}
	if !e.sensitivePath([]string{"plugin", "draft"}) {
		t.Error("a patch of one field makes the others not sensitive")
	}
	if err := e.reset("plugin.draft"); err != nil {
		t.Fatal(err)
	}
	if got := e.read([]string{"plugin", "draft", "done"}); got != false {
		t.Errorf("reset draft is done: %v", got)
	}
	wantCode(t, e.reset("page.twice"), plxerr.StateWriteRefused)
	wantCode(t, e.reset("run.step"), plxerr.StateWriteRefused)
}

// A computed entry follows what it reads through other computed entries and
// other scopes, and is left alone otherwise.
// Verifies: CHN-009.
func TestComputedStateFollows_CHN_009(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{})
	page := openDetail(t, s, pxl.Map{"count": int64(3)}).state
	e := page.view()
	if err := e.write("page.n", int64(2), false); err != nil {
		t.Fatal(err)
	}
	if err := e.write("app.counter", int64(5), false); err != nil {
		t.Fatal(err)
	}
	if got := e.read([]string{"page", "chain"}); got != int64(16) {
		t.Errorf("chain is %v, want 2*3 + 5*2", got)
	}
	var paths []string
	for _, c := range page.takeChanges() {
		paths = append(paths, c.path)
	}
	if got := strings.Join(paths, " "); got != "page.n page.twice page.chain page.chain" {
		t.Errorf("changes %s", got)
	}
	before := page.reads["twice"]
	if err := e.write("page.note", "x", false); err != nil {
		t.Fatal(err)
	}
	if err := e.write("page.note", "x", false); err != nil {
		t.Fatal(err)
	}
	if changes := page.takeChanges(); len(changes) != 1 || changes[0].previous != "" || changes[0].next != "x" {
		t.Errorf("changes %+v", changes)
	}
	if &before[0] != &page.reads["twice"][0] {
		t.Error("an entry was computed again though nothing it reads changed")
	}
	if err := e.write("page.n", int64(5), false); err != nil {
		t.Fatal(err)
	}
	if got := e.read([]string{"page", "failed"}); got != nil {
		t.Errorf("a failed computation gives %v", got)
	}
	problems := s.takeProblems()
	if len(problems) != 1 {
		t.Fatalf("problems %v", problems)
	}
	wantCode(t, problems[0], plxerr.PropValueInvalid)
	s.setLocale("am")
	s.setIdentity(Identity{Authenticated: true})
	if got := e.read([]string{"app", "greeting"}); got != "am-ET in" {
		t.Errorf("greeting %v", got)
	}
}

// What was computed from a sensitive value is sensitive too.
// Verifies: CHN-012.
func TestSensitiveValuesAreFollowed_CHN_012(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{})
	in := openDetail(t, s, nil)
	e := in.state.view()
	if err := e.write("page.note", "copied", true); err != nil {
		t.Fatal(err)
	}
	if err := e.write("page.send.values.to", "copied", true); err != nil {
		t.Fatal(err)
	}
	for path, want := range map[string]bool{
		"app.token": true, "app.hidden": true, "app": true, "app.counter": false, "page.note": true, "page.n": false, "page": true, "plugin": false,
		"page.send": true, "page.send.values.pin": true, "page.send.values.to": true, "page.send.values.amount": false, "page.send.valid": false,
		"params.secret": true, "params.itemId": false, "params": true, "user.fullName": true, "user.tier": false, "user": true, "flags.rate": false,
	} {
		if got := e.sensitivePath(strings.Split(path, ".")); got != want {
			t.Errorf("%s sensitive: %t, want %t", path, got, want)
		}
	}
	if err := e.reset("page.note"); err != nil {
		t.Fatal(err)
	}
	if e.sensitivePath([]string{"page", "note"}) {
		t.Error("an entry at its default is still sensitive")
	}
	nodes := in.model.nodes
	var shown []bool
	for _, i := range nodes[0].children {
		v := nodes[i].props[0].value
		shown = append(shown, e.readsSensitive(v) || e.readsSensitive(&valueModel{kind: valueList, items: []*valueModel{v}}))
	}
	if len(shown) != 4 || shown[0] || shown[1] || !shown[2] || shown[3] {
		t.Errorf("nodes that read sensitive values: %v", shown)
	}
	whole := e.withSensitive("event", "x", map[string]bool{"": true})
	if !whole.sensitivePath([]string{"event"}) || whole.with("event", "y").sensitivePath([]string{"event"}) {
		t.Error("an added root does not say whether it is sensitive")
	}
}

// Verifies: CHN-009.
func TestDataSourcesAreARoot_CHN_009(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{})
	st, err := openScope(scopeRun, scopeDecl{sources: []*sourceModel{{name: "x"}}}, s.app.view(), nil)
	if err != nil {
		t.Fatal(err)
	}
	if got := st.data["x"]; !sameValue(valueAt(got, []string{"status"}), "ready") {
		t.Errorf("a source that was not asked is %v", got)
	}
	s.app.setData("rates", pxl.Map{"value": int64(3)})
	if got := openDetail(t, s, nil).state.view().read([]string{"data", "rates", "value"}); got != int64(3) {
		t.Errorf("data.rates.value is %v", got)
	}
	st.close()
	if len(s.app.inner) != 1 {
		t.Errorf("%d scopes in the app's, want the plugin's", len(s.app.inner))
	}
}

// Verifies: CHN-009.
func TestSameValue_CHN_009(t *testing.T) {
	t.Parallel()
	one := decimal.New(1, 0)
	for _, c := range []struct {
		a, b pxl.Value
		want bool
	}{
		{nil, nil, true},
		{int64(1), int64(1), true},
		{int64(1), 1.0, false},
		{one, decimal.New(1, 0), true},
		{one, int64(1), false},
		{int64(1), one, false},
		{pxl.List{int64(1)}, pxl.List{int64(1)}, true},
		{pxl.List{int64(1)}, pxl.List{int64(2)}, false},
		{pxl.List{}, nil, false},
		{nil, pxl.List{}, false},
		{pxl.Map{"a": nil}, pxl.Map{"b": nil}, false},
		{pxl.Map{"a": one}, pxl.Map{"a": one}, true},
		{pxl.Map{}, pxl.Map{"a": nil}, false},
		{pxl.Money{Amount: one, Currency: "EUR"}, pxl.Money{Amount: one, Currency: "USD"}, false},
		{pxl.Date(1), pxl.Date(1), true},
	} {
		if got := sameValue(c.a, c.b); got != c.want {
			t.Errorf("sameValue(%v, %v) = %t", c.a, c.b, got)
		}
	}
}

// Verifies: CHN-009.
func TestValuesAreEvaluatedInTheirScope_CHN_009(t *testing.T) {
	t.Parallel()
	s := startSession(t, openState(t), sessionOptions{})
	e := openDetail(t, s, nil).state.view()
	expr := func(reads string) *valueModel {
		return &valueModel{kind: valueBinding, program: &program{Program: &pxl.Program{}, reads: [][]string{{reads}}}}
	}
	list := &valueModel{kind: valueList, items: []*valueModel{{kind: valueToken, name: "color.primary"}, {literal: int64(2)}, nil}}
	if got, err := eval(list, e); err != nil || !sameValue(got, pxl.List{nil, int64(2), nil}) {
		t.Errorf("list %v, %v", got, err)
	}
	object := &valueModel{kind: valueObject, entries: []entryModel{{name: "a", value: list}}}
	if got, err := eval(object, e); err != nil || !sameValue(valueAt(got, []string{"a"}), pxl.List{nil, int64(2), nil}) {
		t.Errorf("object %v, %v", got, err)
	}
	for name, v := range map[string]*valueModel{
		"list": {kind: valueList, items: []*valueModel{expr("x")}}, "object": {kind: valueObject, entries: []entryModel{{name: "a", value: expr("x")}}},
		"translation": {kind: valueTranslation, name: "no such key"}, "arguments": {kind: valueTranslation, name: countKey, entries: []entryModel{{name: "count", value: expr("x")}}},
	} {
		_, err := eval(v, e)
		wantCode(t, err, plxerr.PropValueInvalid)
		if err == nil {
			t.Errorf("%s: no error", name)
		}
	}
	_, err := eval(&valueModel{kind: valueTranslation, name: countKey}, evalEnv{owner: e.owner})
	wantCode(t, err, plxerr.PropValueInvalid)
	now, _ := e.root(pxl.NowRoot)
	if at, _ := now.(pxl.DateTime); at.Offset != 180 || at.String() != "2026-03-14T09:30:00+03:00" {
		t.Errorf("now is %v", now)
	}
	if _, ok := (evalEnv{}).root("user"); ok {
		t.Error("a constant sees the user")
	}
}
