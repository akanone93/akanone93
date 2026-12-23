// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"fmt"
	"reflect"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
)

// journey is a project whose one button uses every kind of path, wait and
// policy the runner has, and asks along the way.
func journey() graphs {
	return graphs{
		flows: map[string]string{
			"pay": `{"inputs": [{"name": "to", "type": "string"}], "output": "string", "steps": [
				{"id": "p", "action": "parallel", "input": {"lanes": ["l", "r"]}, "branches": {"l": "a", "r": "b"}, "next": "d"},
				{"id": "a", "action": "biometricAuth", "input": {"reason": {"$expr": "\"pay \" + params.to"}}, "next": "a2"},
				{"id": "a2", "action": "setState", "input": {"path": "app.log", "value": {"$expr": "app.log + params.to + (steps.a.output == true ? \" yes \" : \" no \")"}}},
				{"id": "b", "action": "openDialog", "input": {"route": "sheet", "params": {"n": 3}}, "next": "b2"},
				{"id": "b2", "action": "setState", "input": {"path": "app.log", "value": {"$expr": "app.log + \"sheet \" + string(steps.b.output ?? 0) + \" \""}}},
				{"id": "d", "action": "stop", "input": {"result": {"$expr": "params.to + \"!\""}}}]}`,
		},
		home: `{"triggers": {"watch": [{"path": "page.count", "handler": {"concurrency": "queue", "steps": [
			{"id": "a", "action": "setState", "input": {"path": "app.log", "value": {"$expr": "app.log + \"count \" + string(event) + \" \""}}}]}}],
			"onError": ` + steps(say("a", `"error " + event.message + " "`)) + `}}`,
		pages: map[string]string{"sheet": `{"result": "int",
			"params": [{"id": "01f0c450-6c00-7000-8000-000000000960", "name": "n", "type": "int", "required": true, "mock": 1}],
			"lifecycle": {"onEnter": ` + steps(say("a", `"enter "`, `"next": "b"`), step("b", "delay", `{"duration": 0}`)) + `, "onDispose": ` + steps(say("a", `"dispose "`)) + `},
			"buttons": {"yes": ` + steps(step("z", "biometricAuth", `{"reason": "Close?"}`, `"next": "a"`), step("a", "pop", `{"result": {"$expr": "params.n * 2"}}`)) + `}}`},
		buttons: map[string]string{
			"go": `{"steps": [
				{"id": "opt", "action": "patchState", "input": {"path": "plugin.draft", "patch": {"title": "draft"}, "optimistic": true}, "next": "each"},
				{"id": "each", "action": "forEach", "input": {"items": ["ann", "bob"]}, "branches": {"body": "pay"}, "next": "flaky"},
				{"id": "pay", "action": "callFlow", "input": {"flow": "pay", "input": {"to": {"$expr": "item"}}}, "next": "paid"},
				{"id": "paid", "action": "setState", "input": {"path": "app.log", "value": {"$expr": "app.log + (steps.pay.output ?? \"\") + string(index) + \" \""}}, "next": "count"},
				{"id": "count", "action": "setState", "input": {"path": "page.count", "value": {"$expr": "page.count + 1"}}},
				{"id": "flaky", "action": "kvGet", "input": {"key": "x"}, "retry": {"count": 2, "backoffMs": 100}, "next": "fail"},
				{"id": "fail", "action": "stop", "input": {"error": "the end"}}]}`,
		},
	}
}

// settle does one unit of work after another, and moves the session to
// another instance after those that hop names.
func (st *stage) settle(unit *int, hop func(int) bool) {
	st.t.Helper()
	for st.r.advance(st.t.Context()) {
		*unit++
		if hop(*unit) {
			st.move()
			st.r.begin()
		}
	}
	now := st.host.Now()
	for _, x := range st.r.stack {
		x.stop(now)
	}
}

