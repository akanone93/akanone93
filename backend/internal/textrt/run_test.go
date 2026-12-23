// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"errors"
	"fmt"
	"maps"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

func withLimits(t testing.TB, set map[limits.Key]int64) func(*Options, *runnerOptions) {
	t.Helper()
	return func(o *Options, _ *runnerOptions) {
		o.Limits = limits.Defaults()
		for _, k := range slices.Sorted(maps.Keys(set)) {
			tighter, err := o.Limits.Tighten(k, limits.ScopeInstallation, set[k])
			if err != nil {
				t.Fatal(err)
			}
			o.Limits = tighter
		}
	}
}

// Verifies: ACT-001, CHN-004.
func TestAGraphRunsItsSteps_ACT_001(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"edges": steps(say("a", `"a"`, `"next": "b"`), step("b", "kvGet", `{"key": "x"}`, `"onSuccess": "c"`, `"next": "d"`), say("c", `"c"`), say("d", `"d"`)),
		"output": steps(step("b", "kvGet", `{"key": "x"}`, `"next": "c"`),
			say("c", `(steps.b.output == null ? "none" : "some") + (steps.b.error == null ? " fine" : " failed")`)),
		"condition": steps(step("a", "condition", `{"when": {"$expr": "app.counter == 0"}}`, `"branches": {"then": "b", "else": "c"}`),
			say("b", `"then"`, `"next": "d"`), say("c", `"else"`), step("d", "condition", `{"when": false}`, `"branches": {"then": "c"}`)),
		"switch": steps(step("a", "switch", `{"value": {"$expr": "page.label"}, "cases": ["a", "b"]}`, `"branches": {"a": "b", "default": "c"}`),
			say("b", `"case a"`, `"next": "d"`), say("c", `" default"`), step("d", "switch", `{"value": "z", "cases": ["a"]}`, `"branches": {"default": "c"}`)),
		"stop": steps(step("a", "stop", `{}`, `"next": "b"`), say("b", `"never"`)),
		"fails": steps(step("a", "stop", `{"error": "no funds"}`, `"next": "b"`, `"onError": "c"`), say("b", `"never"`),
			say("c", kind("steps.a.error.kind")+` + ": " + steps.a.error.message`)),
		"binding": steps(step("a", "setState", `{"path": "page.count", "value": {"$expr": "1 % app.counter"}}`, `"onError": "b"`), say("b", kind("steps.a.error.kind"))),
		"empty":   steps(step("a", "delay", `{"duration": 0}`)),
	}})
	st.script["none"] = func(context.Context, *actionCall) (actionResult, error) { return actionResult{}, nil }
	for name, want := range map[string]string{
		"edges": "ac", "output": "some fine", "condition": "then", "switch": "case a default", "stop": "", "fails": "custom: stop: no funds",
		"binding": "validation", "empty": "",
	} {
		if err := st.s.app.view().reset("app.log"); err != nil {
			t.Fatal(err)
		}
		st.press(name)
		if got := st.log(); got != want {
			t.Errorf("%s left %q, want %q", name, got, want)
		}
		st.wantProblems()
	}
}

// Verifies: ACT-001, STA-001.
func TestARunHasItsOwnVariables_ACT_001(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{"go": `{"$graph": "01f0c450-6c00-7000-8000-000000000505"}`}})
	st.press("go")
	st.press("go")
	if got := st.s.app.values["counter"]; got != int64(10) {
		t.Errorf("the counter is %v: each run starts with its own variable", got)
	}
	if got := st.s.plugins[st.page("home").plugin.id].values["visits"]; got != int64(2) {
		t.Errorf("visits is %v", got)
	}
}

