// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"errors"
	"slices"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
)

// told gives a page lifecycle handlers that say what happened to it.
func told(name, more string) string {
	events := make([]string, 0, 5)
	for _, e := range []string{"Init", "Enter", "Resume", "Leave", "Dispose"} {
		events = append(events, `"on`+e+`": `+steps(say("l", `"`+name+"."+strings.ToLower(e)+` "`)))
	}
	return `{"lifecycle": {` + strings.Join(events, ", ") + `}` + more + `}`
}

func (st *stage) routes() string {
	var out []string
	for _, p := range st.s.pages {
		out = append(out, p.model.route)
	}
	if h := st.s.handedOff; h != nil {
		target := "?"
		if h.target != nil {
			target = h.target.route
		}
		out = append(out, "("+target+")")
	}
	return strings.Join(out, " ")
}

func (st *stage) wantRoutes(want string) {
	st.t.Helper()
	if got := st.routes(); got != want {
		st.t.Errorf("the stack is %q, want %q", got, want)
	}
}

// Verifies: NAV-005, SCH-022, ACT-002.
func TestNavigationTellsItsPages_NAV_005(t *testing.T) {
	t.Parallel()
	goes := func(input string) string {
		return `, "buttons": {"go": ` + steps(step("a", "navigate", input, `"next": "b"`), say("b", `"| "`)) + `}`
	}
	st := newStage(t, graphs{
		buttons: map[string]string{
			"push": steps(step("a", "navigate", `{"route": "one"}`, `"next": "b"`), say("b", `"| "`)),
			"up":   steps(step("a", "pop", `{}`, `"onError": "b"`), say("b", `steps.a.error.message`)),
		},
		pages: map[string]string{
			"one":   told("one", goes(`{"route": "two", "mode": "replace"}`)),
			"two":   told("two", goes(`{"route": "three"}`)),
			"three": told("three", goes(`{"route": "two", "mode": "popUntil"}`)),
			"four":  told("four", goes(`{"route": "one", "mode": "clearAndPush"}`)),
		},
	})
	for _, tc := range []struct{ do, log, stack string }{
		{"up", "there is no route to pop", "home"},
		{"push", "| one.init one.enter ", "home one"},
		{"go", "one.dispose | two.init two.enter ", "home two"},
		{"go", "| two.leave three.init three.enter ", "home two three"},
		{"go", "three.dispose | two.resume ", "home two"},
		{"back", "two.dispose ", "home"},
	} {
		if err := st.s.app.view().reset("app.log"); err != nil {
			t.Fatal(err)
		}
		if tc.do == "back" {
			if !st.r.back(t.Context()) {
				t.Error("back did nothing")
			}
		} else {
			st.press(tc.do)
		}
		st.wantLog(tc.log)
		st.wantRoutes(tc.stack)
	}
	if st.r.back(t.Context()) {
		t.Error("back left the only page")
	}
	if err := st.r.open(t.Context(), st.page("four"), nil, nil); err != nil {
		t.Fatal(err)
	}
	if err := st.s.app.view().reset("app.log"); err != nil {
		t.Fatal(err)
	}
	st.press("go")
	st.wantLog("four.dispose | one.init one.enter ")
	st.wantRoutes("one")
	st.wantProblems()
	st.r.home(t.Context())
	st.wantRoutes("")
}

// The data of the app and a plugin is asked for once, that of a page with
// every page.
//
// Verifies: DAT-001, CHN-008.
func TestOpeningAPageLoadsItsData_DAT_001(t *testing.T) {
	t.Parallel()
	page := `{"dataSources": [{"id": "01f0c450-6c00-7000-8000-000000000930", "name": "rows", "type": "int", "kind": "static", "config": {"value": 1}, "mock": 1}],
		"triggers": {"dataSources": {"rows": {"onLoaded": ` + steps(say("a", `"rows " + string(event)`)) + `}}},
		"lifecycle": {"onInit": ` + steps(say("a", `"init " + string(data.rows.value ?? 0) + " "`)) + `}}`
	st := newStage(t, graphs{pages: map[string]string{"one": page}, buttons: map[string]string{"go": steps(step("a", "navigate", `{"route": "one"}`))}})
	st.data["rows"] = int64(3)
	st.press("go")
	st.wantLog("init 3 rows 3")
	st.move()
	st.goHome()
	plugin := "plugin/" + st.page("home").plugin.id
	if want := []string{"app", plugin, "page/0", "page/1"}; !slices.Equal(st.loads, want) {
		t.Errorf("loaded %v, want %v", st.loads, want)
	}
	st.s.loader = nil
	st.press("go")
	st.wantRoutes("home one")
}

