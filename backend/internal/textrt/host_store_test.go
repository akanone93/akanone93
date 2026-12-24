// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

func kv(name, key string, value pxl.Value) hostStep {
	return hostStep{name: name, input: pxl.Map{"key": key, "value": value}}
}

// otherPlugin is the same plugin under another key.
func otherPlugin(s *Session) *pluginModel {
	p := *s.top().model.plugin
	p.key = "other"
	return &p
}

// Verifies: CHN-015.
// The key-value store gives back what was written, and null for what is not
// there.
func TestKV_CHN_015(t *testing.T) {
	t.Parallel()
	h := hostWith(nil)
	s := hostSession(t, openHostProject(t), h, "tasks", sessionOptions{})
	for key, v := range map[string]pxl.Value{
		"int": int64(1) << 60, "double": 1.5, "text": "ሰላም <b>", "bool": false, "list": pxl.List{int64(1), nil, "x"}, "object": pxl.Map{"a": pxl.Map{"b": true}},
	} {
		kv("kvSet", key, v).must(t, s)
		wantValue(t, key, kv("kvGet", key, nil).must(t, s).output, v)
	}
	kv("kvSet", "text", "again").must(t, s)
	wantValue(t, "a value written twice", kv("kvGet", "text", nil).must(t, s).output, "again")
	kv("kvRemove", "text", nil).must(t, s)
	kv("kvRemove", "never", nil).must(t, s)
	wantValue(t, "a removed value", kv("kvGet", "text", nil).must(t, s).output, nil)

	secret := kv("kvSet", "pin", "x")
	secret.sensitive = []string{"value"}
	secret.must(t, s)
	if !kv("kvGet", "pin", nil).must(t, s).sensitive || kv("kvGet", "int", nil).must(t, s).sensitive {
		t.Error("a stored value does not keep whether it is sensitive")
	}

	_, err := kv("kvSet", "x", nil).run(t, s)
	wantFailure(t, err, plxerr.DBRecordInvalid, "validation")
	_, err = hostStep{name: "kvGet", input: pxl.Map{"key": int64(1)}}.run(t, s)
	wantFailure(t, err, plxerr.ActionValueInvalid, "validation")
	limit := s.rel.limits.Get(limits.DBKVBytes)
	kv("kvSet", "large", strings.Repeat("SECRET", int(limit)/12)).must(t, s)
	_, err = kv("kvSet", "larger", strings.Repeat("SECRET", int(limit)/12)).run(t, s)
	wantFailure(t, err, plxerr.DBLimitExceeded, "validation")
}

// Verifies: CHN-015.
// Plugins never see each other's entries or records; a collection of the app
// is shared.
func TestStoreIsolation_CHN_015(t *testing.T) {
	t.Parallel()
	h := hostWith(nil)
	s := hostSession(t, openProject(t, readTestProject(t, "db")), h, "list", sessionOptions{})
	other := otherPlugin(s)
	kv("kvSet", "k", "mine").must(t, s)
	for _, x := range []hostStep{{name: "kvGet", plugin: other}, {name: "kvGet", app: true}} {
		x.input = pxl.Map{"key": "k"}
		wantValue(t, "the entry of another", x.must(t, s).output, nil)
	}
	insert("labels", pxl.Map{"id": "l", "name": "Shared"}).must(t, s)
	insert("tasks", task("t", "Mine", 1)).must(t, s)
	for collection, n := range map[string]int{"labels": 1, "tasks": 0} {
		x := query(collection, nil)
		x.plugin = other
		if got := x.must(t, s).output.(pxl.List); len(got) != n {
			t.Errorf("another plugin sees %d records of %s", len(got), collection)
		}
	}
	x := query("tasks", nil)
	x.app = true
	_, err := x.run(t, s)
	wantFailure(t, err, plxerr.DBCollectionUnknown, "permission")
}

func insert(collection string, record pxl.Map) hostStep {
	return hostStep{name: "dbInsert", input: pxl.Map{"collection": collection, "record": record}}
}

func query(collection string, more pxl.Map) hostStep {
	x := hostStep{name: "dbQuery", input: pxl.Map{"collection": collection}}
	for k, v := range more {
		x.input[k] = v
	}
	return x
}

func task(id, title string, rank int64) pxl.Map {
	return pxl.Map{"id": id, "title": title, "done": rank%2 == 0, "rank": rank}
}