// Verifies: CHN-004, CHN-006.
func TestStepsFollowTheChannel_CHN_004(t *testing.T) {
	t.Parallel()
	const device = `{"capabilities": {"deviceApis": ["camera", "haptics"]}}`
	st := newStage(t, graphs{plugin: device, app: device, buttons: map[string]string{
		"silent": steps(step("a", "haptic", `{"pattern": "light"}`, `"next": "b"`), step("b", "setThemeMode", `{"mode": "dark"}`, `"onSuccess": "c"`), say("c", `"on"`)),
		"hidden": steps(step("a", "emitHostEvent", `{"event": "opened"}`, `"channels": {"ussd": {"hide": true}}`, `"onSuccess": "b"`), say("b", `" hidden"`)),
		"other": steps(step("a", "scanCode", `{"formats": ["qrCode"]}`,
			`"channels": {"ussd": {"alternative": {"action": "kvGet", "input": {"key": "typed"}}}}`, `"next": "b"`), say("b", `" other"`)),
	}})
	for _, name := range []string{"silent", "hidden", "other"} {
		st.press(name)
	}
	st.wantLog("on hidden other")
	st.wantProblems()
	if !slices.Equal(st.calls, []string{"typed"}) {
		t.Errorf("called %v", st.calls)
	}
	var notes []string
	for _, r := range st.traces {
		for _, s := range r.Steps {
			if s.Note != "" {
				notes = append(notes, s.Action+": "+s.Note)
			}
		}
	}
	if want := []string{
		"haptic: the action is silent on the channel", "setThemeMode: the action is silent on the channel",
		"emitHostEvent: the step is hidden on the channel",
	}; !slices.Equal(notes, want) {
		t.Errorf("the trace says %q", notes)
	}
}

// A blocked action, one without a handler and one of another runtime fail
// their step and nothing else. The compiler refuses the first, so the model
// is changed here.
//
// Verifies: CHN-004, RT-021.
func TestAnActionThatDoesNotRunFailsItsStep_CHN_004(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"go": steps(step("a", "kvGet", `{"key": "x"}`, `"onError": "b"`), say("b", kind("steps.a.error.kind")+` + "."`)),
	}})
	call := handlerOf(t, st.s.top().model.nodes, "go").graph.steps[0]
	original := call.action
	st.press("go")
	st.wantLog("")
	for id, a := range actionsByID() {
		if a.Name == "scanCode" {
			call.action = id
		}
	}
	st.press("go")
	call.action = 9999
	st.press("go")
	call.action = original
	delete(st.s.handlers, "kvGet")
	st.press("go")
	st.wantLog("custom.custom.custom.")
	var codes []string
	for _, r := range st.traces[len(st.traces)-3:] {
		codes = append(codes, r.Steps[0].ErrorCode)
	}
	if want := []string{plxerr.ChannelElementRefused.String(), plxerr.ActionsNotAvailable.String(), plxerr.ActionsNotAvailable.String()}; !slices.Equal(codes, want) {
		t.Errorf("codes %v, want %v", codes, want)
	}
}

// Verifies: ACT-005.
func TestARunIsBounded_ACT_005(t *testing.T) {
	t.Parallel()
	const loop = `{"steps": [
		{"id": "a", "action": "forEach", "input": {"items": [1, 2, 3, 4]}, "branches": {"body": "b"}, "onError": "c"},
		{"id": "b", "action": "delay", "input": {"duration": 0}, "onError": "c"},
		{"id": "c", "action": "setState", "input": {"path": "app.log", "value": "caught"}}]}`
	slow := steps(step("a", "kvGet", `{"key": "slow"}`, `"next": "b"`, `"onError": "c"`), step("b", "kvGet", `{"key": "x"}`), say("c", `"caught"`))
	for name, tc := range map[string]struct {
		limit  map[limits.Key]int64
		button string
		log    string
		want   []plxerr.Code
	}{
		"within the bounds":  {map[limits.Key]int64{limits.ActionStepsPerRun: 5}, loop, "", nil},
		"steps of a run":     {map[limits.Key]int64{limits.ActionStepsPerRun: 4}, loop, "", []plxerr.Code{plxerr.ActionStepLimitExceeded}},
		"steps of a reply":   {map[limits.Key]int64{limits.UssdStepsPerKeypress: 4}, loop, "", []plxerr.Code{plxerr.ActionStepLimitExceeded}},
		"items of a loop":    {map[limits.Key]int64{limits.ActionForEachItems: 3}, loop, "caught", nil},
		"the time of a run":  {map[limits.Key]int64{limits.ActionRunTimeout: 1000}, slow, "", []plxerr.Code{plxerr.ActionTimeout}},
		"time within bounds": {map[limits.Key]int64{limits.ActionRunTimeout: 1001}, slow, "", nil},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			st := newStage(t, graphs{buttons: map[string]string{"go": tc.button}}, withLimits(t, tc.limit))
			st.script["slow"] = func(context.Context, *actionCall) (actionResult, error) {
				st.host.now = st.host.now.Add(time.Second)
				return actionResult{}, nil
			}
			st.press("go")
			st.wantLog(tc.log)
			st.wantProblems(tc.want...)
		})
	}
}