// travel makes the journey and says how it ended.
func travel(t *testing.T, g graphs, hop func(int) bool) (st *stage, units int) {
	t.Helper()
	st = newStage(t, g)
	left := 2
	st.script["x"] = func(context.Context, *actionCall) (actionResult, error) {
		if left--; left >= 0 {
			return actionResult{}, &runFailure{kind: fbs.ErrorKindNetwork, code: plxerr.DataNetworkFailed, message: "down"}
		}
		return actionResult{output: "text"}, nil
	}
	begin := func(name string) {
		top := st.s.top()
		st.r.begin()
		st.r.now([]pending{{handler: handlerOf(t, top.model.nodes, name), env: top.state.view(), page: top, trigger: triggerEvent}})
	}
	begin("go")
	st.settle(&units, hop)
	for range 20 {
		switch q := st.r.asked(); {
		case q != nil:
			units++
			if hop(units) {
				st.move()
			}
			// As answer does, but one unit at a time.
			x := st.r.stack[len(st.r.stack)-1]
			q := *x.question
			x.question = nil
			st.r.begin()
			res, at, err := st.r.reply(t.Context(), x, x.top(), q, answer{choice: 1})
			st.r.took(t.Context(), x, x.top(), res, at, err)
		case len(st.r.stack) > 0:
			begin("yes")
		default:
			return st, units
		}
		st.settle(&units, hop)
	}
	t.Fatal("the journey does not end")
	return nil, 0
}

const journeyLog = "ann yes enter dispose sheet 6 ann!0 count 1 bob yes enter dispose sheet 6 bob!1 count 2 error stop: the end "

// A session that moves to another instance between any two steps ends as one
// that stays (CHN-011, CHN-012).
//
// Verifies: CHN-009, CHN-011.
func TestARunGoesOnAnywhere_CHN_009(t *testing.T) {
	t.Parallel()
	g := journey()
	stays, units := travel(t, g, func(int) bool { return false })
	stays.wantLog(journeyLog)
	if units < 40 {
		t.Fatalf("the journey has %d units", units)
	}
	check := func(t *testing.T, st *stage) {
		t.Helper()
		st.wantLog(stays.log())
		if !slices.Equal(st.calls, stays.calls) || !slices.Equal(st.keys, stays.keys) {
			t.Errorf("called %v with %v, want %v with %v", st.calls, st.keys, stays.calls, stays.keys)
		}
		if !slices.Equal(st.sleeps, stays.sleeps) {
			t.Errorf("waited %v, want %v", st.sleeps, stays.sleeps)
		}
		for i := range st.s.plugins {
			if !reflect.DeepEqual(st.s.plugins[i].values, stays.s.plugins[i].values) {
				t.Errorf("the plugin's state is %v", st.s.plugins[i].values)
			}
		}
		if got, want := executed(st.traces), executed(stays.traces); !slices.Equal(got, want) {
			t.Errorf("the traces say %v, want %v", got, want)
		}
	}
	for i := 1; i <= units; i += 3 {
		t.Run(fmt.Sprintf("after unit %d", i), func(t *testing.T) {
			t.Parallel()
			st, _ := travel(t, g, func(n int) bool { return n == i })
			check(t, st)
		})
	}
	t.Run("after every unit", func(t *testing.T) {
		t.Parallel()
		st, _ := travel(t, g, func(int) bool { return true })
		check(t, st)
	})
}

// executed lists the steps of the traces by run, however many parts a run
// came in.
func executed(traces []RunTrace) []string {
	byRun := map[string][]string{}
	for _, r := range traces {
		for _, s := range r.Steps {
			byRun[r.RunID] = append(byRun[r.RunID], fmt.Sprintf("%s:%s:%d", s.ID, s.Status, s.Attempts))
		}
		if r.Status != TraceWaiting {
			byRun[r.RunID] = append(byRun[r.RunID], fmt.Sprintf("%s %d", r.Status, r.StepsExecuted))
		}
	}
	out := make([]string, 0, len(byRun))
	for _, id := range sortedKeys(byRun) {
		out = append(out, id+" "+strings.Join(byRun[id], " "))
	}
	return out
}

