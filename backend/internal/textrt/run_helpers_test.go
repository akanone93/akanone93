// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"io/fs"
	"slices"
	"strings"
	"testing"
	"testing/fstest"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// runHost has a clock the tests move and keeps what is emitted.
type runHost struct {
	Host
	now    time.Time
	events []Event
}

func (h *runHost) Now() time.Time                  { return h.now }
func (*runHost) NewID() string                     { return "session-1" }
func (h *runHost) Emit(_ context.Context, e Event) { h.events = append(h.events, e) }

// stage is a session of the graph project with fake actions: kvGet stands
// for any action with a result, biometricAuth for any that asks.
type stage struct {
	t      testing.TB
	s      *Session
	r      *graphRunner
	o      runnerOptions
	host   *runHost
	traces []RunTrace
	// calls are the keys kvGet was called with, script what it does.
	calls  []string
	keys   []string
	script map[string]func(ctx context.Context, c *actionCall) (actionResult, error)
	sleeps []time.Duration
	loads  []string
	// data is what the fake loader answers by source.
	data map[string]pxl.Value
}

// graphs is a project by its parts, all in the document format.
type graphs struct {
	// buttons are handlers on the home page, by the button's test ID.
	buttons map[string]string
	// pages add pages by key, flows add graphs by key; both are JSON objects.
	pages, flows map[string]string
	// home, plugin and app are fields that are put into those documents.
	home, plugin, app string
}

func docID(name string) string {
	sum := sha256.Sum256([]byte(name))
	return "01f0c450-6c00-7000-8000-" + hex.EncodeToString(sum[:6])
}

const homeExtras = `{
	"dataSources": [{"id": "01f0c450-6c00-7000-8000-000000000900", "name": "items", "type": "list<string>", "kind": "static", "config": {"value": ["a"]}, "mock": ["a"]}],
	"forms": [{"id": "01f0c450-6c00-7000-8000-000000000901", "name": "send", "fields": [
		{"name": "to", "type": "string", "initial": "", "validators": [{"kind": "required", "message": "Enter a name"}]},
		{"name": "pin", "type": "string", "initial": "", "sensitive": true}
	]}]
}`

func button(page, name, handler string) map[string]any {
	return map[string]any{
		"id": docID("button " + page + name), "type": "FilledButton", "testId": name,
		"events": map[string]any{"onPressed": json.RawMessage(handler)},
		"slots":  map[string]any{"child": map[string]any{"id": docID("text " + page + name), "type": "Text", "props": map[string]any{"data": name}}},
	}
}

func put(t testing.TB, doc map[string]any, fields string) {
	t.Helper()
	if fields == "" {
		return
	}
	for k, v := range parse[map[string]any](t, fields) {
		if list, ok := v.([]any); ok {
			if old, ok := doc[k].([]any); ok {
				v = slices.Concat(old, list)
			}
		}
		doc[k] = v
	}
}

func (g graphs) project(t testing.TB) fstest.MapFS {
	t.Helper()
	m := stateProject(t)
	editDoc(t, m, appFile, func(doc map[string]any) {
		put(t, doc, `{
			"state": [{"id": "01f0c450-6c00-7000-8000-000000000910", "name": "log", "type": "string", "default": ""}],
			"channels": {"ussd": {"userData": "plux", "appLink": "https://bank.example/app"}}
		}`)
		put(t, doc, g.app)
	})
	editDoc(t, m, "plugins/notes/actions/bump.graph.json", func(doc map[string]any) {
		doc["steps"].([]any)[3].(map[string]any)["channels"] = parse[map[string]any](t, `{"ussd": {"hide": true}}`)
	})
	editDoc(t, m, homeFile, func(doc map[string]any) {
		put(t, doc, homeExtras)
		put(t, doc, g.home)
		column := doc["root"].(map[string]any)["slots"].(map[string]any)["body"].(map[string]any)
		// What kvGet gives has the type of what is set.
		column["children"] = append(column["children"].([]any), button("", "types",
			steps(step("a", "kvSet", `{"key": "x", "value": "text"}`, `"next": "b"`), step("b", "kvSet", `{"key": "n", "value": 1}`))))
		for _, name := range sortedKeys(g.buttons) {
			column["children"] = append(column["children"].([]any), button("", name, g.buttons[name]))
		}
	})
	editDoc(t, m, pluginFile, func(doc map[string]any) {
		put(t, doc, `{"channels": {"ussd": {"enabled": true}}}`)
		put(t, doc, g.plugin)
		for _, key := range sortedKeys(g.pages) {
			doc["pages"] = append(doc["pages"].([]any), docID("page "+key))
		}
	})
	for key, text := range g.pages {
		page := map[string]any{
			"id": docID("page " + key), "key": key, "kind": "page", "pageKind": "screen", "route": key, "schemaVersion": "1.0.0", "title": key,
		}
		put(t, page, text)
		buttons, _ := page["buttons"].(map[string]any)
		delete(page, "buttons")
		children := []any{map[string]any{"id": docID("body " + key), "type": "Text", "props": map[string]any{"data": key}}}
		for _, name := range sortedKeys(buttons) {
			handler, err := json.Marshal(buttons[name])
			if err != nil {
				t.Fatal(err)
			}
			children = append(children, button(key, name, string(handler)))
		}
		page["root"] = map[string]any{"id": docID("root " + key), "type": "Column", "children": children}
		data, err := json.Marshal(page)
		if err != nil {
			t.Fatal(err)
		}
		m["plugins/notes/pages/"+key+".page.json"] = &fstest.MapFile{Data: data}
	}
	for key, text := range g.flows {
		flow := map[string]any{"id": docID("flow " + key), "key": key, "kind": "actionGraph", "schemaVersion": "1.0.0"}
		put(t, flow, text)
		data, err := json.Marshal(flow)
		if err != nil {
			t.Fatal(err)
		}
		m["plugins/notes/actions/"+key+".graph.json"] = &fstest.MapFile{Data: data}
	}
	return m
}

