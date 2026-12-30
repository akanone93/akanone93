// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
)

// upstream has an answer for every source of the test project.
func upstream() map[string]string {
	return map[string]string{ //nolint:gosec // G101: made-up answers of a test server.
		"tasks":            `{"items": [{"id": "1", "title": "One", "done": false, "extra": 1}, {"id": "2", "title": "Two", "done": true}], "next": "c2", "more": true}`,
		"count":            `{"total": 3}`,
		"profile":          `{"data": {"me": {"name": "Ada"}}}`,
		"item":             `{"id": "1", "title": "One", "done": false}`,
		"first":            `{"list": [{"name": "a"}, {"name": "b"}]}`,
		"payments":         `10.0`,
		"secretly":         `{"name": "Ada", "account": "SECRET-account"}`,
		"tasks.createTask": `{"id": "9", "title": "New", "done": false}`,
		"tasks.deleteTask": ``,
		"profile.rename":   `{"data": {"rename": {"name": "Eve"}}}`,
		"payments.pay":     `{"receipt": {"ref": "r-1", "at": "2026-03-14T09:30:00Z", "fee": 2}}`,
		"payments.note":    `{"ref": "n", "at": null, "fee": "0.50"}`,
	}
}

func scoring(i Invocation) (json.RawMessage, error) {
	return json.RawMessage(`{"score": 12, "seen": ` + string(i.Input) + `}`), nil
}

func hostWith(m map[string]string) *fakeHost {
	return &fakeHost{call: answers(m), invoke: scoring, store: newMemoryStore()}
}

func callsOf(h *fakeHost, source string) []Call {
	var out []Call
	for _, c := range h.calls {
		if c.DataSource == source {
			out = append(out, c)
		}
	}
	return out
}

// Verifies: CHN-009.
// Each kind of source is asked as a device asks it, through the gateway, and
// its answer is mapped to the declared type.
func TestLoad_CHN_009(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(upstream())
	s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
	loadAll(t, s)
	for source, want := range map[string]pxl.Value{
		"tasks":   pxl.List{pxl.Map{"id": "1", "title": "One", "done": false}, pxl.Map{"id": "2", "title": "Two", "done": true}},
		"count":   int64(3),
		"profile": pxl.Map{"name": "Ada"}, "fixed": int64(7), "first": "b", "payments": int64(10), "score": int64(12),
		"item":     pxl.Map{"id": "1", "title": "One", "done": false},
		"secretly": pxl.Map{"name": "Ada", "account": "SECRET-account"},
	} {
		got := dataOf(s, source)
		wantValue(t, source, got["value"], want)
		if got["status"] != "ready" || got["error"] != nil || got["loading"] != false {
			t.Errorf("%s ends as %v with the error %v", source, got["status"], got["error"])
		}
	}
	if dataOf(s, "tasks")["hasMore"] != true || dataOf(s, "count")["hasMore"] != false {
		t.Error("hasMore does not follow the answers")
	}
	for source, want := range map[string]Call{
		"tasks":   {Method: "GET", Path: "/tasks?filter=open&limit=2", Header: map[string]string{"accept": "application/json", "accept-language": "en"}},
		"item":    {Method: "GET", Path: "/tasks/a%2F1?tags=a+b&tags=c", Header: map[string]string{"accept": "application/json"}},
		"first":   {Method: "GET", Path: "/first?n=7", Header: map[string]string{"accept": "application/json"}},
		"profile": {Method: "POST", Path: "/graphql", Header: map[string]string{"accept": "application/json", "content-type": "application/json"}, Body: []byte(`{"query":"query Me { me { name } }","variables":{}}`)},
	} {
		got := callsOf(h, source)
		if len(got) != 1 {
			t.Fatalf("%s was asked %d times", source, len(got))
		}
		c := got[0]
		if c.Plugin != "shop" || c.Method != want.Method || c.Path != want.Path || string(c.Body) != string(want.Body) || !maps.Equal(c.Header, want.Header) || c.IdempotencyKey != "" {
			t.Errorf("%s was asked with %+v", source, c)
		}
	}
	if i := h.invocations[0]; i.Plugin != "shop" || i.Function != "shop.score" || string(i.Input) != `{"id":"a/1"}` {
		t.Errorf("the function was called with %+v", i)
	}
	wantFailed(t, s, "strict", plxerr.AssuranceInsufficient)
}