// goHome goes back to the first page.
func (st *stage) goHome() {
	for st.s.top().model.route != "home" {
		st.r.back(st.t.Context())
	}
}

func guardFlow(list ...string) string { return `{"output": "GuardResult", ` + steps(list...)[1:] }

func guarded(keys ...string) string {
	refs := make([]string, len(keys))
	for i, key := range keys {
		refs[i] = graphRef(key)
	}
	return `{"routeOptions": {"guards": [` + strings.Join(refs, ", ") + `]}}`
}

// Verifies: NAV-009, CHN-008.
func TestGuardsDecideWhereItGoes_NAV_009(t *testing.T) {
	t.Parallel()
	decide := func(result string) string { return guardFlow(step("a", "stop", `{"result": `+result+`}`)) }
	// The compiler refuses a cycle that is certain.
	maybe := func(route string) string {
		return guardFlow(step("a", "condition", `{"when": {"$expr": "app.counter == 0"}}`, `"branches": {"then": "b", "else": "c"}`),
			step("b", "stop", `{"result": {"decision": "redirect", "route": "`+route+`"}}`), step("c", "stop", `{"result": "allow"}`))
	}
	st := newStage(t, graphs{
		flows: map[string]string{
			"allow": decide(`"allow"`), "refuse": decide(`"fallback"`), "to-open": decide(`{"decision": "redirect", "route": "open"}`),
			"to-typed": decide(`{"decision": "redirect", "route": "typed", "params": {"n": "5"}}`),
			"to-ping":  maybe("ping"), "to-pong": maybe("pong"),
			"silent": guardFlow(step("a", "delay", `{"duration": 0}`)), "fails": guardFlow(step("a", "stop", `{"error": "x"}`)),
			"reads": guardFlow(step("a", "condition", `{"when": {"$expr": "app.counter == 0 && user.authenticated == false"}}`, `"branches": {"then": "b", "else": "c"}`),
				step("b", "stop", `{"result": "allow"}`), step("c", "stop", `{"result": "fallback"}`)),
			"writes": guardFlow(step("a", "setState", `{"path": "app.counter", "value": 9}`, `"next": "b"`), step("b", "stop", `{"result": "allow"}`)),
			"asks":   guardFlow(step("a", "biometricAuth", `{"reason": "?"}`, `"next": "b"`), step("b", "stop", `{"result": "allow"}`)),
			"goes":   guardFlow(step("a", "navigate", `{"route": "open"}`, `"next": "b"`), step("b", "stop", `{"result": "allow"}`)),
			"waits":  guardFlow(step("a", "delay", `{"duration": 0}`, `"next": "b"`), step("b", "stop", `{"result": "allow"}`)),
		},
		pages: map[string]string{
			"open": `{}`, "typed": `{"params": [{"id": "01f0c450-6c00-7000-8000-000000000940", "name": "n", "type": "int", "required": true, "mock": 1}]}`,
			"passes": guarded("allow", "reads", "waits"), "refused": guarded("allow", "refuse"), "sent": guarded("to-open", "refuse"),
			"sent-typed": guarded("to-typed"), "ping": guarded("to-pong"), "pong": guarded("to-ping"), "undecided": guarded("silent"),
			"failing": guarded("fails"), "writing": guarded("writes"), "asking": guarded("asks"), "going": guarded("goes"),
			"left-out": `{"channels": {"ussd": {"exclude": true}}}`,
		},
	})
	for route, tc := range map[string]struct {
		stack string
		codes []plxerr.Code
	}{
		"passes": {"passes", nil}, "refused": {"(refused)", []plxerr.Code{plxerr.NavigationRefused}}, "sent": {"open", nil}, "sent-typed": {"typed", nil},
		"ping":      {"(ping)", []plxerr.Code{plxerr.NavigationRefused}},
		"undecided": {"(undecided)", []plxerr.Code{plxerr.NavigationRefused}},
		"failing":   {"(failing)", []plxerr.Code{plxerr.ActionCustomError, plxerr.NavigationRefused}},
		"writing":   {"(writing)", []plxerr.Code{plxerr.StateWriteRefused, plxerr.NavigationRefused}},
		"asking":    {"(asking)", []plxerr.Code{plxerr.ActionsNotAvailable, plxerr.NavigationRefused}},
		"going":     {"(going)", []plxerr.Code{plxerr.NavigationRefused, plxerr.NavigationRefused}},
		"left-out":  {"(left-out)", nil},
	} {
		if err := st.r.open(t.Context(), st.page(route), nil, nil); err != nil {
			t.Errorf("%s: %v", route, err)
		}
		st.wantRoutes("home " + tc.stack)
		st.wantProblems(tc.codes...)
		if !st.r.back(t.Context()) {
			t.Errorf("%s: back did nothing", route)
		}
		st.wantRoutes("home")
	}
	if got := st.s.app.values["counter"]; got != int64(0) {
		t.Errorf("a guard wrote %v", got)
	}
	p := st.page("open")
	p.assurance = 1
	if err := st.r.open(t.Context(), p, nil, nil); err != nil {
		t.Fatal(err)
	}
	p.assurance = 0
	st.wantRoutes("home (open)")
	st.wantProblems(plxerr.AssuranceInsufficient)
}

