// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

var updateView = flag.Bool("update-view", false, "write the golden files of the view")

type (
	obj = map[string]any
	arr = []any
)

func expr(text string) obj { return obj{"$expr": text} }

// w is a node; the maps after its props add events, slots, children and
// what else a node has.
func w(typ string, props obj, more ...obj) obj {
	out := obj{"type": typ}
	if len(props) > 0 {
		out["props"] = props
	}
	for _, m := range more {
		for k, v := range m {
			inner, isMap := v.(obj)
			if have, ok := out[k].(obj); ok && isMap {
				for name, x := range inner {
					have[name] = x
				}
				continue
			}
			out[k] = v
		}
	}
	return out
}

func kids(nodes ...any) obj         { return obj{"children": nodes} }
func slot(name string, n any) obj   { return obj{"slots": obj{name: n}} }
func on(event string, s ...any) obj { return obj{"events": obj{event: obj{"steps": s}}} }
func ussd(settings obj) obj         { return obj{"channels": obj{"ussd": settings}} }
func label(text string) obj         { return slot("child", txt(text)) }
func txt(text any) obj              { return w("Text", obj{"data": text}) }
func column(nodes ...any) obj       { return w("Column", nil, kids(nodes...)) }
func says(text any) obj {
	return obj{"action": "showSnackbar", "id": "say", "input": obj{"message": text}}
}

func goesNext() obj {
	return obj{"action": "navigate", "id": "go", "input": obj{"route": "next"}}
}

func set(path string, value any) obj {
	return obj{"action": "setState", "id": "write", "input": obj{"path": path, "value": value}}
}

// writes stores what the widget sends, as Studio's bindings do.
func writes(event, path string) obj { return on(event, set(path, expr("event"))) }

// writesText is writes for an event whose text may be absent.
func writesText(event, path string) obj { return on(event, set(path, expr(`event ?? ""`))) }

func submitThen(then ...any) obj {
	steps := arr{obj{"action": "submitForm", "id": "submit", "input": obj{"form": "send"}}}
	if len(then) > 0 {
		steps[0].(obj)["onSuccess"] = then[0].(obj)["id"]
	}
	return on("onPressed", append(steps, then...)...)
}

// testPage is a page of a test, with a second page `next` below its route.
type testPage struct {
	root                      obj
	state, forms, dataSources arr
	title                     any
	channels                  obj
	components                []obj
	experiment                obj
	appChannel, app           obj
	types                     arr
	raw                       bool // Compile without the channel.
}

// ids gives every node, state entry, form and component an ID in the order
// of the document.
type ids struct{ next int }

func (g *ids) assign(v any, inFields bool) {
	switch x := v.(type) {
	case arr:
		for _, item := range x {
			g.assign(item, inFields)
		}
	case obj:
		_, typed := x["type"]
		_, component := x["component"]
		_, fields := x["fields"]
		if _, has := x["id"]; !has && !inFields && (typed || fields || component) {
			g.next++
			x["id"] = fmt.Sprintf("01f0c450-6c00-7000-8000-0000000a%04x", g.next)
		}
		for _, key := range []string{"root", "children", "slots", "channels", "state", "forms", "variants", "control", "alternative", "ussd"} {
			g.assign(x[key], false)
		}
		if key := "slots"; x[key] != nil && !inFields {
			if slots, ok := x[key].(obj); ok {
				for _, name := range keysInOrder(slots) {
					g.assign(slots[name], false)
				}
			}
		}
		if variants, ok := x["variants"].(obj); ok {
			for _, name := range keysInOrder(variants) {
				g.assign(variants[name], false)
			}
		}
	}
}

func keysInOrder(m obj) []string {
	marks := pxl.Map{}
	for k := range m {
		marks[k] = true
	}
	return sortedNames(marks)
}

const nextPage = `{"id": "01f0c450-6c00-7000-8000-000000000900", "key": "next", "kind": "page", "pageKind": "screen", "route": "next",
	"schemaVersion": "1.0.0", "title": "Next page", "root": {"id": "01f0c450-6c00-7000-8000-000000000901", "type": "Text", "props": {"data": "You are here"}}}`