// wantFailed checks that the failure of a source was reported once and is
// shown.
func wantFailed(t *testing.T, s *Session, source string, code plxerr.Code) {
	t.Helper()
	n := 0
	for _, p := range s.problems {
		var e *plxerr.Error
		if errors.As(p, &e) && e.Details["source"] == source {
			wantCode(t, p, code)
			n++
		}
	}
	if n != 1 {
		t.Errorf("%s reported %d problems", source, n)
	}
	if d := dataOf(s, source); d["status"] != "error" || d["error"] == nil {
		t.Errorf("%s shows no error: %v", source, d)
	}
}

// Verifies: CHN-009.
// A source is fetched once per opening, and again only when its request
// reads something else.
func TestReload_CHN_009(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(upstream())
	s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
	loadAll(t, s)
	before := len(h.calls)
	loadAll(t, s)
	if layer(s).reload(t.Context()) || len(h.calls) != before {
		t.Fatalf("%d calls for nothing", len(h.calls)-before)
	}
	if err := s.top().state.view().write("app.chosen", "z", false); err != nil {
		t.Fatal(err)
	}
	if !layer(s).reload(t.Context()) {
		t.Error("a changed parameter is no reason to load")
	}
	if got := h.calls[before:]; len(got) != 1 || got[0].Path != "/tasks/z?tags=a+b&tags=c" || len(h.invocations) != 1 {
		t.Errorf("reloaded with %+v and %d invocations", got, len(h.invocations))
	}
}

// withConfig changes a literal of a source's configuration.
func withConfig(name string, v pxl.Value) func(m *sourceModel) {
	return func(m *sourceModel) {
		c := *m.config
		c.entries = []entryModel{{name: name, value: &valueModel{literal: v}}}
		for _, e := range m.config.entries {
			if e.name != name {
				c.entries = append(c.entries, e)
			}
		}
		m.config = &c
	}
}

// loadFailure is a source that has no value, and why.
type loadFailure struct {
	name, source string
	call         func(Call) (Response, error)
	change       func(m *sourceModel)
	code         plxerr.Code
	kind         string
	status       pxl.Value
}

func loadFailures() []loadFailure {
	reply := func(status int, body string) func(Call) (Response, error) {
		return func(Call) (Response, error) { return Response{Status: status, Body: []byte(body)}, nil }
	}
	fail := func(err error) func(Call) (Response, error) {
		return func(Call) (Response, error) { return Response{}, err }
	}
	return []loadFailure{
		{name: "an error status", source: "count", call: reply(503, `"SECRET"`), code: plxerr.DataHTTPError, kind: "http", status: int64(503)},
		{name: "not signed in any more", source: "tasks", call: reply(401, ``), code: plxerr.DataUnauthorised, kind: "http", status: int64(401)},
		{name: "not JSON", source: "count", call: reply(200, `SECRET`), code: plxerr.DataMappingFailed, kind: "validation"},
		{name: "another type", source: "item", call: reply(200, `{"id": "SECRET", "title": 5, "done": true}`), code: plxerr.DataMappingFailed, kind: "validation"},
		{name: "nothing at the selector", source: "first", call: reply(200, `{"list": ["SECRET"]}`), code: plxerr.DataMappingFailed, kind: "validation"},
		{name: "null", source: "item", call: reply(200, ``), code: plxerr.DataMappingFailed, kind: "validation"},
		{name: "a GraphQL error", source: "profile", call: reply(200, `{"data": null, "errors": [{"message": "SECRET"}]}`), code: plxerr.DataGraphQLError, kind: "http"},
		{name: "a malformed GraphQL answer", source: "profile", call: reply(200, `[1]`), code: plxerr.DataMappingFailed, kind: "validation"},
		{name: "too large", source: "count", call: reply(200, `"`+strings.Repeat("x", 5<<20)+`"`), code: plxerr.DataSizeExceeded, kind: "validation"},
		{name: "refused by the gateway", source: "count", call: fail(plxerr.New(plxerr.GatewayRateLimited, "SECRET")), code: plxerr.GatewayRateLimited, kind: "http"},
		{name: "a broken line", source: "count", call: fail(errors.New("SECRET")), code: plxerr.DataNetworkFailed, kind: "network"},
		{name: "too slow", source: "count", call: fail(fmt.Errorf("call: %w", context.DeadlineExceeded)), code: plxerr.DataRequestTimeout, kind: "timeout"},
		{name: "stopped", source: "count", call: fail(context.Canceled), code: plxerr.ActionCancelled, kind: "cancelled"},
		{name: "a direct route", source: "item", change: withConfig("route", "direct"), code: plxerr.DirectDataSourceRefused, kind: "permission"},
		{name: "a stream", source: "count", change: func(m *sourceModel) { m.kind = fbs.DataSourceKindWebsocket }, code: plxerr.ChannelElementRefused, kind: "custom"},
		{name: "no value for the path", source: "item", change: withConfig("path", "/tasks/{gone}"), code: plxerr.ActionValueInvalid, kind: "validation"},
		{name: "an unknown response type", source: "count", change: withConfig("responseType", "Gone"), call: reply(200, `{"total": 1}`), code: plxerr.DataMappingFailed, kind: "validation"},
		{name: "a function that is not granted", source: "score", change: withConfig("function", "shop.other"), code: plxerr.FunctionCapabilityDenied, kind: "permission"},
		{name: "no function", source: "score", change: withConfig("function", ""), code: plxerr.DataSourceUnavailable, kind: "custom"},
	}
}