func titles(res actionResult) string {
	var out []string
	for _, r := range res.output.(pxl.List) {
		out = append(out, r.(pxl.Map)["title"].(string))
	}
	return strings.Join(out, " ")
}

// Verifies: CHN-015.
// The records of a collection behave as those of the device's database.
func TestRecords_CHN_015(t *testing.T) {
	t.Parallel()
	h := hostWith(nil)
	s := hostSession(t, openProject(t, readTestProject(t, "db")), h, "list", sessionOptions{})
	wantValue(t, "the key", insert("tasks", task("a", "A", 3)).must(t, s).output, "a")
	step := func(name string, input pxl.Map) hostStep {
		input["collection"] = "tasks"
		return hostStep{name: name, input: input}
	}
	step("dbUpdate", pxl.Map{"key": "a", "patch": pxl.Map{"note": "n", "rank": int64(4)}}).must(t, s)
	step("dbUpsert", pxl.Map{"key": "b", "record": pxl.Map{"title": "B", "done": true, "rank": int64(1), "note": nil}}).must(t, s)
	step("dbUpsert", pxl.Map{"key": "b", "record": task("b", "B2", 2)}).must(t, s)
	wantValue(t, "the records", query("tasks", nil).must(t, s).output, pxl.List{
		pxl.Map{"id": "a", "title": "A", "done": false, "rank": int64(4), "note": "n"},
		pxl.Map{"id": "b", "title": "B2", "done": true, "rank": int64(2), "note": nil},
	})
	step("dbDelete", pxl.Map{"key": "a"}).must(t, s)
	step("dbDelete", pxl.Map{"key": "a"}).must(t, s)
	if got := titles(query("tasks", nil).must(t, s)); got != "B2" {
		t.Errorf("left are %s", got)
	}
	for name, tc := range map[string]struct {
		step hostStep
		code plxerr.Code
		kind string
	}{
		"the key exists":        {insert("tasks", task("b", "SECRET", 1)), plxerr.DBKeyConflict, "validation"},
		"an unknown field":      {insert("tasks", pxl.Map{"SECRET": 1}), plxerr.DBRecordInvalid, "validation"},
		"a missing field":       {insert("tasks", pxl.Map{"id": "c"}), plxerr.DBRecordInvalid, "validation"},
		"another type":          {insert("tasks", pxl.Map{"id": "c", "title": pxl.List{"SECRET"}, "done": true, "rank": int64(1)}), plxerr.DBRecordInvalid, "validation"},
		"no record":             {step("dbInsert", pxl.Map{"record": "x"}), plxerr.ActionValueInvalid, "validation"},
		"too large":             {insert("tasks", task("c", strings.Repeat("SECRET", 20_000), 1)), plxerr.DBLimitExceeded, "validation"},
		"no such record":        {step("dbUpdate", pxl.Map{"key": "z", "patch": pxl.Map{}}), plxerr.DBRecordNotFound, "validation"},
		"a patch of the key":    {step("dbUpdate", pxl.Map{"key": "b", "patch": pxl.Map{"id": "z"}}), plxerr.DBRecordInvalid, "validation"},
		"a patch with null":     {step("dbUpdate", pxl.Map{"key": "b", "patch": pxl.Map{"title": nil}}), plxerr.DBRecordInvalid, "validation"},
		"another key":           {step("dbUpsert", pxl.Map{"key": "z", "record": task("b", "B", 1)}), plxerr.DBRecordInvalid, "validation"},
		"an unknown collection": {insert("gone", pxl.Map{}), plxerr.DBCollectionUnknown, "permission"},
	} {
		_, err := tc.step.run(t, s)
		t.Log(name)
		wantFailure(t, err, tc.code, tc.kind)
	}
}