// project is an app with one plugin, which has the page and the page next.
func (p testPage) project(t testing.TB) fstest.MapFS {
	t.Helper()
	m, g := fstest.MapFS{}, &ids{}
	put := func(name string, doc any) {
		data, err := json.Marshal(doc)
		if err != nil {
			t.Fatal(err)
		}
		// A copy, so that a node may be used twice in a test.
		fresh := parse[obj](t, string(data))
		g.assign(fresh, false)
		if data, err = json.Marshal(fresh); err != nil {
			t.Fatal(err)
		}
		m[name] = &fstest.MapFile{Data: data}
	}
	doc := obj{
		"id": detailID, "key": "detail", "kind": "page", "pageKind": "screen", "route": "detail", "schemaVersion": "1.0.0",
		"title": "Test page", "root": p.root,
	}
	if p.title != nil {
		doc["title"] = p.title
	}
	for k, v := range map[string]arr{"state": p.state, "forms": p.forms, "dataSources": p.dataSources} {
		if v != nil {
			doc[k] = v
		}
	}
	if p.channels != nil {
		doc["channels"] = p.channels
	}
	theme, err := os.ReadFile(filepath.Join("..", "..", "..", "schema", "testdata", "documents", "state", "theme.json"))
	if err != nil {
		t.Fatal(err)
	}
	m["theme.json"] = &fstest.MapFile{Data: theme}
	put(detailFile, doc)
	for _, c := range p.components {
		put(fmt.Sprintf("plugins/notes/components/%s.component.json", c["key"]), c)
	}
	if p.experiment != nil {
		put(fmt.Sprintf("experiments/%s.experiment.json", p.experiment["key"]), p.experiment)
	}
	put("plugins/notes/pages/next.page.json", parse[obj](t, nextPage))
	const pluginID = "01f0c450-6c00-7000-8000-000000000503"
	app := obj{
		"id": "01f0c450-6c00-7000-8000-000000000501", "kind": "app", "key": "test", "name": "Test", "schemaVersion": "1.0.0",
		"minRuntimeVersion": "0.6.0", "defaultLocale": "en", "supportedLocales": arr{"en", "am"}, "entryRoute": "detail",
		"plugins": arr{"notes"}, "environments": arr{obj{"key": "production", "name": "Production"}}, "securityProfile": "standard",
		"icon": obj{"monogram": obj{"text": "T", "background": "#0B6E4F"}}, "theme": "01f0c450-6c00-7000-8000-000000000502",
		"sync": obj{"activation": "atSafePoint", "startup": obj{"mode": "useCacheThenSync"}},
	}
	plugin := obj{
		"id": pluginID, "kind": "plugin", "key": "notes", "name": "Notes", "schemaVersion": "1.0.0", "team": "test",
		"icon":      obj{"monogram": obj{"text": "N", "background": "#0B6E4F"}},
		"entryPage": detailID, "pages": arr{detailID, "01f0c450-6c00-7000-8000-000000000900"},
	}
	if !p.raw {
		settings := p.appChannel
		if settings == nil {
			settings = obj{}
		}
		app["channels"] = obj{"ussd": settings}
		plugin["channels"] = obj{"ussd": obj{"enabled": true, "label": "Notes"}}
	}
	if p.types != nil {
		plugin["types"] = p.types
	}
	for k, v := range p.app {
		app[k] = v
	}
	put(appFile, app)
	put(pluginFile, plugin)
	return m
}

func (p testPage) release(t testing.TB) *Release {
	t.Helper()
	res := compiler.Compile(p.project(t), compiler.DefaultOptions())
	if res.App == nil {
		for _, d := range res.Diagnostics {
			if text := d.String(); strings.Contains(text, ": error ") {
				t.Log(text)
			}
		}
		t.Fatal("the test page does not compile")
	}
	src := Source{App: Bundle{Hash: res.App.Hash, Data: res.App.Data}, Sequence: 7, Environment: "production"}
	for _, b := range res.Plugins {
		src.Plugins = append(src.Plugins, Bundle{Key: b.Key, Hash: b.Hash, Data: b.Data})
	}
	start := Open
	if p.raw {
		start = openForTest
	}
	r, err := start(src, Options{Features: everyFeature})
	if err != nil {
		t.Fatal(err)
	}
	return r
}