// What is sensitive is not stored, and is null for the steps after the
// answer.
//
// Verifies: CHN-013, CHN-009.
func TestASnapshotHoldsNothingSensitive_CHN_013(t *testing.T) {
	t.Parallel()
	const secret = "s3cret-value"
	st := newStage(t, graphs{
		buttons: map[string]string{
			"go": steps(step("a", "kvGet", `{"key": {"$expr": "app.token"}}`, `"next": "b"`), step("b", "kvGet", `{"key": "x"}`, `"next": "e"`),
				step("e", "forEach", `{"items": {"$expr": "[app.token]"}}`, `"branches": {"body": "c"}`),
				step("c", "biometricAuth", `{"reason": "?"}`, `"next": "d"`), say("d", `(item == null ? "null" : "kept")`)),
		},
	})
	if err := st.s.app.view().write("app.token", secret, true); err != nil {
		t.Fatal(err)
	}
	handlerOf(t, st.s.top().model.nodes, "go").graph.steps[1].redact = []uint32{1}
	st.pressWith("go", secret, true)
	if st.r.asked() == nil {
		t.Fatal("it does not ask")
	}
	if err := st.r.save(); err != nil {
		t.Fatal(err)
	}
	if strings.Contains(string(st.s.parts[partRun]), secret) {
		t.Errorf("the snapshot holds the value: %s", st.s.parts[partRun])
	}
	st.move()
	st.r.answer(t.Context(), answer{choice: 1})
	st.wantLog("null")
	for _, r := range st.traces {
		if strings.Contains(fmt.Sprintf("%+v", r), secret) {
			t.Errorf("the trace holds the value: %+v", r)
		}
	}
}

// Verifies: CHN-012.
func TestValuesSurviveASnapshot_CHN_012(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{})
	ten, err := decimal.Parse("10.50")
	if err != nil {
		t.Fatal(err)
	}
	typed := map[string]any{
		"money": map[string]any{"amount": "10.50", "currency": "ETB"}, "date": "2026-03-14", "dateTime": "2026-03-14T06:30:00Z", "duration": json.Number("1500"), "color": "#FF0B6E4F",
	}
	values := pxl.Map{
		"null": nil, "bool": true, "int": int64(1) << 60, "double": 2.0, "small": 1e-9, "text": `<a & "b">`, "decimal": ten,
		"list": pxl.List{int64(1), pxl.List{}, pxl.Map{}}, "map": pxl.Map{"map": pxl.Map{"date": "not a date"}},
	}
	for _, name := range sortedKeys(typed) {
		v, err := st.r.loadTagged(map[string]any{name: typed[name]})
		if err != nil {
			t.Errorf("%s: %v", name, err)
			continue
		}
		values[name] = v
	}
	data, err := json.Marshal(saveValue(values))
	if err != nil {
		t.Fatal(err)
	}
	dec := json.NewDecoder(strings.NewReader(string(data)))
	dec.UseNumber()
	var raw any
	if err := dec.Decode(&raw); err != nil {
		t.Fatal(err)
	}
	got, err := st.r.loadValue(raw)
	if err != nil {
		t.Fatal(err)
	}
	for name, want := range values {
		if v := got.(pxl.Map)[name]; !sameValue(v, want) || reflect.TypeOf(v) != reflect.TypeOf(want) {
			t.Errorf("%s is %v (%T), want %v (%T)", name, v, v, want, want)
		}
	}
	for _, bad := range []any{
		map[string]any{},
		map[string]any{"a": 1, "b": 2},
		map[string]any{"gone": "x"},
		map[string]any{"map": "x"},
		map[string]any{"date": "x"},
		map[string]any{"money": nil},
		map[string]any{"map": map[string]any{"a": 7}},
		[]any{7},
		7, json.Number("1e999"), json.Number("99999999999999999999"),
	} {
		if _, err := st.r.loadValue(bad); err == nil {
			t.Errorf("%v was taken", bad)
		}
	}
}

