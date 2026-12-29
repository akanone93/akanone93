// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"fmt"
	"slices"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// wantEach presses every button on its own and compares what it left.
func (st *stage) wantEach(want map[string]string) {
	st.t.Helper()
	for _, name := range sortedKeys(want) {
		if err := st.s.app.view().reset("app.log"); err != nil {
			st.t.Fatal(err)
		}
		st.press(name)
		if got := st.log(); got != want[name] {
			st.t.Errorf("%s left %q, want %q", name, got, want[name])
		}
	}
}

// Verifies: ACT-005, CHN-009.
func TestLoopsAndLanes_ACT_005(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"items": steps(step("a", "forEach", `{"items": ["x", "y"]}`, `"branches": {"body": "b"}`, `"next": "d"`),
			say("b", `item + string(index)`, `"next": "c"`), say("c", `","`), say("d", `"end"`)),
		"none":   steps(step("a", "forEach", `{"items": []}`, `"branches": {"body": "b"}`, `"next": "c"`), say("b", `"never"`), say("c", `"end"`)),
		"nobody": steps(step("a", "forEach", `{"items": [1, 2]}`, `"next": "c"`), say("c", `"end"`)),
		"body-fails": steps(step("a", "forEach", `{"items": [1, 2, 3]}`, `"branches": {"body": "b"}`, `"next": "never"`, `"onError": "d"`),
			say("b", `string(item)`, `"next": "c"`), step("c", "condition", `{"when": {"$expr": "item == 2"}}`, `"branches": {"then": "f"}`),
			step("f", "stop", `{"error": "two"}`), say("never", `"never"`), say("d", `steps.a.error.message + "/" + (steps.f.error?.message ?? "")`)),
		"body-stops": steps(step("a", "forEach", `{"items": [1, 2, 3]}`, `"branches": {"body": "b"}`, `"next": "never"`),
			say("b", `string(item)`, `"next": "c"`), step("c", "stop", `{}`), say("never", `"never"`)),
		"nested": steps(step("a", "forEach", `{"items": ["x", "y"]}`, `"branches": {"body": "b"}`, `"next": "z"`),
			step("b", "forEach", `{"items": [1, 2]}`, `"branches": {"body": "c"}`, `"next": "d"`), say("c", `string(item)`), say("d", `item + ","`), say("z", `"end"`)),
		"lanes": steps(step("a", "parallel", `{"lanes": ["one", "two", "gone"]}`, `"branches": {"one": "b", "two": "c"}`, `"next": "d"`),
			say("b", `"1"`), say("c", `"2"`), say("d", `"end"`)),
		"a-lane-fails": steps(step("a", "parallel", `{"lanes": ["one", "two"]}`, `"branches": {"one": "b", "two": "c"}`, `"onError": "d"`),
			step("b", "stop", `{"error": "one"}`), say("c", `"never"`), say("d", `steps.a.error.message`)),
		"a-lane-stops": steps(step("a", "parallel", `{"lanes": ["one", "two"]}`, `"branches": {"one": "b", "two": "c"}`, `"next": "d"`),
			step("b", "stop", `{}`), say("c", `"never"`), say("d", `"never"`)),
	}})
	st.wantEach(map[string]string{
		"items": "x0,y1,end", "none": "end", "nobody": "end", "body-fails": "12stop: two/stop: two", "body-stops": "1", "nested": "12x,12y,end",
		"lanes": "12end", "a-lane-fails": "stop: one", "a-lane-stops": "",
	})
	st.wantProblems()
}

var flows = map[string]string{
	"add": `{"inputs": [{"name": "by", "type": "int"}], "output": "int", "steps": [
		{"id": "a", "action": "setState", "input": {"path": "app.counter", "value": {"$expr": "app.counter + params.by"}}, "next": "b"},
		{"id": "b", "action": "stop", "input": {"result": {"$expr": "app.counter"}}}]}`,
	"broken": `{"steps": [{"id": "a", "action": "stop", "input": {"error": "inside"}}]}`,
	"silent": `{"steps": [{"id": "a", "action": "delay", "input": {"duration": 0}}]}`,
	"outer": `{"output": "int", "steps": [
		{"id": "a", "action": "callFlow", "input": {"flow": "add", "input": {"by": 10}}, "next": "b"},
		{"id": "b", "action": "stop", "input": {"result": {"$expr": "(steps.a.output ?? 0) + 1000"}}}]}`,
}