// Verifies: ACT-005.
func TestAStepThatTakesTooLongFails_ACT_005(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"go": steps(step("a", "kvGet", `{"key": "hang"}`, `"timeoutMs": 100`, `"onError": "b"`), say("b", kind("steps.a.error.kind"))),
	}})
	st.script["hang"] = func(ctx context.Context, _ *actionCall) (actionResult, error) {
		<-ctx.Done()
		return actionResult{}, fmt.Errorf("the call ended: %w", ctx.Err())
	}
	st.press("go")
	st.wantLog("timeout")
}

// Verifies: ACT-005, CHN-009.
func TestAPersonsTimeIsNotCounted_ACT_005(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{
		buttons: map[string]string{
			"go": steps(step("a", "biometricAuth", `{"reason": "Sure?"}`, `"next": "b"`), step("b", "openDialog", `{"route": "sheet"}`, `"next": "c"`), say("c", `"done"`)),
		},
		pages: map[string]string{"sheet": `{}`},
	}, withLimits(t, map[limits.Key]int64{limits.ActionRunTimeout: 1000}))
	st.press("go")
	st.host.now = st.host.now.Add(time.Hour)
	st.r.answer(t.Context(), answer{choice: 1})
	st.host.now = st.host.now.Add(time.Hour)
	if !st.r.back(t.Context()) {
		t.Fatal("back did not leave the dialog")
	}
	st.wantLog("done")
	st.wantProblems()
}

// Verifies: ACT-006.
func TestAFailedStepIsTriedAgain_ACT_006(t *testing.T) {
	t.Parallel()
	retry := func(fields string) string {
		return steps(step("a", "kvGet", `{"key": "flaky"}`, `"retry": `+fields, `"next": "b"`, `"onError": "c"`), say("b", `"ok"`), say("c", `"failed"`))
	}
	network := failing(fbs.ErrorKindNetwork, plxerr.DataNetworkFailed)
	for name, tc := range map[string]struct {
		retry string
		fail  func(context.Context, *actionCall) (actionResult, error)
		times int
		calls int
		waits []time.Duration
		log   string
	}{
		"back-off doubles to its cap": {
			`{"count": 4, "backoffMs": 100, "maxBackoffMs": 300, "jitter": false}`, network, 4, 5,
			[]time.Duration{100 * time.Millisecond, 200 * time.Millisecond, 300 * time.Millisecond, 300 * time.Millisecond},
			"ok",
		},
		"jitter takes some away": {`{"count": 1, "backoffMs": 100, "jitter": true}`, network, 1, 2, []time.Duration{75 * time.Millisecond}, "ok"},
		"the count is over":      {`{"count": 1, "backoffMs": 100, "jitter": false}`, network, 9, 2, []time.Duration{100 * time.Millisecond}, "failed"},
		"another kind":           {`{"count": 3, "backoffMs": 1}`, failing(fbs.ErrorKindHttp, plxerr.DataHTTPError), 1, 1, nil, "failed"},
		"a kind it names": {
			`{"count": 3, "backoffMs": 100, "jitter": false, "on": ["http"]}`, failing(fbs.ErrorKindHttp, plxerr.DataHTTPError), 1, 2, []time.Duration{100 * time.Millisecond}, "ok",
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			st := newStage(t, graphs{buttons: map[string]string{"go": retry(tc.retry)}}, func(_ *Options, o *runnerOptions) { o.random = func() float64 { return 0.5 } })
			left := tc.times
			st.script["flaky"] = func(ctx context.Context, c *actionCall) (actionResult, error) {
				if left == 0 {
					return actionResult{}, nil
				}
				left--
				return tc.fail(ctx, c)
			}
			st.press("go")
			st.wantLog(tc.log)
			if len(st.calls) != tc.calls || !slices.Equal(st.sleeps, tc.waits) {
				t.Errorf("%d calls with waits %v, want %d with %v", len(st.calls), st.sleeps, tc.calls, tc.waits)
			}
			if len(slices.Compact(slices.Clone(st.keys))) != 1 {
				t.Errorf("the attempts have the keys %v, want one", st.keys)
			}
		})
	}
}