// Verifies: CHN-015.
// A query filters, orders and pages as the device's does.
func TestQuery_CHN_015(t *testing.T) {
	t.Parallel()
	h := hostWith(nil)
	s := hostSession(t, openProject(t, readTestProject(t, "db")), h, "list", sessionOptions{})
	for i, title := range []string{"Echo", "Beta", "Alpha", "Delta", "Coda"} {
		insert("tasks", task(fmt.Sprint("t", i), title, int64(i%3))).must(t, s)
	}
	truth := &valueModel{kind: valueLiteral, literal: true}
	for name, tc := range map[string]struct {
		more  pxl.Map
		where *valueModel
		want  string
	}{
		"by key":               {nil, nil, "Echo Beta Alpha Delta Coda"},
		"ordered":              {pxl.Map{"orderBy": "title"}, nil, "Alpha Beta Coda Delta Echo"},
		"backwards":            {pxl.Map{"orderBy": "title", "descending": true}, nil, "Echo Delta Coda Beta Alpha"},
		"ties by key":          {pxl.Map{"orderBy": "rank"}, nil, "Echo Delta Beta Coda Alpha"},
		"ties backwards":       {pxl.Map{"orderBy": "rank", "descending": true}, nil, "Alpha Beta Coda Echo Delta"},
		"a page":               {pxl.Map{"orderBy": "title", "limit": int64(2), "offset": int64(1)}, nil, "Beta Coda"},
		"nothing":              {pxl.Map{"limit": int64(0)}, nil, ""},
		"a condition":          {pxl.Map{"limit": int64(1), "offset": int64(1)}, truth, "Beta"},
		"a condition not met":  {nil, &valueModel{kind: valueLiteral, literal: "true"}, ""},
		"beyond the last page": {pxl.Map{"offset": int64(9)}, nil, ""},
	} {
		x := query("tasks", tc.more)
		x.where = tc.where
		if got := titles(x.must(t, s)); got != tc.want {
			t.Errorf("%s: %s, want %s", name, got, tc.want)
		}
	}
	for name, more := range map[string]pxl.Map{
		"a negative limit":  {"limit": int64(-1)},
		"a negative offset": {"offset": int64(-1)},
		"an unknown field":  {"orderBy": "gone"},
	} {
		_, err := query("tasks", more).run(t, s)
		t.Log(name)
		wantFailure(t, err, plxerr.DBQueryInvalid, "validation")
	}
	_, err := query("tasks", pxl.Map{"limit": "x"}).run(t, s)
	wantFailure(t, err, plxerr.ActionValueInvalid, "validation")
	bad := query("tasks", nil)
	bad.where = &valueModel{kind: valueTranslation, name: "gone"}
	_, err = bad.run(t, s)
	wantFailure(t, err, plxerr.DBQueryInvalid, "validation")
	// `record` is in sight of the condition, with the types of the fields.
	seen := query("tasks", nil)
	seen.where = &valueModel{kind: valueObject, entries: []entryModel{{name: "x", value: truth}}}
	if got := titles(seen.must(t, s)); got != "" {
		t.Errorf("a condition that is no bool lets %s through", got)
	}
}

// Verifies: CHN-015.
// A database source shows the collection, and again what a step has written.
func TestDatabaseSource_CHN_015(t *testing.T) {
	t.Parallel()
	h := hostWith(nil)
	r := openProject(t, readTestProject(t, "db"))
	s := hostSession(t, r, h, "list", sessionOptions{})
	insert("tasks", task("a", "Two", 2)).must(t, s)
	insert("tasks", task("b", "One", 1)).must(t, s)
	loadAll(t, s)
	show := func(source string) string { return titles(actionResult{output: dataOf(s, source)["value"]}) }
	if all, open := show("tasks"), show("open"); all != "One Two" || open != "One" {
		t.Errorf("the sources show %q and %q", all, open)
	}
	if layer(s).reload(t.Context()) {
		t.Error("nothing was written")
	}
	insert("tasks", task("c", "Three", 3)).must(t, s)
	if !layer(s).reload(t.Context()) || show("open") != "One Three" {
		t.Errorf("after a write the source shows %q", show("open"))
	}
	if err := layer(s).save(); err != nil {
		t.Fatal(err)
	}
	back, err := restore(r, h, snapshotOf(t, s))
	if err != nil {
		t.Fatal(err)
	}
	back.loader = newLoader(back)
	if err := layer(back).resume(t.Context()); err != nil {
		t.Fatal(err)
	}
	wantValue(t, "the source after a snapshot", dataOf(back, "open"), dataOf(s, "open"))
	// What was written from a sensitive value is sensitive in the source too.
	x := insert("tasks", task("d", "SECRET", 5))
	x.sensitive = []string{"record"}
	x.must(t, s)
	layer(s).reload(t.Context())
	if !s.top().state.view().sensitivePath([]string{"data", "open", "value"}) || !query("tasks", nil).must(t, s).sensitive {
		t.Error("a record written from a sensitive value is not sensitive")
	}
	if err := layer(s).save(); err != nil || strings.Contains(string(snapshotOf(t, s)), "SECRET") {
		t.Errorf("the snapshot holds a sensitive record, or %v", err)
	}
}

