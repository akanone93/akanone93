// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"cmp"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// fakeHost records what the session asks for and answers from its script.
type fakeHost struct {
	testHost
	calls       []Call
	invocations []Invocation
	sms         []TemplateSMS
	approved    []Transaction
	store       Store

	call    func(Call) (Response, error)
	invoke  func(Invocation) (json.RawMessage, error)
	smsErr  error
	verify  func(secret string) (Identity, error)
	approve func(t Transaction, secret string) (Approval, error)
	ids     int
}

func (h *fakeHost) Call(_ context.Context, c Call) (Response, error) {
	h.calls = append(h.calls, c)
	return h.call(c)
}

func (h *fakeHost) Invoke(_ context.Context, i Invocation) (json.RawMessage, error) {
	h.invocations = append(h.invocations, i)
	return h.invoke(i)
}

func (h *fakeHost) SendSMS(_ context.Context, m TemplateSMS) error {
	h.sms = append(h.sms, m)
	return h.smsErr
}

func (h *fakeHost) VerifyPIN(_ context.Context, secret string) (Identity, error) {
	return h.verify(secret)
}

func (h *fakeHost) Approve(_ context.Context, t Transaction, secret string) (Approval, error) {
	h.approved = append(h.approved, t)
	return h.approve(t, secret)
}

func (h *fakeHost) Store() Store { return h.store }

func (*fakeHost) Emit(context.Context, Event) {}

func (h *fakeHost) NewID() string {
	h.ids++
	return fmt.Sprintf("id-%d", h.ids)
}

// configHost also reads live values.
type configHost struct {
	*fakeHost
	values map[string]ConfigValue
	err    error
}

func (h configHost) ReadConfig(_ context.Context, key string) (ConfigValue, error) {
	return h.values[key], h.err
}

// memoryStore is a user-data store with the contract of Store. before runs
// ahead of each write, so that a test can write in between.
type memoryStore struct {
	records map[string]map[string]Record
	before  func()
	err     error
}

func newMemoryStore() *memoryStore { return &memoryStore{records: map[string]map[string]Record{}} }

func (m *memoryStore) Get(_ context.Context, collection, key string) (Record, error) {
	return m.records[collection][key], m.err
}

func (m *memoryStore) Put(_ context.Context, collection string, r Record) (int64, error) {
	if m.before != nil {
		m.before()
	}
	if m.err != nil {
		return 0, m.err
	}
	return m.write(collection, r)
}

func (m *memoryStore) write(collection string, r Record) (int64, error) {
	if m.records[collection][r.Key].Version != r.Version {
		return 0, plxerr.New(plxerr.UserDataConflict, "the record was changed")
	}
	if m.records[collection] == nil {
		m.records[collection] = map[string]Record{}
	}
	r.Version++
	m.records[collection][r.Key] = r
	return r.Version, nil
}

func (m *memoryStore) Delete(_ context.Context, collection, key string, version int64) error {
	if m.err != nil {
		return m.err
	}
	if was, ok := m.records[collection][key]; ok && was.Version != version {
		return plxerr.New(plxerr.UserDataConflict, "the record was changed")
	}
	delete(m.records[collection], key)
	return nil
}

func (m *memoryStore) List(_ context.Context, collection, after string, limit int) ([]Record, error) {
	var out []Record
	for _, r := range m.records[collection] {
		if r.Key > after {
			out = append(out, r)
		}
	}
	slices.SortFunc(out, func(a, b Record) int { return cmp.Compare(a.Key, b.Key) })
	return out[:min(limit, len(out))], m.err
}