// Verifies: ACT-061.
func TestFlowsReturnTheirResult_ACT_061(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{flows: flows, buttons: map[string]string{
		"result": steps(step("a", "callFlow", `{"flow": "add", "input": {"by": 2}}`, `"next": "b"`), say("b", `string(steps.a.output ?? 0)`)),
		"nested": steps(step("a", "callFlow", `{"flow": "outer"}`, `"next": "b"`), say("b", `string(steps.a.output ?? 0)`)),
		"broken": steps(step("a", "callFlow", `{"flow": "broken"}`, `"onError": "b"`), say("b", `steps.a.error.message`)),
		"silent": steps(step("a", "callFlow", `{"flow": "silent"}`, `"next": "b"`), say("b", `"after"`)),
		"retried": steps(step("a", "callFlow", `{"flow": "broken"}`, `"retry": {"count": 2, "backoffMs": 1, "on": ["custom"]}`, `"onError": "b"`),
			say("b", `"gave up"`)),
	}})
	st.wantEach(map[string]string{"broken": "stop: inside", "nested": "1010", "result": "12", "retried": "gave up", "silent": "after"})
	st.wantProblems()
	if len(st.sleeps) != 3 { // Two attempts more, and the delay of the flow.
		t.Errorf("waited %v", st.sleeps)
	}
	a := handlerOf(t, st.s.top().model.nodes, "silent").graph.steps[0]
	for i := range a.input {
		if a.input[i].value.literal == "silent" {
			a.input[i].value = &valueModel{kind: a.input[i].value.kind, literal: "gone/silent"}
		}
	}
	st.press("silent")
	st.wantProblems(plxerr.FlowNotFound)
}

// Every structural action in every other one, with a step before and after:
// each has to go on where it was.
//
// Verifies: CHN-009, ACT-061.
func TestStructuralActionsNest_CHN_009(t *testing.T) {
	t.Parallel()
	kinds := []string{actionForEach, actionParallel, actionCallFlow}
	// wrap gives the steps that run the step `<id>x` inside a structural one,
	// twice for a loop and a parallel.
	structural := func(kind, id, inside string, more ...string) string {
		switch kind {
		case actionForEach:
			return step(id, kind, `{"items": [1, 2]}`, append(more, `"branches": {"body": "`+inside+`"}`)...)
		case actionParallel:
			return step(id, kind, `{"lanes": ["l", "r"]}`, append(more, `"branches": {"l": "`+inside+`", "r": "`+inside+`2"}`)...)
		default:
			return step(id, kind, `{"flow": "`+inside+`"}`, more...)
		}
	}
	for _, outer := range kinds {
		for _, inner := range kinds {
			t.Run(outer+" of "+inner, func(t *testing.T) {
				t.Parallel()
				leaf := func(id string) string { return step(id, "biometricAuth", `{"reason": "`+id+`"}`, `"next": "`+id+`s"`) }
				leaves := []string{leaf("leaf"), say("leafs", `"i"`), leaf("leaf2"), say("leaf2s", `"j"`)}
				body := func(id string) []string {
					return []string{structural(inner, id, "leaf", `"next": "`+id+`s"`), say(id+"s", `"o"`)}
				}
				g := graphs{flows: map[string]string{}, buttons: map[string]string{}}
				main := []string{structural(outer, "main", "body", `"next": "end"`), say("end", `"."`)}
				middle := body("body")
				if outer == actionParallel {
					middle = append(middle, body("body2")...)
				}
				if inner == actionCallFlow {
					g.flows["leaf"] = steps(leaves[:2]...)
				} else {
					if inner == actionForEach {
						leaves = leaves[:2]
					}
					middle = append(middle, leaves...)
				}
				if outer == actionCallFlow {
					g.flows["body"] = steps(middle...)
				} else {
					main = append(main, middle...)
				}
				g.buttons["go"] = steps(main...)
				in := map[string]string{actionForEach: "iio", actionParallel: "ijo", actionCallFlow: "io"}[inner]
				want := in + in + "."
				if outer == actionCallFlow {
					want = in + "."
				}
				for _, moves := range []bool{false, true} {
					st := newStage(t, g)
					st.press("go")
					for n := 0; st.r.asked() != nil; n++ {
						if moves {
							st.move()
						}
						if n > 20 {
							t.Fatal("it asks for ever")
						}
						st.r.answer(t.Context(), answer{choice: 1})
					}
					st.wantLog(want)
					st.wantProblems()
				}
			})
		}
	}
}