// Verifies: CHN-015.
// A write that meets another one reads again and tries again, a bounded
// number of times.
func TestStoreConflicts_CHN_015(t *testing.T) {
	t.Parallel()
	h := hostWith(nil)
	store := newMemoryStore()
	h.store = store
	s := hostSession(t, openProject(t, readTestProject(t, "db")), h, "list", sessionOptions{})
	insert("tasks", task("a", "A", 1)).must(t, s)
	kv("kvSet", "k", "v").must(t, s)
	var collection string
	for name := range store.records {
		if strings.HasPrefix(name, "plugin.todo/") && name != "plugin.todo/kv" {
			collection = name
		}
	}
	// Another session writes ahead of the next n writes.
	interfere := func(collection, key string, n int, change func(json.RawMessage) json.RawMessage) {
		store.before = func() {
			if n > 0 {
				n--
				r := store.records[collection][key]
				r.Value = change(r.Value)
				if _, err := store.write(collection, r); err != nil {
					t.Error(err)
				}
			}
		}
	}
	same := func(v json.RawMessage) json.RawMessage { return v }
	note := func(v json.RawMessage) json.RawMessage {
		return json.RawMessage(strings.Replace(string(v), `"note":null`, `"note":"theirs"`, 1))
	}
	update := hostStep{name: "dbUpdate", input: pxl.Map{"collection": "tasks", "key": "a", "patch": pxl.Map{"title": "Mine"}}}
	interfere(collection, "a", 1, note)
	update.must(t, s)
	got := query("tasks", nil).must(t, s).output.(pxl.List)[0].(pxl.Map)
	if got["title"] != "Mine" || got["note"] != "theirs" {
		t.Errorf("two updates leave %v", got)
	}
	interfere("plugin.todo/kv", "k", storeAttempts-1, same)
	kv("kvSet", "k", "mine").must(t, s)
	for _, tc := range []struct {
		collection, key string
		step            hostStep
	}{
		{collection, "a", update},
		{"plugin.todo/kv", "k", kv("kvSet", "k", "SECRET")},
		{collection, "a", hostStep{name: "dbUpsert", input: pxl.Map{"collection": "tasks", "key": "a", "record": task("a", "SECRET", 1)}}},
	} {
		interfere(tc.collection, tc.key, 99, same)
		_, err := tc.step.run(t, s)
		wantFailure(t, err, plxerr.UserDataConflict, "custom")
	}
	store.before = nil
	store.err = errors.New("SECRET")
	_, err := kv("kvGet", "k", nil).run(t, s)
	wantFailure(t, err, plxerr.DBStoreFailed, "custom")
	store.err = plxerr.New(plxerr.UserDataQuotaExceeded, "SECRET")
	_, err = kv("kvRemove", "k", nil).run(t, s)
	wantFailure(t, err, plxerr.UserDataQuotaExceeded, "validation")
	h.store = nil
	_, err = kv("kvGet", "k", nil).run(t, s)
	wantFailure(t, err, plxerr.UserDataModeUnset, "custom")
}

// Verifies: CHN-015.
// A collection may hold no more records than its limit, and a record stored
// for an earlier version is brought to the current one.
func TestCollections_CHN_015(t *testing.T) {
	t.Parallel()
	h := hostWith(nil)
	store := newMemoryStore()
	h.store = store
	s := hostSession(t, openProject(t, readTestProject(t, "db")), h, "list", sessionOptions{})
	c := s.top().model.plugin.collections[0]
	name := "plugin.todo/" + c.id
	old := json.RawMessage(`{"n": 1, "r": {"id": "a", "name": "Old", "done": false, "rank": 1}}`)
	if _, err := store.write(name, Record{Key: "a", Value: old}); err != nil {
		t.Fatal(err)
	}
	if got := titles(query("tasks", nil).must(t, s)); got != "Old" {
		t.Errorf("the record of version 1 is %q", got)
	}
	set, err := s.rel.limits.Tighten(limits.DBCollectionRecords, limits.ScopePlugin, 2)
	if err != nil {
		t.Fatal(err)
	}
	s.rel.limits = set
	insert("tasks", task("b", "B", 1)).must(t, s)
	_, err = insert("tasks", task("c", "C", 1)).run(t, s)
	wantFailure(t, err, plxerr.DBLimitExceeded, "validation")
	if _, err := store.write(name, Record{Key: "x", Value: json.RawMessage(`"SECRET"`)}); err != nil {
		t.Fatal(err)
	}
	_, err = query("tasks", nil).run(t, s)
	wantFailure(t, err, plxerr.DBRecordInvalid, "validation")
}