// What a guard returns is not trusted to fit.
//
// Verifies: NAV-009.
func TestAGuardsAnswerIsChecked_NAV_009(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{})
	for name, tc := range map[string]struct {
		value   pxl.Value
		page    string
		refused bool
	}{
		"nothing": {nil, "", true}, "allow": {pxl.Map{"decision": int64(1)}, "", false}, "refused": {pxl.Map{"decision": "fallback"}, "", true},
		"unknown decision": {pxl.Map{"decision": int64(77)}, "", true}, "no route": {pxl.Map{"decision": int64(2)}, "", true},
		"unknown route":  {pxl.Map{"decision": "redirect", "route": "gone"}, "?", false},
		"to a page":      {pxl.Map{"decision": "redirect", "route": "detail", "params": pxl.Map{"itemId": "1", "secret": "s", "day": nil, "count": int64(2)}}, "detail", false},
		"bad parameters": {pxl.Map{"decision": "redirect", "route": "detail", "params": pxl.Map{"count": "many"}}, "", true},
	} {
		next, why := st.r.verdict(pathEnd{kind: endStopped, value: tc.value})
		page := ""
		if next != nil {
			page = "?"
			if next.page != nil {
				page = next.page.route
			}
		}
		if page != tc.page || (why != nil) != tc.refused {
			t.Errorf("%s: leads to %q, refused %v", name, page, why)
		}
	}
	for v, want := range map[string]pxl.Value{"a": "a", "1": int64(1), "true": true, "[a]": pxl.List{"a"}} {
		if got := textOf(want); got != v {
			t.Errorf("%v as text is %q", want, got)
		}
	}
}

// Nothing a person can reach is an error or an empty screen.
//
// Verifies: CHN-008.
func TestTheRuntimesOwnPageTakesItsPlace_CHN_008(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{
		pages: map[string]string{"shut": `{"channels": {"ussd": {"exclude": true}}}`, "one": told("one", "")},
		buttons: map[string]string{
			"shut":   steps(step("a", "navigate", `{"route": "shut"}`, `"next": "b"`), say("b", `"went "`)),
			"dialog": steps(step("a", "openDialog", `{"route": "shut"}`, `"next": "b"`), say("b", `(steps.a.error == null ? "nothing " : "failed ")`)),
			"one":    steps(step("a", "navigate", `{"route": "one"}`)),
		},
	})
	st.press("shut")
	st.wantLog("went ")
	st.wantRoutes("home (shut)")
	st.move()
	st.wantRoutes("home (shut)")
	st.r.back(t.Context())
	st.wantRoutes("home")
	st.press("dialog")
	st.move()
	st.wantLog("went ")
	st.r.back(t.Context())
	st.wantLog("went nothing ")
	st.press("one")
	st.goHome()
	if err := st.s.app.view().reset("app.log"); err != nil {
		t.Fatal(err)
	}
	// A page over the runtime's own clears it.
	st.press("one")
	if err := st.r.open(t.Context(), st.page("shut"), nil, nil); err != nil {
		t.Fatal(err)
	}
	st.wantRoutes("home one (shut)")
	st.r.back(t.Context())
	st.wantLog("one.init one.enter one.leave one.resume ")
	if err := st.r.open(t.Context(), nil, nil, nil); err != nil {
		t.Fatal(err)
	}
	st.wantRoutes("home one (?)")
	if err := st.r.open(t.Context(), st.page("one"), nil, nil); err != nil {
		t.Fatal(err)
	}
	st.wantRoutes("home one one")
	st.wantProblems()
	wantCode(t, st.r.open(t.Context(), st.page("detail"), pxl.Map{"count": "x"}, nil), plxerr.RouteParametersInvalid)
	st.wantRoutes("home one one")
}