// Verifies: CHN-019.
// A failure is data with the code and kind a device gives it, a direct route
// is refused before anything is sent, and no failure repeats what the
// upstream said.
func TestLoadFailures_CHN_019(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	for _, tc := range loadFailures() {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			h := hostWith(nil)
			h.call = tc.call
			s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
			sc := s.plugins[shopID]
			m := *sc.source(tc.source)
			if tc.change != nil {
				tc.change(&m)
			}
			sc.decl.sources = []*sourceModel{&m}
			loadAll(t, s)
			loadAll(t, s)
			wantFailed(t, s, tc.source, tc.code)
			if tc.call == nil && len(h.calls) != 0 {
				t.Error("a refused source was asked")
			}
			wantFailure(t, s.problems[0], tc.code, tc.kind)
			e := dataOf(s, tc.source)["error"].(pxl.Map)
			wantValue(t, "kind", e["kind"], tc.kind)
			wantValue(t, "status", e["status"], tc.status)
			if strings.Contains(fmt.Sprint(e), "SECRET") {
				t.Errorf("the page sees %v", e)
			}
		})
	}
}

// Verifies: CHN-009.
// refreshData appends the next page, stops at the last one, and keeps the
// value when a load fails.
func TestRefreshData_CHN_009(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(upstream())
	s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
	loadAll(t, s)
	more := hostStep{name: "refreshData", input: pxl.Map{"source": "tasks", "more": true}}
	h.call = answers(map[string]string{"tasks": `{"items": [{"id": "3", "title": "Three", "done": false}], "next": null, "more": false}`})
	more.must(t, s)
	if p := h.calls[len(h.calls)-1].Path; p != "/tasks?after=c2&filter=open&limit=2" {
		t.Errorf("the second page was asked at %s", p)
	}
	d := dataOf(s, "tasks")
	if list := d["value"].(pxl.List); len(list) != 3 || d["hasMore"] != false {
		t.Errorf("after the second page there are %d items, more %v", len(list), d["hasMore"])
	}
	before := len(h.calls)
	more.must(t, s)
	if len(h.calls) != before {
		t.Error("asked for a page after the last")
	}
	h.call = answers(nil)
	_, err := hostStep{name: "refreshData", input: pxl.Map{"source": "tasks"}}.run(t, s)
	wantFailure(t, err, plxerr.DataHTTPError, "http")
	d = dataOf(s, "tasks")
	if len(d["value"].(pxl.List)) != 3 || d["status"] != "ready" || d["error"] == nil {
		t.Errorf("a failed reload leaves %v", d)
	}
	_, err = hostStep{name: "refreshData", input: pxl.Map{"source": "gone"}}.run(t, s)
	wantFailure(t, err, plxerr.DataSourceUnavailable, "custom")
	_, err = hostStep{name: "refreshData", input: pxl.Map{"source": int64(1)}}.run(t, s)
	wantFailure(t, err, plxerr.ActionValueInvalid, "validation")
}