// readTestProject reads a project of the schema's test data.
func readTestProject(t testing.TB, name string) fstest.MapFS {
	t.Helper()
	dir := os.DirFS(filepath.Join("..", "..", "..", "schema", "testdata", "documents", name))
	m := fstest.MapFS{}
	err := fs.WalkDir(dir, ".", func(p string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		data, err := fs.ReadFile(dir, p)
		m[p] = &fstest.MapFile{Data: data}
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	return m
}

const (
	shopFile  = "plugins/shop/plugin.json"
	tasksFile = "plugins/shop/pages/tasks.page.json"
	shopID    = "01d0c450-6c00-7000-8000-000000000003"
)

// The sources of the tests, beside those of the conformance project. Each
// has a kind or a rule of its own.
const hostSources = `[
	{"id": "01d0c450-6c00-7000-8000-000000000101", "name": "fixed", "kind": "static", "type": "int", "config": {"value": 7}, "mock": 7},
	{"id": "01d0c450-6c00-7000-8000-000000000102", "name": "item", "kind": "rest", "type": "Task", "mock": {"id": "1", "title": "x", "done": false}, "config": {
		"baseUrl": "apiBaseUrl", "path": "/tasks/{id}", "params": {"id": {"$expr": "app.chosen"}, "tags": {"$expr": "[\"a b\", \"c\"]"}, "none": {"$expr": "user.tier"}}}},
	{"id": "01d0c450-6c00-7000-8000-000000000103", "name": "first", "kind": "rest", "type": "string", "mock": "x", "config": {
		"baseUrl": "apiBaseUrl", "path": "/first", "params": {"n": {"$expr": "data.fixed.value ?? 0"}}, "select": "list.1.name"}},
	{"id": "01d0c450-6c00-7000-8000-000000000105", "name": "strict", "kind": "rest", "type": "int", "mock": 1, "requiresAssurance": "AL2", "route": "plux", "config": {"baseUrl": "apiBaseUrl", "path": "/strict"}},
	{"id": "01d0c450-6c00-7000-8000-000000000106", "name": "payments", "kind": "rest", "type": "int", "mock": 1, "route": "plux", "transaction": {"amount": "/amount", "currency": "/currency", "payee": "/payee"}, "config": {
		"baseUrl": "apiBaseUrl", "path": "/limit", "auth": true,
		"operations": {"pay": {"method": "POST", "path": "/pay", "input": "Payment", "output": "Receipt", "select": "receipt"}, "note": {"method": "GET", "path": "/note", "output": "Receipt"}}}},
	{"id": "01d0c450-6c00-7000-8000-000000000107", "name": "secretly", "kind": "rest", "type": "Holder", "mock": {"name": "x", "account": "1"}, "config": {"baseUrl": "apiBaseUrl", "path": "/holder"}},
	{"id": "01d0c450-6c00-7000-8000-000000000108", "name": "score", "kind": "function", "type": "int", "mock": 1, "config": {"function": "shop.score", "params": {"id": "a/1"}, "select": "score"}}
]`

const hostTypes = `[
	{"name": "Payment", "fields": [{"name": "amount", "type": "string"}, {"name": "currency", "type": "string"}, {"name": "payee", "type": "string"}, {"name": "memo", "type": "string?"}]},
	{"name": "Receipt", "fields": [{"name": "ref", "type": "string"}, {"name": "at", "type": "dateTime?"}, {"name": "fee", "type": "decimal"}]},
	{"name": "Holder", "fields": [{"name": "name", "type": "string"}, {"name": "account", "type": "string", "sensitive": true}]}
]`

const hostState = `[
	{"id": "01d0c450-6c00-7000-8000-000000000201", "name": "chosen", "type": "string", "default": "a/1"},
	{"id": "01d0c450-6c00-7000-8000-000000000202", "name": "note", "type": "string", "default": ""},
	{"id": "01d0c450-6c00-7000-8000-000000000203", "name": "visits", "type": "int", "default": 0, "persistence": "persisted"},
	{"id": "01d0c450-6c00-7000-8000-000000000204", "name": "token", "type": "string", "default": "", "persistence": "secure", "sensitive": true},
	{"id": "01d0c450-6c00-7000-8000-000000000205", "name": "wide", "type": "bool", "computed": {"$expr": "flags.wide"}}
]`

const hostTemplates = `[{"id": "01d0c450-6c00-7000-8000-000000000301", "key": "receipt",
	"params": [{"id": "01d0c450-6c00-7000-8000-000000000302", "name": "ref", "type": "string", "required": true}, {"id": "01d0c450-6c00-7000-8000-000000000303", "name": "count", "type": "int", "default": 1}],
	"text": {"$expr": "\"Receipt \" + params.ref + \" x\" + string(params.count)"}}]`

// hostProject is the data project with a source of every kind, a
// transaction, state that is kept, flags and a template.
func hostProject(t testing.TB) fstest.MapFS {
	t.Helper()
	m := readTestProject(t, "data")
	add := func(doc map[string]any, name, items string) {
		was, _ := doc[name].([]any)
		doc[name] = append(was, parse[[]any](t, items)...)
	}
	editDoc(t, m, appFile, func(doc map[string]any) {
		doc["minRuntimeVersion"] = "0.6.0"
		doc["supportedLocales"] = []any{"en", "am-ET"}
		doc["userContext"] = parse[[]any](t, `[{"name": "tier", "type": "string?"}]`)
		doc["flags"] = parse[[]any](t, `[{"name": "wide", "type": "bool", "default": false}, {"name": "share", "type": "double", "default": 0.5}, {"name": "rows", "type": "int", "default": 3}, {"name": "greeting", "type": "string", "default": "Hi"}]`)
		doc["channels"] = parse[map[string]any](t, `{"ussd": {}}`)
		add(doc, "types", hostTypes)
		add(doc, "state", hostState)
	})
	editDoc(t, m, shopFile, func(doc map[string]any) {
		add(doc, "dataSources", hostSources)
		add(doc, "smsTemplates", hostTemplates)
		may := doc["capabilities"].(map[string]any)
		may["messaging"] = []any{"sms"}
		may["functions"] = parse[[]any](t, `[{"id": "01d0c450-6c00-7000-8000-000000000401", "function": "shop.score"}]`)
	})
	return m
}

// openHostProject opens the project above. The compiler does not write which
// fields of a type are sensitive, so the test says it here as the bundle's
// format has it.
func openHostProject(t testing.TB) *Release {
	t.Helper()
	r := openProject(t, hostProject(t))
	r.app.sensitiveFields["Holder"] = map[string]bool{"account": true}
	return r
}

func openProject(t testing.TB, m fs.FS) *Release {
	t.Helper()
	r, err := openForTest(compile(t, m), Options{Features: everyFeature})
	if err != nil {
		t.Fatal(err)
	}
	return r
}

// answers is a gateway that answers by data source and operation.
func answers(m map[string]string) func(Call) (Response, error) {
	return func(c Call) (Response, error) {
		name := c.DataSource
		if c.Operation != "" {
			name += "." + c.Operation
		}
		body, ok := m[name]
		if !ok {
			return Response{Status: 404, Body: []byte(`{"detail": "SECRET-body"}`)}, nil
		}
		return Response{Status: 200, Body: []byte(body)}, nil
	}
}

func signedIn() Identity { return Identity{Authenticated: true} }

// hostSession starts a session with its data layer and a page open. Nothing
// is loaded yet.
func hostSession(t testing.TB, r *Release, h Host, route string, o sessionOptions) *Session {
	t.Helper()
	s, err := newSession(r, h, o)
	if err != nil {
		t.Fatal(err)
	}
	s.loader, s.handlers = newLoader(s), hostHandlers()
	p, ok := r.route(route)
	if !ok {
		t.Fatalf("no page %s", route)
	}
	if _, err := s.push(p, nil, nil); err != nil {
		t.Fatal(err)
	}
	return s
}

func layer(s *Session) *dataLoader { return s.loader.(*dataLoader) }

func loadAll(t testing.TB, s *Session) {
	t.Helper()
	for _, sc := range layer(s).inSight() {
		s.loader.load(t.Context(), sc)
	}
}

// hostStep is one execution of an action on the page on top.
type hostStep struct {
	name      string
	input     pxl.Map
	sensitive []string
	key       string
	where     *valueModel
	branches  []string
	plugin    *pluginModel
	// app runs the step in a graph of the app.
	app bool
}

func (x hostStep) call(s *Session) *actionCall {
	c := &actionCall{
		session: s, action: &registry.Action{Name: x.name}, step: &stepModel{id: x.name}, env: s.top().state.view(),
		plugin: s.top().model.plugin, input: x.input, sensitive: map[string]bool{}, key: cmp.Or(x.key, "key-1"),
		raw: func(name string) *valueModel {
			if name == "where" {
				return x.where
			}
			return nil
		},
	}
	if x.plugin != nil {
		c.plugin = x.plugin
	}
	if x.app {
		c.plugin = nil
	}
	for _, n := range x.sensitive {
		c.sensitive[n] = true
	}
	for i, b := range x.branches {
		c.step.branches = append(c.step.branches, branchModel{name: b, step: i})
	}
	return c
}

func (x hostStep) run(t testing.TB, s *Session) (actionResult, error) {
	t.Helper()
	h, ok := s.handlers[x.name]
	if !ok {
		t.Fatalf("no handler for %s", x.name)
	}
	return h.run(t.Context(), x.call(s))
}

// must runs a step that has to succeed.
func (x hostStep) must(t testing.TB, s *Session) actionResult {
	t.Helper()
	res, err := x.run(t, s)
	if err != nil {
		t.Fatalf("%s: %v", x.name, err)
	}
	return res
}

func (x hostStep) answer(t testing.TB, s *Session, q *question, a answer) (actionResult, error) {
	t.Helper()
	if q == nil {
		t.Fatalf("%s asked nothing", x.name)
	}
	// A question is written down between two replies.
	data, err := json.Marshal(q)
	if err != nil {
		t.Fatal(err)
	}
	return s.handlers[x.name].answered(t.Context(), x.call(s), parse[question](t, string(data)), a)
}

// wantFailure checks the code and the kind of a step's error, and that it
// says nothing it should not.
func wantFailure(t testing.TB, err error, code plxerr.Code, kind string) {
	t.Helper()
	wantCode(t, err, code)
	var e *plxerr.Error
	if !errors.As(err, &e) || e.Details[detailKind] != kind {
		t.Errorf("error %v is not of the kind %q", err, kind)
	}
	if text := fmt.Sprintf("%v %+v %#v", err, err, e); strings.Contains(text, "SECRET") {
		t.Error("the error shows a secret")
	}
}

func dataOf(s *Session, source string) pxl.Map {
	m, _ := s.top().state.view().read([]string{"data", source}).(pxl.Map)
	return m
}

func wantValue(t testing.TB, what string, got, want pxl.Value) {
	t.Helper()
	if !sameValue(got, want) {
		t.Errorf("%s is %v, want %v", what, got, want)
	}
}