// Verifies: ACT-006, CHN-011.
func TestAWaitForARetryEndsWithTheReply_ACT_006(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"go": steps(step("a", "kvGet", `{"key": "x"}`, `"retry": {"count": 3, "backoffMs": 60000}`, `"onError": "b"`), say("b", kind("steps.a.error.kind"))),
	}}, func(_ *Options, o *runnerOptions) { o.sleep = sleep })
	st.script["x"] = failing(fbs.ErrorKindNetwork, plxerr.DataNetworkFailed)
	ctx, cancel := context.WithTimeout(t.Context(), 50*time.Millisecond)
	defer cancel()
	top := st.s.top()
	st.r.fire(ctx, handlerOf(t, top.model.nodes, "go"), top.state.view(), nil, false)
	st.wantLog("network")
	if len(st.calls) != 1 {
		t.Errorf("%d calls", len(st.calls))
	}
}

// Verifies: ACT-004, CHN-011.
func TestTheEndOfTheSessionCancelsTheRun_ACT_004(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"go": steps(step("a", "kvGet", `{"key": "x"}`, `"next": "b"`), say("b", `"never"`)),
	}})
	ctx, cancel := context.WithCancel(t.Context())
	st.script["x"] = func(context.Context, *actionCall) (actionResult, error) {
		cancel()
		return actionResult{}, nil
	}
	top := st.s.top()
	st.r.fire(ctx, handlerOf(t, top.model.nodes, "go"), top.state.view(), nil, false)
	st.wantLog("")
	if last := st.traces[len(st.traces)-1]; last.Status != TraceCancelled || len(st.r.stack) != 0 {
		t.Errorf("the run is %s, %d wait", last.Status, len(st.r.stack))
	}
	st.wantProblems()
}

// Verifies: ACT-007.
func TestOptimisticChangesAreUndone_ACT_007(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		// The patch of a run that fails later goes too, the newest first.
		"run": steps(step("a", "patchState", `{"path": "plugin.draft", "patch": {"title": "one"}, "optimistic": true}`, `"next": "b"`),
			step("b", "patchState", `{"path": "plugin.draft", "patch": {"title": "two"}, "optimistic": true}`, `"next": "c"`),
			step("c", "setState", `{"path": "page.count", "value": 5}`, `"next": "d"`), step("d", "stop", `{"error": "no"}`)),
		"kept": steps(step("a", "patchState", `{"path": "plugin.draft", "patch": {"title": "kept"}, "optimistic": true}`)),
	}})
	draft := func() pxl.Value {
		return st.s.plugins[st.page("home").plugin.id].values["draft"].(pxl.Map)["title"]
	}
	st.press("run")
	if draft() != "first" || st.s.top().state.values["count"] != int64(5) {
		t.Errorf("draft %v, count %v", draft(), st.s.top().state.values["count"])
	}
	st.wantProblems(plxerr.ActionCustomError)
	st.press("kept")
	if draft() != "kept" {
		t.Errorf("the draft of a run that ended well is %v", draft())
	}
}

// A step's own optimistic changes are only undone when it fails for good.
//
// Verifies: ACT-007.
func TestAStepsOptimisticChangesFollowItsEnd_ACT_007(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{"go": steps(say("a", `"x"`))}})
	env := st.s.top().state.view()
	c := &actionCall{env: env, input: pxl.Map{"optimistic": pxl.Map{"page.count": int64(9), "app.token": "new"}}, sensitive: map[string]bool{}}
	x := &execution{}
	if err := x.optimistic(c); err != nil || st.s.app.values["token"] != "new" || st.s.top().state.values["count"] != int64(9) {
		t.Fatalf("not applied: %v", err)
	}
	if err := x.optimistic(c); err != nil || len(x.undo) != 2 {
		t.Errorf("a second attempt applied it again: %v", err)
	}
	revert(x.undo)
	if st.s.app.values["token"] != "" || st.s.top().state.values["count"] != int64(0) {
		t.Error("not undone")
	}
	c.input = pxl.Map{"optimistic": pxl.Map{"page.count": int64(9), "page.total": int64(1)}}
	x = &execution{}
	wantCode(t, x.optimistic(c), plxerr.StateWriteRefused)
	if st.s.top().state.values["count"] != int64(0) || len(x.undo) != 0 {
		t.Error("half of the changes stayed")
	}
}