func TestPageParams(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name string
		page pageSpec
		raw  string
		n    int
		next pxl.Map
		more bool
	}{
		{"numbers", pageSpec{style: pageByNumber, size: 2, first: 1, sizeParam: "size", numberParam: "page"}, `{}`, 2, pxl.Map{"size": int64(2), "page": int64(2)}, true},
		{"the last number", pageSpec{style: pageByNumber, size: 2, first: 0, numberParam: "page"}, `{}`, 1, pxl.Map{"page": int64(1)}, false},
		{"offsets", pageSpec{style: pageByOffset, size: 3, offsetParam: "from"}, `{}`, 3, pxl.Map{"from": int64(3)}, true},
		{"a cursor", pageSpec{style: pageByCursor, size: 3, cursorParam: "after", nextCursor: "page.next"}, `{"page": {"next": 41}}`, 1, pxl.Map{"after": int64(41)}, true},
		{"no cursor", pageSpec{style: pageByCursor, size: 3, cursorParam: "after", nextCursor: "next"}, `{}`, 3, pxl.Map{}, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			raw, _ := readJSON([]byte(tc.raw))
			var at sourceLoad
			if more := at.advance(&tc.page, raw, tc.n); more != tc.more {
				t.Errorf("more is %v", more)
			}
			wantValue(t, "the next page", at.pageParams(&tc.page), tc.next)
		})
	}
}

// Verifies: CHN-014.
// An operation maps its input as a device does, and the key of a call that
// changes something is that of the step's execution.
func TestAPICall_CHN_014(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(upstream())
	s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
	create := hostStep{name: "apiCall", key: "run-1/create", input: pxl.Map{"operation": "tasks.createTask", "input": pxl.Map{"title": "Écrire <b>"}}}
	res := create.must(t, s)
	wantValue(t, "the output", res.output, pxl.Map{"id": "9", "title": "New", "done": false})
	create.must(t, s)
	create.key = "run-2/create"
	create.must(t, s)
	if a, b, c := h.calls[0], h.calls[1], h.calls[2]; a.IdempotencyKey != "run-1/create" || b.IdempotencyKey != a.IdempotencyKey || c.IdempotencyKey == a.IdempotencyKey {
		t.Errorf("the keys are %q, %q and %q", a.IdempotencyKey, b.IdempotencyKey, c.IdempotencyKey)
	}
	if c := h.calls[0]; c.Method != "POST" || c.Path != "/tasks" || c.Operation != "createTask" || string(c.Body) != `{"title":"Écrire <b>"}` {
		t.Errorf("created with %+v", c)
	}
	res = hostStep{name: "apiCall", input: pxl.Map{"operation": "tasks.deleteTask", "input": pxl.Map{"id": "4 5", "title": "x", "done": true}}}.must(t, s)
	if c := h.calls[3]; res.output != nil || c.Method != "DELETE" || c.Path != "/tasks/4%205?done=true&title=x" || c.Body != nil {
		t.Errorf("deleted with %+v", c)
	}
	res = hostStep{name: "apiCall", input: pxl.Map{"operation": "profile.rename", "input": pxl.Map{"title": "Eve"}}, sensitive: []string{"input"}}.must(t, s)
	if c := h.calls[4]; c.IdempotencyKey == "" || !strings.HasSuffix(string(c.Body), `"variables":{"title":"Eve"}}`) || !res.sensitive {
		t.Errorf("renamed with %+v", c)
	}
	res = hostStep{name: "apiCall", input: pxl.Map{"operation": "payments.note"}}.must(t, s)
	wantValue(t, "the note", res.output, pxl.Map{"ref": "n", "at": nil, "fee": decimal.New(50, 2)})
	if c := h.calls[5]; c.IdempotencyKey != "" {
		t.Error("a call that changes nothing has an idempotency key")
	}
}

func TestAPICallRefused(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(map[string]string{"tasks.createTask": `{"id": 1}`})
	s := hostSession(t, r, h, "tasks", sessionOptions{})
	run := func(op pxl.Value, input pxl.Value) error {
		_, err := hostStep{name: "apiCall", input: pxl.Map{"operation": op, "input": input}}.run(t, s)
		return err
	}
	wantFailure(t, run("tasks.gone", nil), plxerr.DataSourceUnavailable, "custom")
	wantFailure(t, run("tasks", nil), plxerr.DataSourceUnavailable, "custom")
	wantFailure(t, run(nil, nil), plxerr.ActionValueInvalid, "validation")
	wantFailure(t, run("tasks.createTask", pxl.Map{"title": "x"}), plxerr.DataUnauthorised, "http")
	if len(h.calls) != 0 {
		t.Error("a call without a token left the session")
	}
	s.setIdentity(signedIn())
	wantFailure(t, run("tasks.createTask", pxl.Map{"title": "x"}), plxerr.DataMappingFailed, "validation")
	wantFailure(t, run("tasks.createTask", pxl.Map{"title": strings.Repeat("x", 2<<20)}), plxerr.DataSizeExceeded, "validation")
	wantFailure(t, run("tasks.deleteTask", pxl.Map{"id": ".."}), plxerr.ActionValueInvalid, "validation")
	s.loader = nil
	wantFailure(t, run("tasks.createTask", nil), plxerr.DataSourceUnavailable, "custom")
}