// graphRef is the reference to a graph of graphs.flows.
func graphRef(key string) string { return `{"$graph": "` + docID("flow "+key) + `"}` }

// steps is a handler with these steps; policy is put behind them.
func steps(list ...string) string { return `{"steps": [` + strings.Join(list, ",") + `]}` }

func policy(fields string, list ...string) string {
	return `{` + fields + `, "steps": [` + strings.Join(list, ",") + `]}`
}

// step is a step; more are its other members.
func step(id, action, input string, more ...string) string {
	return fmt.Sprintf(`{%s}`, strings.Join(append([]string{fmt.Sprintf(`"id": %q, "action": %q, "input": %s`, id, action, input)}, more...), ", "))
}

// say appends a text to app.log; expr is an expression of a string.
func say(id, expr string, more ...string) string {
	value, err := json.Marshal("app.log + " + expr)
	if err != nil {
		panic(err)
	}
	return step(id, "setState", `{"path": "app.log", "value": {"$expr": `+string(value)+`}}`, more...)
}

// kind is the kind of an error as a string, which the language has no
// conversion for.
func kind(expr string) string {
	out := `"?"`
	for _, name := range sortedKeys(errorKinds) {
		out = fmt.Sprintf("%s == %q ? %q : %s", expr, name, name, out)
	}
	return "(" + out + ")"
}

func file(text string) *fstest.MapFile { return &fstest.MapFile{Data: []byte(text)} }

func actionNamed(t testing.TB, name string) *registry.Action {
	t.Helper()
	for _, a := range actionsByID() {
		if a.Name == name {
			return a
		}
	}
	t.Fatalf("no action %s", name)
	return nil
}

func newStage(t testing.TB, g graphs, edits ...func(*Options, *runnerOptions)) *stage {
	t.Helper()
	return newStageOf(t, g.project(t), edits...)
}

func newStageOf(t testing.TB, project fs.FS, edits ...func(*Options, *runnerOptions)) *stage {
	t.Helper()
	o, ro := Options{Features: everyFeature}, runnerOptions{id: "test", values: true}
	for _, edit := range edits {
		edit(&o, &ro)
	}
	rel, err := openForTest(compile(t, project), o)
	if err != nil {
		t.Fatal(err)
	}
	return onStage(t, rel, ro, "home")
}

// onStage starts a session of a release on a page.
func onStage(t testing.TB, rel *Release, o runnerOptions, route string) *stage {
	t.Helper()
	st := &stage{
		t: t, o: o, host: &runHost{now: testHost{}.Now()}, data: map[string]pxl.Value{},
		script: map[string]func(context.Context, *actionCall) (actionResult, error){},
	}
	s, err := newSession(rel, st.host, sessionOptions{subject: "subject-1"})
	if err != nil {
		t.Fatal(err)
	}
	st.use(s)
	if err := st.r.open(t.Context(), st.page(route), nil, nil); err != nil {
		t.Fatal(err)
	}
	return st
}