// Verifies: ACT-003.
func TestAHandlerThatRunsAlreadyFollowsItsPolicy_ACT_003(t *testing.T) {
	t.Parallel()
	// The handler writes what it watches, so it is fired by its own run.
	watch := func(fields string) string {
		return `{"triggers": {"watch": [{"path": "page.count", "handler": ` + policy(fields,
			say("s", `string(event)`, `"next": "c"`),
			step("c", "condition", `{"when": {"$expr": "event < 3"}}`, `"branches": {"then": "w"}`),
			step("w", "setState", `{"path": "page.count", "value": {"$expr": "event + 1"}}`, `"next": "e"`), say("e", `"-" + string(event)`)) + `}]}}`
	}
	for policy, want := range map[string]string{
		`"concurrency": "parallel"`:     "123-2-1",
		`"concurrency": "drop"`:         "1-1",
		`"concurrency": "restart"`:      "123",
		`"concurrency": "queue"`:        "1-12-23",
		`"concurrency": "debounce:100"`: "123",
		`"concurrency": "throttle:100"`: "1-1",
	} {
		t.Run(policy, func(t *testing.T) {
			t.Parallel()
			st := newStage(t, graphs{home: watch(policy), buttons: map[string]string{"go": steps(step("a", "setState", `{"path": "page.count", "value": 1}`))}})
			st.press("go")
			st.wantLog(want)
			st.wantProblems()
			if !strings.Contains(policy, "throttle") {
				return
			}
			st.move()
			st.press("go")
			st.wantLog(want)
			st.host.now = st.host.now.Add(100 * time.Millisecond)
			if err := st.s.top().state.view().write("page.count", int64(3), false); err != nil {
				t.Fatal(err)
			}
			st.r.fire(t.Context(), nil, evalEnv{}, nil, false)
			st.wantLog(want + "3")
		})
	}
}

// Verifies: ACT-003, LIM-001.
func TestTheQueueIsBounded_ACT_003(t *testing.T) {
	t.Parallel()
	const watch = `{"triggers": {"watch": [{"path": "page.count", "handler": {"concurrency": "queue", "steps": [
		{"id": "w", "action": "setState", "input": {"path": "page.count", "value": {"$expr": "page.count + 1"}}, "next": "x"},
		{"id": "x", "action": "setState", "input": {"path": "page.count", "value": {"$expr": "page.count + 1"}}}]}}]}}`
	st := newStage(t, graphs{home: watch, buttons: map[string]string{"go": steps(step("a", "setState", `{"path": "page.count", "value": 1}`))}},
		withLimits(t, map[limits.Key]int64{limits.ActionQueueLength: 3, limits.UssdStepsPerKeypress: 20}))
	st.press("go")
	problems := st.s.takeProblems()
	if len(problems) == 0 {
		t.Fatal("nothing was refused")
	}
	wantCode(t, problems[0], plxerr.ActionQueueFull)
	if len(st.r.stack) != 0 {
		t.Errorf("%d runs are left", len(st.r.stack))
	}
}

// Verifies: ACT-020, RT-021.
func TestAnErrorFindsItsHandler_ACT_020(t *testing.T) {
	t.Parallel()
	page := `{"triggers": {"onError": ` + steps(say("p", `"page " + `+kind("event.kind"))) + `}}`
	plugin := `{"triggers": {"onError": ` + steps(say("p", `"plugin " + event.message`)) + `}}`
	broken := `{"triggers": {"onError": ` + steps(step("p", "stop", `{"error": "again"}`)) + `}}`
	app := `{"triggers": {"onError": ` + steps(say("p", `"app " + `+kind("event.kind"))) + `}}`
	buttons := map[string]string{"go": steps(step("a", "kvGet", `{"key": "x"}`))}
	for name, tc := range map[string]struct {
		g       graphs
		log     string
		notices []string
		codes   []plxerr.Code
	}{
		"the page's":   {graphs{home: page, plugin: plugin, app: app}, "page network", []string{}, []plxerr.Code{plxerr.DataNetworkFailed}},
		"the plugin's": {graphs{plugin: plugin, app: app}, "plugin upstream", []string{}, []plxerr.Code{plxerr.DataNetworkFailed}},
		"the app's":    {graphs{app: app}, "app network", []string{}, []plxerr.Code{plxerr.DataNetworkFailed}},
		"one that fails itself": {
			graphs{home: broken, app: app}, "app network", []string{}, []plxerr.Code{plxerr.DataNetworkFailed, plxerr.ActionCustomError},
		},
		"none": {graphs{}, "", []string{"Check your connection and try again."}, []plxerr.Code{plxerr.DataNetworkFailed}},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			tc.g.buttons = buttons
			st := newStage(t, tc.g)
			st.script["x"] = failing(fbs.ErrorKindNetwork, plxerr.DataNetworkFailed)
			st.press("go")
			st.wantLog(tc.log)
			if got := st.notices(); !slices.Equal(got, tc.notices) {
				t.Errorf("the person reads %q, want %q", got, tc.notices)
			}
			st.wantProblems(tc.codes...)
		})
	}
}