// Verifies: CHN-008, CHN-027.
func TestTheAppsLinkIsSent_CHN_008(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{})
	var sent []string
	fail := false
	st.s.handlers[sendAppLinkAction] = actionHandler{run: func(_ context.Context, c *actionCall) (actionResult, error) {
		if fail {
			return actionResult{}, errors.New("no gateway")
		}
		sent = append(sent, c.plugin.key+" "+c.key)
		return actionResult{}, nil
	}}
	st.s.sendAppLink(t.Context())
	if st.s.offersAppLink() || len(sent) != 0 {
		t.Error("the link is offered on a page of the app")
	}
	st.s.handoff(st.page("detail"))
	if !st.s.offersAppLink() {
		t.Fatal("the link is not offered")
	}
	st.s.sendAppLink(t.Context())
	fail = true
	st.s.sendAppLink(t.Context())
	if !slices.Equal(sent, []string{"notes session-1"}) || !slices.Equal(st.notices(), []string{"The link was sent by SMS.", "Something went wrong. Please try again."}) {
		t.Errorf("sent %v, the person reads %q", sent, st.notices())
	}
	st.wantProblems(plxerr.ActionCustomError)
	delete(st.s.handlers, sendAppLinkAction)
	if st.s.offersAppLink() {
		t.Error("the link is offered with nobody to send it")
	}
}

// Verifies: NAV-003, NAV-007, CHN-009.
func TestADialogReturnsItsResult_NAV_003(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{
		buttons: map[string]string{
			"ask": steps(step("a", "openDialog", `{"route": "sheet", "params": {"n": 4}}`, `"next": "b"`), say("b", `"got " + string(steps.a.output ?? 0) + " "`)),
			"two": steps(step("a", "openBottomSheet", `{"route": "sheet", "params": {"n": 1}}`, `"next": "b"`),
				step("b", "openDialog", `{"route": "sheet", "params": {"n": 2}}`, `"next": "c"`), say("c", `string((steps.a.output ?? 0) + (steps.b.output ?? 0))`)),
		},
		pages: map[string]string{"sheet": `{"result": "int",
			"params": [{"id": "01f0c450-6c00-7000-8000-000000000941", "name": "n", "type": "int", "required": true, "mock": 1}],
			"lifecycle": {"onDispose": ` + steps(say("a", `"closed "`)) + `},
			"buttons": {"yes": ` + steps(step("a", "pop", `{"result": {"$expr": "params.n * 10"}}`, `"next": "b"`), say("b", `"never"`)) + `,
				"more": ` + steps(step("a", "openDialog", `{"route": "sheet", "params": {"n": 7}}`, `"next": "b"`), say("b", `"inner " + string(steps.a.output ?? 0) + " "`)) + `}}`},
	})
	st.press("ask")
	st.wantRoutes("home sheet")
	st.press("yes")
	st.wantLog("closed got 40 ")
	st.press("ask")
	st.press("more")
	st.wantRoutes("home sheet sheet")
	st.move()
	st.press("yes")
	st.r.back(t.Context())
	st.wantLog("closed got 40 closed inner 70 closed got 0 ")
	st.press("two")
	st.press("yes")
	st.wantRoutes("home sheet")
	st.press("yes")
	st.wantLog("closed got 40 closed inner 70 closed got 0 closed closed 30")
	st.wantProblems()
}

// Verifies: NAV-003.
func TestAResultHasTheTypeOfThePage_NAV_003(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{})
	p := *st.page("detail")
	if v, err := p.returns(int64(1)); v != nil || err == nil {
		t.Error("a page without a result type returned one")
	}
	p.result = "int"
	if v, err := p.returns(int64(1)); v != int64(1) || err != nil {
		t.Errorf("%v, %v", v, err)
	}
	if v, err := p.returns("s3cret"); v != nil || err == nil || strings.Contains(err.Error(), "s3cret") {
		t.Errorf("%v, %v", v, err)
	}
	p.result = "list<"
	if _, err := p.returns("x"); err == nil {
		t.Error("a type that does not parse was taken")
	}
}