// parkedRuns is a session with a run in every kind of wait.
func parkedRuns(t testing.TB) *stage {
	t.Helper()
	g := journey()
	st := newStage(t, g)
	st.press("go")
	st.r.answer(t.Context(), answer{choice: 1})
	st.press("yes")
	if st.r.asked() == nil || len(st.r.stack) != 2 {
		t.Fatalf("%d runs wait", len(st.r.stack))
	}
	if err := st.r.save(); err != nil {
		t.Fatal(err)
	}
	return st
}

// fresh gives a session with the same pages and nothing that runs.
func (st *stage) fresh(data []byte) *graphRunner {
	s := st.s
	s.handedOff, s.notices = nil, nil
	s.parts[partRun] = data
	o := st.o
	o.sleep = func(context.Context, time.Duration) error { return nil }
	st.r = newRunner(s, o)
	s.runner = st.r
	return st.r
}

// A snapshot that does not fit the release starts the session again; it
// never half works.
//
// Verifies: CHN-012, USSD-031.
func TestAForeignSnapshotIsRefused_CHN_012(t *testing.T) {
	t.Parallel()
	st := parkedRuns(t)
	good := string(st.s.parts[partRun])
	if err := st.fresh([]byte(good)).resume(); err != nil {
		t.Fatal(err)
	}
	for name, change := range map[string][2]string{
		"not JSON": {`{"v"`, `{v`}, "another format": {`{"v":1`, `{"v":2`}, "an unknown field": {`{"v":1`, `{"v":1,"w":1`}, "another order": {`{"v":1,"id":"test"`, `{"id":"test","v":1`},
		"no ID": {`"id":"test"`, `"id":""`}, "white space": {`{"v":1`, `{ "v":1`}, "an unknown graph": {`"graph":"`, `"graph":"x`}, "an unknown step": {`"step":"each"`, `"step":"gone"`},
		"an unknown plugin": {`"plugin":"notes"`, `"plugin":"gone"`}, "a page that is not open": {`"page":1`, `"page":7`}, "a scope that is not open": {`"scope":"plugin/`, `"scope":"plugin/x`},
		"a frame of another kind": {`"kind":"item"`, `"kind":"graph"`}, "no first frame": {`"kind":"graph"`, `"kind":"lane"`}, "a negative count": {`"executed":`, `"executed":-`},
		"an unreadable value": {`"items":["bob"]`, `"items":[{"date":"x"}]`}, "a record of nothing": {`"records":{`, `"records":{"gone":{},`},
		"a wait without a page": {`"wait":{"page":1}`, `"wait":{"page":-1}`}, "a lane that is not there": {`"start":"pay"`, `"start":"gone"`},
	} {
		if !strings.Contains(good, change[0]) {
			t.Errorf("%s: the snapshot has no %s", name, change[0])
			continue
		}
		err := st.fresh([]byte(strings.Replace(good, change[0], change[1], 1))).resume()
		if code, _ := plxerr.CodeOf(err); code != plxerr.TextSessionUnknown {
			t.Errorf("%s: %v", name, err)
		}
	}
	if err := st.fresh([]byte(good + "{}")).resume(); err == nil {
		t.Error("what follows the runs was taken")
	}
	r := st.fresh(nil)
	delete(st.s.parts, partRun)
	if err := r.resume(); err != nil || r.asked() != nil {
		t.Errorf("a session without runs: %v", err)
	}
}

// The error an owner handles, a run of the app and one inside a component
// are stored as well.
//
// Verifies: CHN-009, ACT-020.
func TestEveryRunIsStored_CHN_009(t *testing.T) {
	t.Parallel()
	ask := func(id string) string { return step(id, "biometricAuth", `{"reason": "?"}`, `"next": "`+id+`2"`) }
	g := graphs{
		plugin:  `{"triggers": {"onError": ` + steps(ask("p"), step("p2", "stop", `{"error": "not here"}`)) + `}}`,
		app:     `{"triggers": {"onError": ` + steps(ask("q"), say("q2", `"app " + event.message + " " + string(event.status ?? 0)`)) + `}}`,
		buttons: map[string]string{"go": steps(step("a", "kvGet", `{"key": "x"}`))},
	}
	st := newStage(t, g)
	st.script["x"] = func(context.Context, *actionCall) (actionResult, error) {
		return actionResult{}, &runFailure{kind: fbs.ErrorKindHttp, code: plxerr.DataHTTPError, message: "refused", own: "LIMIT", status: 409, messageKey: "k"}
	}
	st.press("go")
	for range 2 {
		st.move()
		if st.r.asked() == nil {
			t.Fatal("it does not ask")
		}
		st.r.answer(t.Context(), answer{choice: 1})
	}
	st.wantLog("app refused 409")
	if got := st.notices(); len(got) != 0 {
		t.Errorf("the person reads %q", got)
	}
}