// viewHost checks the PIN 1234.
type viewHost struct {
	testHost
}

func (viewHost) VerifyPIN(_ context.Context, secret string) (Identity, error) {
	if secret == "0000" {
		return Identity{}, errors.New("the core banking system does not answer")
	}
	return Identity{Authenticated: secret == "1234"}, nil
}

// testRunner runs the few actions the view depends on, as the runner does.
type testRunner struct {
	t testing.TB
	s *Session
	// fired are the payloads of the events, in order.
	fired   []string
	waiting *question
	// fails makes a submitted form fail.
	fails   bool
	answers []string
}

func (r *testRunner) open(_ context.Context, p *pageModel, params pxl.Map, sensitive map[string]bool) error {
	_, err := r.s.push(p, params, sensitive)
	return err
}

func (r *testRunner) back(context.Context) bool { return len(r.s.pages) > 1 && r.s.pop() }
func (r *testRunner) asked() *question          { return r.waiting }

func (r *testRunner) answer(_ context.Context, a answer) {
	r.answers = append(r.answers, fmt.Sprintf("cancelled=%v choice=%d secret=%d", a.cancelled, a.choice, len(a.secret)))
	r.waiting = nil
}

func (r *testRunner) fire(ctx context.Context, h *handlerModel, env evalEnv, event pxl.Value, sensitive bool) {
	r.t.Helper()
	payload := "secret"
	if !sensitive {
		data, err := json.Marshal(jsonOf(event))
		if err != nil {
			r.t.Error(err)
		}
		payload = string(data)
	}
	r.fired = append(r.fired, payload)
	env = env.with("event", event)
	for at := 0; at >= 0 && at < len(h.graph.steps); {
		st := h.graph.steps[at]
		at = r.step(ctx, st, env, sensitive)
	}
}

func (r *testRunner) step(ctx context.Context, st *stepModel, env evalEnv, sensitive bool) int {
	input := func(action, name string) pxl.Value {
		a, _ := registry.LookupAction(action)
		in, _ := a.Input(name)
		v, err := eval(propOf(st.input, in.ID), env)
		if err != nil {
			r.t.Errorf("input %s of %s: %v", name, action, err)
		}
		return v
	}
	is := func(name string) bool { a, _ := registry.LookupAction(name); return a.ID == st.action }
	switch {
	case is("setState"):
		if err := env.write(input("setState", "path").(string), input("setState", "value"), sensitive); err != nil {
			r.t.Errorf("setState: %v", err)
		}
	case is("showSnackbar"):
		text, _ := input("showSnackbar", "message").(string)
		r.s.notices = append(r.s.notices, notice{Text: text})
	case is("navigate"):
		pg, ok := r.s.rel.route(input("navigate", "route").(string))
		if !ok {
			r.t.Error("no such route")
			return -1
		}
		if err := r.open(ctx, pg, pxl.Map{}, nil); err != nil {
			r.t.Error(err)
		}
	case is("submitForm"):
		name := input("submitForm", "form").(string)
		st1 := env.scope("component")
		if st1 == nil || st1.form(name) == nil {
			st1 = env.scope("page")
		}
		f := st1.form(name)
		if errs := r.s.submitErrors(st1, f); len(errs) > 0 {
			return st.onError
		}
		if r.fails {
			st1.setForm(f, pxl.Map{formStatus: "failed"})
			return st.onError
		}
		st1.setForm(f, pxl.Map{formStatus: "succeeded"})
	case is("stop"):
		return -1
	default:
		r.t.Errorf("the test runner has no action %d", st.action)
	}
	if st.onSuccess >= 0 {
		return st.onSuccess
	}
	return st.next
}

// player shows screens and replies to them.
type player struct {
	t testing.TB
	s *Session
	r *testRunner
	h Host
	// again takes a snapshot after every screen and goes on from it.
	again bool
	now   screen.Screen
}