func typesFor(t *testing.T, types map[string]pxl.TypeSpec) *pxl.Env {
	t.Helper()
	env, err := pxl.NewEnv(pxl.EnvSpec{Types: types})
	if err != nil {
		t.Fatal(err)
	}
	return env
}

func TestMigrate(t *testing.T) {
	t.Parallel()
	env := typesFor(t, nil)
	typ := func(expr string) *pxl.Type {
		x, err := env.ParseType(expr)
		if err != nil {
			t.Fatal(err)
		}
		return x
	}
	c := &collectionModel{version: 4, migrations: []collectionMigration{
		{from: 1, rename: map[string]string{"b": "a", "a": "b"}},
		{from: 2, drop: []string{"gone"}, rename: map[string]string{}},
		{from: 3, rename: map[string]string{}, reset: []string{"s", "i", "d", "o", "l", "m", "n", "at"}},
	}}
	for name, expr := range map[string]string{"s": "string", "i": "int", "d": "double", "o": "bool", "l": "list<int>", "m": "map<string,int>", "n": "string?", "at": "date"} {
		c.fields = append(c.fields, &collectionField{name: name, typ: typ(expr)})
	}
	got := c.migrate(map[string]any{"a": "1", "b": "2", "gone": true, "s": "x"}, 1)
	want := `{"a":"2","at":null,"b":"1","d":0.0,"i":0,"l":[],"m":{},"n":null,"o":false,"s":""}`
	if data := string(plainJSON(got)); data != want {
		t.Errorf("the record becomes %s", data)
	}
	if got := c.migrate(map[string]any{"a": "1", "s": "x"}, 4); len(got) != 2 {
		t.Errorf("a current record becomes %v", got)
	}
}

func TestFilter(t *testing.T) {
	t.Parallel()
	env := typesFor(t, nil)
	c := &collectionModel{key: "things"}
	for name, expr := range map[string]string{"s": "string", "i": "int", "d": "double", "o": "bool", "l": "list<int>", "n": "string?"} {
		typ, err := env.ParseType(expr)
		if err != nil {
			t.Fatal(err)
		}
		c.fields = append(c.fields, &collectionField{name: name, typ: typ})
	}
	row := map[string]any{"s": "Alpha", "i": json.Number("5"), "d": json.Number("2.5"), "o": true, "l": []any{json.Number("1")}, "n": nil}
	is := func(field, op string, v pxl.Value) pxl.Map { return pxl.Map{"field": field, "op": op, "value": v} }
	for name, tc := range map[string]struct {
		filter pxl.Value
		want   bool
	}{
		"eq": {is("s", "eq", "Alpha"), true}, "ne": {is("s", "ne", "Alpha"), false}, "eq null": {is("n", "eq", nil), true},
		"lt": {is("i", "lt", int64(5)), false}, "le": {is("i", "le", int64(5)), true}, "gt": {is("d", "gt", int64(2)), true}, "ge": {is("d", "ge", 2.6), false},
		"in": {is("i", "in", pxl.List{int64(1), int64(5)}), true}, "contains": {is("s", "contains", "ph"), true}, "startsWith": {is("s", "startsWith", "ph"), false},
		"isNull": {is("n", "isNull", nil), true}, "notNull": {is("n", "notNull", nil), false}, "null has no order": {is("n", "lt", "x"), false},
		"bool": {is("o", "gt", false), true}, "a list": {is("l", "eq", pxl.List{int64(1)}), true},
		"and": {pxl.Map{"and": pxl.List{is("s", "eq", "Alpha"), is("i", "eq", int64(1))}}, false},
		"or":  {pxl.Map{"or": pxl.List{is("s", "eq", "Beta"), is("i", "eq", int64(5))}}, true},
		"not": {pxl.Map{"not": is("s", "eq", "Alpha")}, false},
	} {
		f := readFilter(tc.filter)
		if err := f.check(c); err != nil {
			t.Errorf("%s: %v", name, err)
		}
		if got := f.matches(row); got != tc.want {
			t.Errorf("%s gives %v", name, got)
		}
	}
	for name, filter := range map[string]pxl.Value{
		"no object": "x", "an unknown field": is("z", "eq", "x"), "an unknown operator": is("s", "like", "x"), "another type": is("i", "eq", "SECRET"),
		"in without a list": is("i", "in", int64(1)), "no order": is("l", "lt", int64(1)), "contains in a number": is("i", "contains", "1"),
		"inside a group": pxl.Map{"or": pxl.List{is("z", "eq", "x")}}, "a double for an int": is("i", "eq", 1.5),
	} {
		t.Log(name)
		wantFailure(t, readFilter(filter).check(c), plxerr.DBQueryInvalid, "validation")
	}
	bound, err := readFilter(pxl.Map{"not": pxl.Map{"field": "s", "op": "eq", "param": "who"}}).bind(pxl.Map{"who": "Beta"})
	if err != nil || !bound.matches(row) {
		t.Errorf("a bound filter fails: %v", err)
	}
	_, err = readFilter(pxl.Map{"field": "s", "op": "eq", "param": "who"}).bind(pxl.Map{})
	wantFailure(t, err, plxerr.DBQueryInvalid, "validation")
}