// use gives a session its runner and the fakes.
func (st *stage) use(s *Session) {
	o := st.o
	o.tracer = func(r RunTrace) { st.traces = append(st.traces, r) }
	if o.sleep == nil {
		o.sleep = func(ctx context.Context, d time.Duration) error {
			st.sleeps = append(st.sleeps, d)
			st.host.now = st.host.now.Add(d)
			return ctx.Err()
		}
	}
	s.handlers = controlHandlers()
	s.handlers["kvGet"] = actionHandler{run: func(ctx context.Context, c *actionCall) (actionResult, error) {
		key, _ := c.input["key"].(string)
		st.calls, st.keys = append(st.calls, key), append(st.keys, c.key)
		if f := st.script[key]; f != nil {
			return f(ctx, c)
		}
		return actionResult{output: key, sensitive: c.anySensitive()}, nil
	}}
	s.handlers["biometricAuth"] = actionHandler{
		run: func(_ context.Context, c *actionCall) (actionResult, error) {
			reason, _ := c.input["reason"].(string)
			return actionResult{ask: &question{Kind: questionChoice, Title: reason, Choices: []string{"No", "Yes"}, Data: json.RawMessage(`{"n":1}`)}}, nil
		},
		answered: func(_ context.Context, c *actionCall, q question, a answer) (actionResult, error) {
			reason, _ := c.input["reason"].(string)
			st.calls, st.keys = append(st.calls, "answer "+reason), append(st.keys, c.key)
			switch {
			case a.cancelled:
				return actionResult{}, plxerr.New(plxerr.ActionCancelled, "the question was left")
			case string(q.Data) != `{"n":1}`:
				return actionResult{}, plxerr.New(plxerr.ActionValueInvalid, "the question lost its data")
			}
			return actionResult{output: a.choice == 1}, nil
		},
	}
	s.loader = st
	st.s, st.r = s, newRunner(s, o)
	s.runner = st.r
}

func (st *stage) load(_ context.Context, s *scopeState) {
	name, _ := st.r.scopeName(s)
	st.loads = append(st.loads, name)
	for source := range s.data {
		if v, ok := st.data[source]; ok {
			s.setData(source, pxl.Map{"value": v, "loading": false, "error": nil})
		}
	}
}

func (st *stage) page(route string) *pageModel {
	st.t.Helper()
	p, ok := st.s.rel.route(route)
	if !ok {
		st.t.Fatalf("no route %s", route)
	}
	return p
}

// press fires the handler of a button on the page on top.
func (st *stage) press(name string) { st.pressWith(name, nil, false) }

func (st *stage) pressWith(name string, event pxl.Value, sensitive bool) {
	st.t.Helper()
	top := st.s.top()
	st.r.fire(st.t.Context(), handlerOf(st.t, top.model.nodes, name), top.state.view(), event, sensitive)
}

func handlerOf(t testing.TB, nodes []*nodeModel, name string) *handlerModel {
	t.Helper()
	for _, n := range nodes {
		if n.testID == name {
			return n.handlers[0]
		}
	}
	t.Fatalf("no button %s", name)
	return nil
}

func (st *stage) log() string {
	s, _ := st.s.app.values["log"].(string)
	return s
}

func (st *stage) wantLog(want string) {
	st.t.Helper()
	if got := st.log(); got != want {
		st.t.Errorf("the graphs left %q, want %q", got, want)
	}
}

// wantProblems compares the codes that were reported since the last call.
func (st *stage) wantProblems(want ...plxerr.Code) {
	st.t.Helper()
	var got []plxerr.Code
	for _, err := range st.s.takeProblems() {
		code, _ := plxerr.CodeOf(err)
		got = append(got, code)
	}
	if fmt.Sprint(got) != fmt.Sprint(want) {
		st.t.Errorf("reported %v, want %v", got, want)
	}
}

func (st *stage) notices() []string {
	out := []string{}
	for _, n := range st.s.notices {
		out = append(out, n.Text)
	}
	return out
}

// move takes the session to another instance: into a snapshot and out again.
func (st *stage) move() {
	st.t.Helper()
	if err := st.r.save(); err != nil {
		st.t.Fatal(err)
	}
	data, err := st.s.Snapshot()
	if err != nil {
		st.t.Fatal(err)
	}
	s, err := restore(st.s.rel, st.host, data)
	if err != nil {
		st.t.Fatal(err)
	}
	st.use(s)
	if err := st.r.resume(); err != nil {
		st.t.Fatalf("%v: %s", err, s.parts[partRun])
	}
}

func failing(kind fbs.ErrorKind, code plxerr.Code) func(context.Context, *actionCall) (actionResult, error) {
	return func(context.Context, *actionCall) (actionResult, error) {
		return actionResult{}, &runFailure{kind: kind, code: code, message: "upstream"}
	}
}

// formState is the state of a form of a scope.
func (s *scopeState) formState(name string) pxl.Map {
	out, _ := s.values[name].(pxl.Map)
	return out
}