// Verifies: CHN-009.
func TestARunOfAComponentIsStored_CHN_009(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"go": steps(step("a", "biometricAuth", `{"reason": "?"}`, `"next": "b"`), say("b", `"x"`)),
	}})
	home := st.s.top()
	model, ok := home.model.plugin.component(tallyID)
	if !ok {
		t.Fatal("no tally")
	}
	in, err := home.component("node", model, home.state.view(), pxl.Map{"label": "Taps", "hidden": "s3cret"}, map[string]bool{"hidden": true})
	if err != nil {
		t.Fatal(err)
	}
	// The run is in a row of a list in the component, and changes its state.
	env := in.view().withSensitive("row", pxl.Map{"n": int64(4)}, nil).withSensitive("pin", "s3cret", whole(true))
	st.r.fire(t.Context(), handlerOf(t, home.model.nodes, "go"), env, nil, false)
	x := st.r.stack[0]
	x.undo = append(x.undo, change{scope: in, path: "taps", value: int64(3)}, change{scope: home.state, path: "label", value: "s3cret", sensitive: true})
	st.move()
	if strings.Contains(string(st.s.parts[partRun]), "s3cret") {
		t.Error("the snapshot holds a sensitive value")
	}
	x = st.r.stack[0]
	if len(x.undo) != 1 || x.env.component == nil || x.undo[0].scope != x.env.component {
		t.Fatalf("the run is %+v", x)
	}
	for name, want := range map[string]pxl.Value{"row": pxl.Map{"n": int64(4)}, "pin": nil, "props": pxl.Map{"label": "Taps", "hidden": nil}} {
		if root := x.env.added(name); root == nil || !sameValue(root.value, want) {
			t.Errorf("%s is %+v, want %v", name, root, want)
		}
	}
	st.r.cancel(x)
	if got := st.s.top().components["node"].state.values["taps"]; got != int64(3) {
		t.Errorf("the change was not undone: %v", got)
	}
}

// FuzzResume reads any bytes as the runs of a snapshot: they are refused
// with PLX-4500, or they run to an end.
//
// Verifies: CHN-012.
func FuzzResume_CHN_012(f *testing.F) {
	st := parkedRuns(f)
	good := string(st.s.parts[partRun])
	f.Add([]byte(good))
	f.Add([]byte(strings.Replace(good, `"again":true,`, "", 1)))
	f.Add([]byte(`{"v":1,"id":"a","runs":0}`))
	f.Add([]byte(`{"v":1,"id":"a","runs":0,"handoff":{"page":"` + detailID + `"},"notices":[{"text":"a"}]}`))
	whole, err := st.s.Snapshot()
	if err != nil {
		f.Fatal(err)
	}
	f.Fuzz(func(t *testing.T, data []byte) {
		s, err := restore(st.s.rel, st.host, whole)
		if err != nil {
			t.Fatal(err)
		}
		at := &stage{t: t, o: st.o, host: st.host}
		at.use(s)
		r := at.fresh(data)
		if err := r.resume(); err != nil {
			if code, _ := plxerr.CodeOf(err); code != plxerr.TextSessionUnknown {
				t.Fatalf("refused with %v", err)
			}
			return
		}
		for range 5 {
			r.answer(t.Context(), answer{choice: 1})
			r.back(t.Context())
		}
	})
}