func TestKeyOf(t *testing.T) {
	t.Parallel()
	for want, tc := range map[string]struct {
		keys []string
		row  map[string]any
	}{
		"a":       {[]string{"id"}, map[string]any{"id": "a"}},
		"5":       {[]string{"id"}, map[string]any{"id": json.Number("5")}},
		`["a",5]`: {[]string{"id", "n"}, map[string]any{"id": "a", "n": json.Number("5")}},
	} {
		o := &openCollection{collectionModel: &collectionModel{primaryKey: tc.keys}}
		if got, err := o.keyOf(tc.row); err != nil || got != want {
			t.Errorf("the key is %q (%v), want %q", got, err, want)
		}
	}
}

// Verifies: CHN-015.
// Persisted and secure entries come back in the next session of the person,
// and nothing sensitive is anywhere but in the store.
func TestPersistedState_CHN_015(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	store := newMemoryStore()
	open := func() *Session {
		h := hostWith(upstream())
		h.store = store
		s := hostSession(t, r, h, "tasks", sessionOptions{})
		loadAll(t, s)
		return s
	}
	s := open()
	e := s.top().state.view()
	for path, v := range map[string]pxl.Value{"app.visits": int64(4), "app.token": "SECRET-token", "app.chosen": "other"} {
		if err := e.write(path, v, false); err != nil {
			t.Fatal(err)
		}
	}
	layer(s).savePersisted(t.Context())
	if n := len(store.records["app/state"]); n != 2 {
		t.Fatalf("%d entries were stored", n)
	}
	before := store.records["app/state"]["app:01d0c450-6c00-7000-8000-000000000203"].Version
	layer(s).savePersisted(t.Context())
	if store.records["app/state"]["app:01d0c450-6c00-7000-8000-000000000203"].Version != before {
		t.Error("an entry that did not change was written")
	}
	next := open()
	for name, want := range map[string]pxl.Value{"visits": int64(4), "token": "SECRET-token", "chosen": "a/1"} {
		wantValue(t, name, next.app.values[name], want)
	}
	if len(next.app.takeChanges()) != 0 {
		t.Error("reading the stored state is a change")
	}
	// A restored session reads what its snapshot leaves out.
	back, err := restore(r, &fakeHost{store: store, call: answers(nil)}, snapshotOf(t, next))
	if err != nil {
		t.Fatal(err)
	}
	back.loader = newLoader(back)
	if err := layer(back).resume(t.Context()); err != nil {
		t.Fatal(err)
	}
	wantValue(t, "the restored token", back.app.values["token"], "SECRET-token")
	wantValue(t, "the restored visits", back.app.values["visits"], int64(4))
}