// Verifies: NAV-006, CHN-021, I18N-002.
func TestTabsLocaleAndLogout_CHN_021(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{
		app: `{"navigation": {"shells": [{"key": "main", "tabs": [
			{"key": "first", "label": "First", "icon": {"name": "home"}, "initialRoute": "home"},
			{"key": "other", "label": "Other", "icon": {"name": "home"}, "initialRoute": "one"}]}]}}`,
		pages: map[string]string{"one": `{"buttons": {
			"away": ` + steps(step("a", "logout", `{}`, `"next": "b"`), say("b", `(user.authenticated ? "in" : "out")`)) + `}}`},
		buttons: map[string]string{
			"tab":    steps(step("a", "switchTab", `{"tab": "other"}`)),
			"locale": steps(step("a", "setLocale", `{"locale": "am-ET"}`, `"next": "b"`), step("b", "stop", `{"error": "x"}`)),
		},
	})
	st.press("locale")
	if st.s.locale.tag != "am-ET" || !slices.Equal(st.notices(), []string{"የሆነ ችግር ተፈጥሯል። እባክዎ እንደገና ይሞክሩ።"}) {
		t.Errorf("the locale is %s, the person reads %q", st.s.locale.tag, st.notices())
	}
	st.wantProblems(plxerr.ActionCustomError)
	st.press("tab")
	st.wantRoutes("one")
	st.s.setIdentity(Identity{Authenticated: true, User: map[string]json.RawMessage{"tier": json.RawMessage(`"gold"`)}})
	was := false
	st.s.handlers[hostLogoutAction] = actionHandler{run: func(_ context.Context, c *actionCall) (actionResult, error) {
		was, _ = c.session.user["authenticated"].(bool)
		return actionResult{}, nil
	}}
	st.press("away")
	st.wantLog("out")
	st.wantRoutes("")
	if !was {
		t.Error("the host was told when nobody was signed in any more")
	}
	st.wantProblems()
}

// A step that goes somewhere succeeds whatever becomes of the page, and what
// the page may not get is reported without its value.
//
// Verifies: NAV-005, CHN-008.
func TestAStepGoesOnWhereverItLed_NAV_005(t *testing.T) {
	t.Parallel()
	const params = `"params": {"itemId": "7", "secret": {"$expr": "app.token"}}`
	st := newStage(t, graphs{
		pages: map[string]string{"one": told("one", "")},
		buttons: map[string]string{
			"detail": steps(step("a", "navigate", `{"route": "detail", `+params+`}`, `"next": "b"`), say("b", `"went "`)),
			"dialog": steps(step("a", "openDialog", `{"route": "detail", `+params+`}`, `"next": "b"`), say("b", `"back "`)),
			"one":    steps(step("a", "navigate", `{"route": "one"}`)),
		},
	})
	if err := st.s.app.view().write("app.token", "s3cret", true); err != nil {
		t.Fatal(err)
	}
	st.press("detail")
	st.wantRoutes("home detail")
	top := st.s.top()
	if top.params["secret"] != "s3cret" || !top.sensitive["secret"] || top.sensitive["itemId"] {
		t.Errorf("the page's sensitive parameters are %v", top.sensitive)
	}
	st.goHome()
	// Another release wants a parameter the step does not give.
	p := st.page("detail")
	p.params = append(slices.Clone(p.params), &paramModel{name: "more", typ: p.params[0].typ, required: true})
	st.press("detail")
	st.goHome()
	st.wantRoutes("home (detail)")
	st.r.back(t.Context())
	st.press("dialog")
	st.wantRoutes("home (detail)")
	st.r.back(t.Context())
	st.wantLog("went went back ")
	problems := st.s.takeProblems()
	if len(problems) != 2 {
		t.Fatalf("%d problems", len(problems))
	}
	for _, err := range problems {
		wantCode(t, err, plxerr.RouteParametersInvalid)
		if strings.Contains(err.Error(), "s3cret") {
			t.Error("the report holds the value")
		}
	}
	// The runtime's own page is no page of the app: it is left first.
	st.press("one")
	st.s.handoff(p)
	st.r.popUntil(nil, "home")
	st.wantRoutes("home")
}

// Verifies: CHN-004.
func TestHomeLeavesEverything_CHN_004(t *testing.T) {
	t.Parallel()
	st := newStage(t, graphs{pages: map[string]string{"sheet": `{"buttons": {"ask": ` + steps(step("a", "biometricAuth", `{"reason": "?"}`)) + `}}`}, buttons: map[string]string{
		"go": steps(step("a", "openDialog", `{"route": "sheet"}`, `"next": "b"`), say("b", `"never"`)),
	}})
	st.press("go")
	st.press("ask")
	st.r.home(t.Context())
	st.wantRoutes("")
	st.wantLog("")
	if st.r.asked() != nil || len(st.r.stack) != 0 {
		t.Errorf("%d runs are left", len(st.r.stack))
	}
	st.wantProblems()
}