// Verifies: CHN-004, CHN-011.
func TestADelayFitsTheReply_CHN_004(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"go":  steps(step("a", "delay", `{"duration": {"$expr": "duration(5000)"}}`, `"next": "b"`), say("b", `"after"`)),
		"bad": steps(step("a", "delay", `{"duration": {"$expr": "duration(0 - 1)"}}`, `"onError": "b"`), say("b", kind("steps.a.error.kind"))),
	}})
	st.press("go")
	if want := []time.Duration{5 * time.Second}; !slices.Equal(st.sleeps, want) {
		t.Errorf("waited %v", st.sleeps)
	}
	ctx, cancel := context.WithTimeout(t.Context(), 2*time.Second)
	defer cancel()
	top := st.s.top()
	st.r.fire(ctx, handlerOf(t, top.model.nodes, "go"), top.state.view(), nil, false)
	if len(st.sleeps) != 1 {
		t.Errorf("waited %v although the reply has two seconds", st.sleeps)
	}
	if last := st.traces[len(st.traces)-1]; last.Steps[0].Note == "" || last.Status != TraceOK {
		t.Errorf("the trace is %+v", last)
	}
	st.press("bad")
	st.wantLog("afteraftervalidation")
}

const badge = `{"events": [{"name": "onOther"}, {"name": "onHit", "payload": "int"}], "exported": true,
	"id": "01f0c450-6c00-7000-8000-000000000920", "key": "badge", "kind": "component", "name": "Badge", "schemaVersion": "1.0.0", "version": 1,
	"root": {"id": "01f0c450-6c00-7000-8000-000000000921", "type": "FilledButton", "testId": "hit",
		"events": {"onPressed": {"steps": [{"id": "a", "action": "emitEvent", "input": {"event": "onHit", "payload": 7}, "next": "b"},
			{"id": "b", "action": "setState", "input": {"path": "app.log", "value": {"$expr": "app.log + \"badge \""}}, "next": "c"},
			{"id": "c", "action": "emitEvent", "input": {"event": "onOther"}}]}},
		"slots": {"child": {"id": "01f0c450-6c00-7000-8000-000000000922", "type": "Text", "props": {"data": "hit"}}}}}`

// The event of a component runs the handler its page has for it, after the
// step that emits it.
//
// Verifies: SCH-030, CHN-009.
func TestAComponentTellsItsPage_SCH_030(t *testing.T) {
	t.Parallel()
	g := graphs{pages: map[string]string{"host": `{}`}, buttons: map[string]string{
		"page": steps(step("a", "stop", `{}`)),
	}}
	m := g.project(t)
	m["plugins/notes/components/badge.component.json"] = file(badge)
	editDoc(t, m, "plugins/notes/pages/host.page.json", func(doc map[string]any) {
		doc["root"].(map[string]any)["children"] = parse[[]any](t, `[{"id": "01f0c450-6c00-7000-8000-000000000923",
			"component": {"id": "01f0c450-6c00-7000-8000-000000000920", "version": 1},
			"events": {"onHit": {"steps": [{"id": "a", "action": "setState", "input": {"path": "app.log", "value": {"$expr": "app.log + \"page \" + string(event) + \" \""}}}]}}}]`)
	})
	st := newStageOf(t, m)
	if err := st.r.open(t.Context(), st.page("host"), nil, nil); err != nil {
		t.Fatal(err)
	}
	top := st.s.top()
	if _, err := st.s.screen(); err != nil {
		t.Fatal(err)
	}
	if len(top.components) != 1 {
		t.Fatalf("the page shows %d components", len(top.components))
	}
	in := top.components[sortedKeys(top.components)[0]]
	st.r.fire(t.Context(), handlerOf(t, in.model.nodes, "hit"), in.state.view(), nil, false)
	st.wantLog("page 7 badge ")
	st.wantProblems()
}