// Verifies: CHN-015.
// A changed type starts from its default, and a store that fails is reported
// and leaves the defaults.
func TestPersistedStateFailures_CHN_015(t *testing.T) {
	t.Parallel()
	const visits = "app:01d0c450-6c00-7000-8000-000000000203"
	r := openHostProject(t)
	fingerprint := r.app.state[slices.IndexFunc(r.app.state, func(d *stateModel) bool { return d.name == "visits" })].fingerprint
	for name, tc := range map[string]struct {
		stored string
		err    error
		want   pxl.Value
		code   plxerr.Code
	}{
		"kept":             {stored: `{"f": "` + fingerprint + `", "v": 9}`, want: int64(9)},
		"another type":     {stored: `{"f": "older", "v": "9"}`, want: int64(0)},
		"not readable":     {stored: `"SECRET"`, want: int64(0)},
		"not of the type":  {stored: `{"f": "` + fingerprint + `", "v": "SECRET"}`, want: int64(0), code: plxerr.StateMigrationFailed},
		"no store":         {err: errors.New("SECRET"), want: int64(0), code: plxerr.StateStoreUnavailable},
		"a store that has": {err: plxerr.New(plxerr.UserDataDelegateFailed, "SECRET"), want: int64(0), code: plxerr.StateStoreUnavailable},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			store := newMemoryStore()
			if _, err := store.write("app/state", Record{Key: visits, Value: json.RawMessage(tc.stored)}); err != nil {
				t.Fatal(err)
			}
			store.err = tc.err
			h := hostWith(nil)
			h.store = store
			s := hostSession(t, r, h, "tasks", sessionOptions{})
			layer(s).loadPersisted(t.Context(), s.app)
			wantValue(t, "visits", s.app.values["visits"], tc.want)
			problems := s.takeProblems()
			if tc.code == 0 {
				if len(problems) != 0 {
					t.Errorf("reported %v", problems)
				}
				return
			}
			if len(problems) != 1 || strings.Contains(fmt.Sprint(problems), "SECRET") {
				t.Fatalf("reported %v", problems)
			}
			wantCode(t, problems[0], tc.code)
			if tc.err != nil {
				s.app.set("visits", int64(1))
				layer(s).savePersisted(t.Context())
				wantCode(t, s.takeProblems()[0], plxerr.StateStoreUnavailable)
			}
		})
	}
}

func TestMapJSON(t *testing.T) {
	t.Parallel()
	env := typesFor(t, map[string]pxl.TypeSpec{"Colour": {Enum: []string{"red"}}, "Thing": {Fields: map[string]string{"a": "int", "b": "string?"}}})
	for _, tc := range []struct {
		typ, raw string
		want     pxl.Value
		ok       bool
	}{
		{"int", `3.0`, int64(3), true},
		{"int", `3.5`, nil, false},
		{"int", `9007199254740993`, int64(9007199254740993), true},
		{"double", `3`, 3.0, true},
		{"decimal", `3`, decimal.New(3, 0), true},
		{"decimal", `"1.10"`, decimal.New(110, 2), true},
		{"decimal", `1.1`, nil, false},
		{"money", `{"amount": "1.50", "currency": "ETB", "text": "x"}`, pxl.Money{Amount: decimal.New(150, 2), Currency: "ETB"}, true},
		{"string?", `null`, nil, true},
		{"string", `null`, nil, false},
		{"Colour", `"red"`, "red", true},
		{"Colour", `"blue"`, nil, false},
		{"map<string,int>", `{"SECRET": "x"}`, nil, false},
		{"map<string,int>", `{"a": 1}`, pxl.Map{"a": int64(1)}, true},
		{"list<Thing>", `[{"a": 1, "more": 2}]`, pxl.List{pxl.Map{"a": int64(1), "b": nil}}, true},
		{"list<Thing>", `{}`, nil, false},
		{"Thing", `[]`, nil, false},
		{"", `{"a": [1, 1.5, null, 1e400, true]}`, pxl.Map{"a": pxl.List{int64(1), 1.5, nil, nil, true}}, true},
	} {
		var typ *pxl.Type
		if tc.typ != "" {
			var err error
			if typ, err = env.ParseType(tc.typ); err != nil {
				t.Fatal(err)
			}
		}
		raw, ok := readJSON([]byte(tc.raw))
		if !ok {
			t.Fatalf("%s is not JSON", tc.raw)
		}
		got, err := mapJSON(typ, raw, "response")
		if (err == nil) != tc.ok || !sameValue(got, tc.want) {
			t.Errorf("%s as %s is %v (%v)", tc.raw, tc.typ, got, err)
		}
		if err != nil {
			wantFailure(t, err, plxerr.DataMappingFailed, "validation")
		}
	}
	if _, ok := readJSON([]byte(`1 2`)); ok {
		t.Error("two documents are one")
	}
}

func TestFieldKinds(t *testing.T) {
	t.Parallel()
	if persisted(&stateModel{persistence: fbs.PersistencePersisted}) {
		t.Error("an entry without a type is stored")
	}
	if fieldKindOf(nil) != fieldJSON {
		t.Error("an unknown type has an order")
	}
}