// What an error says about where it was never holds a value.
//
// Verifies: ACT-020.
func TestAReportSaysWhere_ACT_020(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{"go": steps(step("a", "kvGet", `{"key": "x"}`))}})
	st.script["x"] = func(context.Context, *actionCall) (actionResult, error) {
		return actionResult{}, errors.New("dial 10.0.0.1 for +251911000000")
	}
	st.press("go")
	problems := st.s.takeProblems()
	if len(problems) != 1 {
		t.Fatalf("%d problems", len(problems))
	}
	var e *plxerr.Error
	if !errors.As(problems[0], &e) || e.Details["step"] != "a" || e.Details["route"] != "home" || e.Details["plugin"] != "notes" || e.Details["graph"] == "" {
		t.Errorf("the report is %+v", e)
	}
	if strings.Contains(problems[0].Error(), "251") {
		t.Error("the report holds what an unknown error said")
	}
}

// Every code has the kind a device gives it, and a handler may give its own.
//
// Verifies: ACT-020.
func TestAnErrorKeepsWhatItSays_ACT_020(t *testing.T) {
	t.Parallel()
	for code, want := range map[plxerr.Code]string{
		plxerr.DataNetworkFailed: "network", plxerr.DataHTTPError: "http", plxerr.ActionTimeout: "timeout", plxerr.ActionValueInvalid: "validation",
		plxerr.FunctionBusinessError: "function", plxerr.DataDomainBlocked: "permission", plxerr.ActionCancelled: "cancelled", plxerr.FlowNotFound: "custom",
	} {
		if got := kindName(failureOf(plxerr.New(code, "x")).kind); got != want {
			t.Errorf("%s is of kind %s, want %s", code, got, want)
		}
	}
	err := (&plxerr.Error{Code: plxerr.FunctionBusinessError, Message: "refused"}).WithDetail("code", "LIMIT").WithDetail("status", "409").WithDetail("messageKey", "k")
	if got := fmt.Sprint(jsonOf(failureOf(fmt.Errorf("call: %w", err)).value())); got != "map[code:LIMIT kind:function message:refused messageKey:k status:409]" {
		t.Errorf("the error is %s", got)
	}
}

// Handlers run only when nothing waits for an answer.
//
// Verifies: CHN-009.
func TestOneInputAtATime_CHN_009(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{buttons: map[string]string{
		"ask": steps(step("a", "biometricAuth", `{"reason": "Sure?"}`, `"next": "b"`, `"onError": "c"`), say("b", `(steps.a.output == true ? "yes " : "no ")`), say("c", kind("steps.a.error.kind"))),
		"say": steps(say("a", `"said"`)),
	}})
	st.r.answer(t.Context(), answer{choice: 1})
	st.press("ask")
	if q := st.r.asked(); q == nil || q.Title != "Sure?" {
		t.Fatalf("asked %+v", q)
	}
	st.press("say")
	wantCode(t, st.r.open(t.Context(), st.page("home"), nil, nil), plxerr.NavigationRefused)
	st.wantLog("")
	st.r.answer(t.Context(), answer{choice: 1})
	st.wantLog("yes ")
	st.press("ask")
	if !st.r.back(t.Context()) || st.r.asked() != nil {
		t.Error("back did not leave the question")
	}
	st.wantLog("yes cancelled")
}

// NFR-053 allows 20 µs per step.
func BenchmarkStep(b *testing.B) {
	st := newStage(b, graphs{buttons: map[string]string{
		"go": steps(step("a", "forEach", `{"items": [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]}`, `"branches": {"body": "b"}`),
			step("b", "condition", `{"when": {"$expr": "item > 5"}}`, `"branches": {"then": "c", "else": "c"}`),
			step("c", "setState", `{"path": "page.count", "value": {"$expr": "page.count + item"}}`)),
	}}, func(_ *Options, o *runnerOptions) { o.values = false })
	st.r.o.tracer = nil
	top := st.s.top()
	h, env := handlerOf(b, top.model.nodes, "go"), top.state.view()
	b.ReportAllocs()
	n := int64(0)
	for b.Loop() {
		st.r.fire(b.Context(), h, env, nil, false)
		n += st.r.count.steps
	}
	b.ReportMetric(float64(b.Elapsed().Nanoseconds())/float64(n), "ns/step")
}