// Verifies: ACT-002.
func TestTriggersWatchStateAndData_ACT_002(t *testing.T) {
	t.Parallel()
	home := `{"triggers": {
		"watch": [{"path": "page.count", "handler": ` + steps(say("w", `"count " + string(event) + " "`)) + `},
			{"path": "app.counter", "handler": ` + steps(say("w", `"counter " + string(event) + " "`)) + `}],
		"dataSources": {"items": {"onLoaded": ` + steps(say("w", `"loaded " + string(size(event)) + " "`)) + `, "onFailed": ` + steps(say("w", `"failed " + event.message + " "`)) + `}}
	}}`
	st := newStage(t, graphs{home: home, buttons: map[string]string{
		"go": steps(step("a", "setState", `{"path": "page.count", "value": 1}`, `"next": "b"`), say("b", `"b "`, `"next": "c"`),
			step("c", "setState", `{"path": "app.counter", "value": 2}`, `"next": "d"`), step("d", "setState", `{"path": "page.count", "value": 1}`)),
	}})
	st.wantLog("")
	st.press("go")
	st.wantLog("count 1 b counter 2 ")
	page := st.s.top().state
	page.setData("items", pxl.Map{"value": nil, "loading": true, "error": nil})
	st.r.fire(t.Context(), nil, evalEnv{}, nil, false)
	page.setData("items", pxl.Map{"value": pxl.List{"a", "b"}, "loading": false, "error": nil})
	st.r.fire(t.Context(), nil, evalEnv{}, nil, false)
	page.setData("items", pxl.Map{"value": nil, "loading": false, "error": pxl.Map{"kind": "network", "message": "down"}})
	// What a person typed has its triggers run before the graph of the key.
	if err := page.view().write("page.count", int64(5), false); err != nil {
		t.Fatal(err)
	}
	st.press("go")
	st.wantLog("count 1 b counter 2 loaded 2 count 5 failed down count 1 b ")
	st.wantProblems()
}

// A run ends with its page: no step runs after the one that closed it, and
// what the run changed for the time being is undone. A run whose last step
// closes the page has ended well, and one that is detached goes on until it
// would have to ask.
//
// Verifies: ACT-004.
func TestARunEndsWithItsPage_ACT_004(t *testing.T) {
	t.Parallel()
	const leaves = `{"route": "next", "mode": "clearAndPush"}`
	patch := step("p", "patchState", `{"path": "plugin.draft", "patch": {"title": "new"}, "optimistic": true}`, `"next": "a"`)
	ask := step("c", "biometricAuth", `{"reason": "?"}`, `"next": "d"`)
	for name, tc := range map[string]struct {
		graph, log, title string
		status            TraceStatus
	}{
		"more steps": {
			steps(patch, step("a", "navigate", leaves, `"next": "b"`), say("b", `"never"`)), "", "old", TraceCancelled,
		},
		"the last step": {steps(patch, step("a", "navigate", leaves)), "", "new", TraceOK},
		"detached": {
			policy(`"detached": true`, step("a", "navigate", leaves, `"next": "b"`), say("b", `"still "`, `"next": "c"`), ask, say("d", `"never"`)),
			"still ", "old", TraceCancelled,
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			st := newStage(t, graphs{pages: map[string]string{"next": `{}`}, buttons: map[string]string{"go": tc.graph}})
			plugin := st.s.top().state.view()
			if err := plugin.patch("plugin.draft", pxl.Map{"title": "old"}, false); err != nil {
				t.Fatal(err)
			}
			st.press("go")
			st.wantLog(tc.log)
			if st.r.asked() != nil || len(st.r.stack) != 0 || st.s.top().model.route != "next" {
				t.Error("the run still waits")
			}
			wantValue(t, "the draft", plugin.read([]string{"plugin", "draft", "title"}), tc.title)
			if len(st.traces) != 1 || st.traces[0].Status != tc.status {
				t.Errorf("the traces are %+v, want one that is %s", st.traces, tc.status)
			}
			st.wantProblems()
		})
	}
}