func play(t testing.TB, rel *Release, o sessionOptions) *player {
	t.Helper()
	h := viewHost{}
	s, err := newSession(rel, h, o)
	if err != nil {
		t.Fatal(err)
	}
	p := &player{t: t, s: s, h: h, r: &testRunner{t: t, s: s}}
	s.runner = p.r
	pg, ok := rel.route("detail")
	if !ok {
		t.Fatal("no test page")
	}
	if _, err := s.push(pg, pxl.Map{}, nil); err != nil {
		t.Fatal(err)
	}
	p.show()
	return p
}

func (p *player) show() {
	p.t.Helper()
	now, err := p.s.screen()
	if err != nil {
		p.t.Fatal(err)
	}
	p.now = now
	if !p.again {
		return
	}
	p.restore()
}

// restore goes on from the snapshot, as the next instance does.
func (p *player) restore() {
	p.t.Helper()
	data, err := p.s.Snapshot()
	if err != nil {
		p.t.Fatal(err)
	}
	s, err := restore(p.s.rel, p.h, data)
	if err != nil {
		p.t.Fatal(err)
	}
	s.runner, p.r.s = p.r, s
	s.notices = p.s.notices // The runner keeps these in its part.
	p.s = s
}

func (p *player) reply(r screen.Reply) screen.Screen {
	p.t.Helper()
	if err := p.s.reply(context.Background(), r); err != nil {
		p.t.Fatal(err)
	}
	p.show()
	return p.now
}

func (p *player) typed(text string) screen.Screen {
	p.t.Helper()
	return p.reply(screen.Reply{Kind: screen.ReplyText, Text: text})
}

// choose picks an option by its label.
func (p *player) choose(label string) {
	p.t.Helper()
	if p.now.Prompt != nil {
		for i, c := range p.now.Prompt.Choices {
			if c.Label == label {
				p.reply(screen.Reply{Kind: screen.ReplyChoice, Index: i})
				return
			}
		}
	}
	p.t.Fatalf("no option %q on\n%s", label, drawn(p.now))
}

// drawn writes a screen as the golden files have it.
func drawn(s screen.Screen) string {
	out := obj{}
	put := func(key string, v any, yes bool) {
		if yes {
			out[key] = v
		}
	}
	put("title", s.Title, s.Title != "")
	put("error", s.Error, s.Error != "")
	body := arr{}
	for _, b := range s.Body {
		body = append(body, map[screen.BlockKind]string{screen.BlockHeading: "# ", screen.BlockItem: "- ", screen.BlockNotice: "! "}[b.Kind]+b.Text)
	}
	put("body", body, len(body) > 0)
	put("back", true, s.CanBack)
	if q := s.Prompt; q != nil {
		kind := map[screen.PromptKind]string{screen.PromptChoice: "choice", screen.PromptInput: "input", screen.PromptSecret: "secret"}[q.Kind]
		prompt := kind
		for _, part := range []string{q.Input, q.Label, q.Hint} {
			prompt += "|" + part
		}
		if q.Optional {
			prompt += "|optional"
		}
		out["prompt"] = prompt
		choices := arr{}
		for _, c := range q.Choices {
			choices = append(choices, c.Label+map[bool]string{true: " *"}[c.Selected])
		}
		put("choices", choices, len(choices) > 0)
	}
	data, err := json.MarshalIndent(out, "", "  ")
	if err != nil {
		return err.Error()
	}
	return string(data)
}

// golden compares screens and events with testdata/view/<name>.json.
func golden(t *testing.T, name string, got any) {
	t.Helper()
	data, err := json.MarshalIndent(got, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	data = append(data, '\n')
	file := filepath.Join("testdata", "view", name+".json")
	if *updateView {
		if err := os.WriteFile(file, data, 0o600); err != nil {
			t.Fatal(err)
		}
		return
	}
	want, err := os.ReadFile(file)
	if err != nil {
		t.Fatal(err)
	}
	if string(want) != string(data) {
		t.Errorf("%s differs; run with -update-view to see how\n%s", file, data)
	}
}

func texts(s screen.Screen) string {
	var out []string
	for _, b := range s.Body {
		out = append(out, b.Text)
	}
	return strings.Join(out, "|")
}

func labels(s screen.Screen) string {
	if s.Prompt == nil {
		return ""
	}
	var out []string
	for _, c := range s.Prompt.Choices {
		out = append(out, c.Label)
	}
	return strings.Join(out, "|")
}