// Verifies: CHN-009.
// What was loaded is in the snapshot and is not asked for again; a value
// with a sensitive field is not in it, and is asked for.
func TestSnapshotOfData_CHN_009(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	h := hostWith(upstream())
	h.call = func(c Call) (Response, error) {
		if c.DataSource == "count" {
			return Response{Status: 500}, nil
		}
		return answers(upstream())(c)
	}
	s := hostSession(t, r, h, "tasks", sessionOptions{identity: signedIn()})
	loadAll(t, s)
	if err := layer(s).save(); err != nil {
		t.Fatal(err)
	}
	data := snapshotOf(t, s)
	if strings.Contains(string(data), "SECRET") {
		t.Fatal("the snapshot holds a sensitive value")
	}
	later := hostWith(map[string]string{"secretly": `{"name": "Ada", "account": "SECRET-2"}`, "tasks": `{"items": [], "next": null, "more": false}`}) //nolint:gosec // G101: made-up answers of a test server.
	back, err := restore(r, later, data)
	if err != nil {
		t.Fatal(err)
	}
	back.loader, back.handlers = newLoader(back), hostHandlers()
	if err := layer(back).resume(t.Context()); err != nil {
		t.Fatal(err)
	}
	for _, source := range []string{"tasks", "count", "profile", "item", "fixed", "score", "strict"} {
		wantValue(t, source, dataOf(back, source), dataOf(s, source))
	}
	if len(later.calls) != 1 || later.calls[0].DataSource != "secretly" || len(later.invocations) != 0 {
		t.Errorf("a resumed session asked for %+v", later.calls)
	}
	wantValue(t, "the account", valueAt(dataOf(back, "secretly"), []string{"value", "account"}), "SECRET-2") //nolint:gosec // G101: made-up answers of a test server.
	if changes := back.app.takeChanges(); len(changes) != 0 {
		t.Errorf("resuming changed the state: %v", changes)
	}
	if layer(back).reload(t.Context()) {
		t.Error("a resumed session loads again")
	}
	hostStep{name: "refreshData", input: pxl.Map{"source": "tasks", "more": true}}.must(t, back)
	if p := later.calls[len(later.calls)-1].Path; p != "/tasks?after=c2&filter=open&limit=2" {
		t.Errorf("the page after a snapshot was asked at %s", p)
	}
}

func TestResumeRefused(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	for name, part := range map[string]string{
		"no object":          `"x"`,
		"another version":    `{"v": 99, "scopes": {}}`,
		"an unknown field":   `{"v": 1, "scopes": {}, "more": 1}`,
		"an unknown scope":   `{"v": 1, "scopes": {"page/7/x": {}}}`,
		"an unknown source":  `{"v": 1, "scopes": {"app": {"gone": {}}}}`,
		"another type":       `{"v": 1, "scopes": {"plugin/` + shopID + `": {"count": {"value": "SECRET"}}}}`,
		"a sensitive source": `{"v": 1, "scopes": {"plugin/` + shopID + `": {"secretly": {"value": {"name": "x", "account": "SECRET"}}}}}`,
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			s := hostSession(t, r, hostWith(nil), "tasks", sessionOptions{})
			s.parts[dataPart] = json.RawMessage(strings.Replace(part, `"v": 1`, fmt.Sprintf(`"v": %d`, snapshotVersion), 1))
			err := layer(s).resume(t.Context())
			if err == nil || strings.Contains(err.Error(), "SECRET") {
				t.Errorf("resumed with %v", err)
			}
		})
	}
}

// Verifies: CHN-009.
// A value of a sensitive field of a source is sensitive wherever it is read.
func TestSensitiveData_CHN_009(t *testing.T) {
	t.Parallel()
	r := openHostProject(t)
	s := hostSession(t, r, hostWith(upstream()), "tasks", sessionOptions{})
	e := s.top().state.view()
	for path, want := range map[string]bool{
		"data": true, "data.secretly": true, "data.secretly.value": true, "data.secretly.value.account": true,
		"data.secretly.value.name": false, "data.secretly.error": false, "data.tasks.value": false, "data.gone": false,
	} {
		if got := e.sensitivePath(strings.Split(path, ".")); got != want {
			t.Errorf("%s is sensitive: %v", path, got)
		}
	}
}