// What a handler gives may be what a step of another kind cannot take.
//
// Verifies: ACT-005.
func TestInputsOfTheWrongType_ACT_005(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{"go": steps(step("a", "delay", `{"duration": 0}`))}})
	home := st.s.top()
	x := &run{env: home.state.view(), page: home}
	ctx := context.WithValue(t.Context(), stepScopeKey{}, &stepScope{runner: st.r, run: x})
	for name, inputs := range map[string][]pxl.Map{
		"condition": {{}, {"when": "yes"}}, "switch": {{}, {"value": "a"}, {"cases": pxl.List{}}}, "delay": {{}, {"duration": "1"}, {"duration": int64(-1)}},
		"emitEvent": {{}, {"event": "onHit"}}, "setState": {{}, {"path": "page.gone"}}, "patchState": {{}, {"path": "page.label"}, {"path": "gone.x", "patch": pxl.Map{}, "optimistic": true}},
		"resetState": {{}, {"path": "page.gone"}}, "validateForm": {{}, {"form": "gone"}}, "submitForm": {{}, {"form": "gone"}}, "resetForm": {{}, {"form": "gone"}},
		"navigate": {{}, {"route": "detail", "params": "x"}}, "openDialog": {{}}, "openBottomSheet": {{"route": int64(1)}}, "switchTab": {{}, {"tab": "gone"}},
		"setLocale": {{}, {"locale": " "}}, "showSnackbar": {{}}, "showToast": {{}}, "announce": {{"message": int64(1)}}, "trackEvent": {{}}, "pop": {{}},
		actionForEach: {{}}, actionParallel: {{}}, actionCallFlow: {{}},
	} {
		for i, input := range inputs {
			c := &actionCall{
				session: st.s, action: actionNamed(t, name), step: &stepModel{id: "a"}, env: home.state.view(), input: input, sensitive: map[string]bool{},
				raw: func(string) *valueModel { return nil },
			}
			t.Run(fmt.Sprintf("%s %d", name, i), func(t *testing.T) {
				var err error
				if begin := structural[name]; begin != nil {
					_, err = begin(st.r, x, &frame{graph: &graphModel{owner: &home.model.plugin.ownerModel}}, c)
				} else {
					_, err = st.s.handlers[name].run(ctx, c)
				}
				if err == nil {
					t.Fatal("it was taken")
				}
				if failureOf(err).kind == fbs.ErrorKindNetwork {
					t.Errorf("the error is %v", err)
				}
			})
		}
	}
	if _, err := st.s.handlers[actionForEach].run(ctx, &actionCall{action: actionNamed(t, actionForEach)}); err == nil {
		t.Error("the table runs a structural action")
	}
	if _, err := stepOf(t.Context()); err == nil {
		t.Error("a handler runs without a step")
	}
}

// A flow of another plugin sees that plugin's state and not the page.
//
// Verifies: ACT-061.
func TestAFlowOfAnotherPlugin_ACT_061(t *testing.T) {
	t.Parallel()
	g := graphs{
		app: `{"plugins": ["other"]}`,
		buttons: map[string]string{
			"go": steps(step("a", "callFlow", `{"flow": "other/count", "input": {"by": 3}}`, `"next": "b"`), say("b", `string(steps.a.output ?? 0) + " " + string(plugin.visits)`)),
		},
	}
	m := g.project(t)
	pageID, pluginID := docID("page other"), docID("plugin other")
	m["plugins/other/plugin.json"] = file(`{"id": "` + pluginID + `", "kind": "plugin", "key": "other", "name": "Other", "schemaVersion": "1.0.0", "team": "test",
		"icon": {"monogram": {"text": "O", "background": "#0B6E4F"}}, "entryPage": "` + pageID + `", "pages": ["` + pageID + `"], "channels": {"ussd": {"enabled": true}},
		"state": [{"id": "` + docID("visits other") + `", "name": "visits", "type": "int", "default": 100}]}`)
	m["plugins/other/pages/other.page.json"] = file(`{"id": "` + pageID + `", "key": "other", "kind": "page", "pageKind": "screen", "route": "other", "schemaVersion": "1.0.0",
		"title": "Other", "root": {"id": "` + docID("root other") + `", "type": "Text", "props": {"data": "Other"}}}`)
	m["plugins/other/actions/count.graph.json"] = file(`{"id": "` + docID("flow count") + `", "key": "count", "kind": "actionGraph", "schemaVersion": "1.0.0", "exported": true,
		"inputs": [{"name": "by", "type": "int"}], "output": "int", "steps": [
			{"id": "q", "action": "biometricAuth", "input": {"reason": "?"}, "next": "a"},
			{"id": "a", "action": "setState", "input": {"path": "plugin.visits", "value": {"$expr": "plugin.visits + params.by"}}, "next": "b"},
			{"id": "b", "action": "stop", "input": {"result": {"$expr": "plugin.visits"}}}]}`)
	st := newStageOf(t, m)
	st.press("go")
	st.move()
	st.r.answer(t.Context(), answer{choice: 1})
	st.wantLog("103 0")
	st.wantProblems()
}
