// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"encoding/json"
	"maps"
	"strings"
	"testing"
	"testing/fstest"

	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// visitor is a person's session with the real runner, view and data layer.
// Each reply is taken by another instance, which has the snapshot only.
type visitor struct {
	t   testing.TB
	h   *fakeHost
	s   *Session
	r   *graphRunner
	now screen.Screen
	// last is the snapshot to go on from, and kept every one, with the
	// problems that were reported.
	last []byte
	kept []string
}

func visit(t testing.TB, rel *Release, h *fakeHost, route string) *visitor {
	t.Helper()
	p := &visitor{t: t, h: h}
	s, err := newSession(rel, h, sessionOptions{locale: "en", subject: "user:1", identity: signedIn()})
	if err != nil {
		t.Fatal(err)
	}
	p.use(s)
	if err := assign(t.Context(), s); err != nil {
		t.Fatal(err)
	}
	page, ok := rel.route(route)
	if !ok {
		t.Fatalf("no page %s", route)
	}
	if err := p.r.open(t.Context(), page, nil, nil); err != nil {
		t.Fatal(err)
	}
	p.finish()
	return p
}

// use puts the parts of a session together, as the executor does.
func (p *visitor) use(s *Session) {
	s.handlers = controlHandlers()
	maps.Copy(s.handlers, hostHandlers())
	s.loader = newLoader(s)
	p.r = newRunner(s, runnerOptions{})
	p.s, s.runner = s, p.r
}

// finish makes the screen of a reply and keeps the snapshot.
func (p *visitor) finish() {
	p.t.Helper()
	l := layer(p.s)
	for range p.s.rel.limits.Get(limits.ActionQueueLength) {
		now, err := p.s.screen()
		if err != nil {
			p.t.Fatal(err)
		}
		p.now = now
		if !l.reload(p.t.Context()) {
			break
		}
		p.r.fire(p.t.Context(), nil, p.s.top().state.view(), nil, false)
	}
	l.savePersisted(p.t.Context())
	if err := l.save(); err != nil {
		p.t.Fatal(err)
	}
	if err := p.r.save(); err != nil {
		p.t.Fatal(err)
	}
	p.last = snapshotOf(p.t, p.s)
	p.kept = append(p.kept, string(p.last))
	for _, problem := range p.s.takeProblems() {
		p.kept = append(p.kept, problem.Error())
	}
}

func (p *visitor) reply(r screen.Reply) {
	p.t.Helper()
	s, err := restore(p.s.rel, p.h, p.last)
	if err != nil {
		p.t.Fatal(err)
	}
	p.use(s)
	if err := layer(s).resume(p.t.Context()); err != nil {
		p.t.Fatal(err)
	}
	if err := p.r.resume(); err != nil {
		p.t.Fatal(err)
	}
	if err := s.reply(p.t.Context(), r); err != nil {
		p.t.Fatal(err)
	}
	p.finish()
}

func (p *visitor) press(label string) {
	p.t.Helper()
	for i, name := range strings.Split(labels(p.now), "|") {
		if name == label {
			p.reply(screen.Reply{Kind: screen.ReplyChoice, Index: i})
			return
		}
	}
	p.t.Fatalf("no option %q on\n%s", label, drawn(p.now))
}

func (p *visitor) wants(kind screen.PromptKind, parts ...string) {
	p.t.Helper()
	all := drawn(p.now)
	if p.now.Prompt == nil || p.now.Prompt.Kind != kind {
		p.t.Fatalf("the prompt is another one:\n%s", all)
	}
	for _, x := range parts {
		if !strings.Contains(all, x) {
			p.t.Errorf("%q is not on\n%s", x, all)
		}
	}
}

// flowSteps are what the button "Add" of the page does: it creates a task,
// keeps its title, tells the person, asks who they are and pays.
const flowSteps = `[
	{"id": "create", "action": "apiCall", "input": {"operation": "tasks.createTask", "input": {"title": "New"}}, "onSuccess": "keep"},
	{"id": "keep", "action": "kvSet", "input": {"key": "last", "value": {"$expr": "steps.create.output"}}, "onSuccess": "tell"},
	{"id": "tell", "action": "sendSms", "input": {"template": "receipt", "params": {"ref": "t-9", "count": 2}}, "onSuccess": "prove"},
	{"id": "prove", "action": "biometricAuth", "input": {"reason": "To pay the fee"}, "branches": {"success": "pay", "failure": "left"}, "onError": "left"},
	{"id": "pay", "action": "apiCall", "input": {"operation": "payments.pay", "input": {"amount": "5.00", "currency": "ETB", "payee": "Plux", "memo": null}}, "onSuccess": "count", "onError": "left"},
	{"id": "count", "action": "setState", "input": {"path": "app.visits", "value": {"$expr": "app.visits + 1"}}, "onSuccess": "again"},
	{"id": "again", "action": "refreshData", "input": {"source": "count"}, "onSuccess": "done"},
	{"id": "done", "action": "showSnackbar", "input": {"message": "Paid"}},
	{"id": "left", "action": "showSnackbar", "input": {"message": {"$expr": ERROR}}}
]`

// flowProject gives the button "Add" of the host project these steps.
func flowProject(t testing.TB, steps string) fstest.MapFS {
	t.Helper()
	m := hostProject(t)
	editDoc(t, m, tasksFile, func(doc map[string]any) {
		body := doc["root"].(map[string]any)["slots"].(map[string]any)["body"].(map[string]any)
		for _, x := range body["children"].([]any) {
			if n := x.(map[string]any); n["testId"] == "add" {
				n["events"] = map[string]any{"onPressed": map[string]any{"steps": parse[[]any](t, steps)}}
			}
		}
	})
	return m
}

func flowRelease(t testing.TB) *Release {
	t.Helper()
	left, err := json.Marshal(`"Left: " + ` + kind("steps.pay.error?.kind"))
	if err != nil {
		t.Fatal(err)
	}
	rel := openProject(t, flowProject(t, strings.Replace(flowSteps, "ERROR", string(left), 1)))
	rel.app.sensitiveFields["Holder"] = map[string]bool{"account": true}
	return rel
}

// Verifies: CHN-009, CHN-014, CHN-015, CHN-027, USSD-020, USSD-027.
// A graph calls the backend, keeps a value, sends an SMS and asks for the
// PIN, twice, through the runner and the view, with every reply taken by
// another instance. Nothing is done twice, and the PIN is in no snapshot.
func TestGraphWithTheHost_CHN_009(t *testing.T) {
	t.Parallel()
	rel, h := flowRelease(t), hostWith(upstream())
	h.store = newMemoryStore()
	institution(h)
	p := visit(t, rel, h, "tasks")
	p.wants(screen.PromptChoice, "Count 3", "Me Ada", "Add")
	loaded := len(h.calls)

	p.press("Add")
	p.wants(screen.PromptSecret, "To pay the fee", "What you type can be seen on the screen.")
	pin := func(text string) { t.Helper(); p.reply(screen.Reply{Kind: screen.ReplySecret, Text: text}) }
	pin("SECRET-0000")
	p.wants(screen.PromptSecret, "To pay the fee", "Attempts left: 2")
	pin(typedPIN)
	p.wants(screen.PromptSecret, "Confirm the payment", "Amount: 5.00 ETB", "To: Plux")
	h.call = func(c Call) (Response, error) {
		if c.DataSource == "count" {
			return Response{Status: 200, Body: []byte(`{"total": 4}`)}, nil
		}
		return answers(upstream())(c)
	}
	pin(typedPIN)
	p.wants(screen.PromptChoice, "Paid", "Count 4", "Add")

	made := map[string]Call{}
	for _, c := range h.calls[loaded:] {
		if c.Operation != "" {
			if _, twice := made[c.Operation]; twice {
				t.Errorf("%s was called twice", c.Operation)
			}
			made[c.Operation] = c
		}
	}
	create, pay := made["createTask"], made["pay"]
	if create.IdempotencyKey == "" || pay.IdempotencyKey == "" || create.IdempotencyKey == pay.IdempotencyKey || create.Approval != nil {
		t.Errorf("the calls are %+v and %+v", create, pay)
	}
	if pay.Approval == nil || pay.Approval.ChallengeID != "ch-1" || string(h.approved[0].Summary) != `{"amount":"5.00","currency":"ETB","payee":"Plux"}` {
		t.Errorf("the payment carries %+v", pay.Approval)
	}
	if len(h.sms) != 1 || h.sms[0].Text != "Receipt t-9 x2" {
		t.Errorf("sent %+v", h.sms)
	}
	wantValue(t, "the kept task", kv("kvGet", "last", nil).must(t, p.s).output, pxl.Map{"id": "9", "title": "New", "done": false})
	wantValue(t, "the visits", p.s.app.values["visits"], int64(1))
	if len(h.store.(*memoryStore).records["app/state"]) != 1 {
		t.Error("the persisted state was not stored")
	}
	p.press("Show more")
	if text := drawn(p.now); strings.Count(text, `"One"`) != 2 {
		t.Errorf("the next page of a source from a snapshot gives\n%s", text)
	}
	for _, text := range append(p.kept, drawn(p.now)) {
		if strings.Contains(text, "SECRET") {
			t.Fatal("what was typed for a PIN is in a snapshot, a problem or a screen")
		}
	}
}

// Verifies: CHN-009, CHN-019.
// An error of the host is what the steps and the person see of it. Going
// back from a PIN takes the branch a device's failure takes, and going back
// from a payment is an error of its step.
func TestGraphWithTheHostFails_CHN_019(t *testing.T) {
	t.Parallel()
	rel, h := flowRelease(t), hostWith(upstream())
	institution(h)
	p := visit(t, rel, h, "tasks")
	p.press("Add")
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	p.wants(screen.PromptChoice, "Left: ?")
	p.press("Add")
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: typedPIN})
	p.reply(screen.Reply{Kind: screen.ReplyBack})
	p.wants(screen.PromptChoice, "Left: cancelled")
	p.press("Add")
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: typedPIN})
	h.call = func(Call) (Response, error) { return Response{Status: 503, Body: []byte(`{"detail": "SECRET"}`)}, nil }
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: typedPIN})
	p.wants(screen.PromptChoice, "Left: http")
	if strings.Contains(strings.Join(p.kept, "\n"), "SECRET") {
		t.Error("a snapshot or a problem holds the answer of an upstream or the PIN")
	}
}

// Verifies: CHN-009.
// A trigger that waits for data hears of what was loaded again after a
// reply, once, and never of what a snapshot gave back. What a sensitive
// source gave it is sensitive.
func TestDataTriggers_CHN_009(t *testing.T) {
	t.Parallel()
	m := flowProject(t, `[{"id": "other", "action": "setState", "input": {"path": "app.chosen", "value": "b"}}]`)
	editDoc(t, m, tasksFile, func(doc map[string]any) {
		doc["triggers"] = parse[map[string]any](t, `{"dataSources": {
			"item": {"onLoaded": {"steps": [{"id": "say", "action": "showSnackbar", "input": {"message": {"$expr": "\"Item \" + app.chosen"}}}]}},
			"secretly": {"onLoaded": {"steps": [{"id": "hold", "action": "biometricAuth", "input": {"reason": "Why"}}]}}
		}}`)
	})
	rel, h := openProject(t, m), hostWith(upstream())
	rel.app.sensitiveFields["Holder"] = map[string]bool{"account": true}
	institution(h)
	p := visit(t, rel, h, "tasks")
	p.wants(screen.PromptSecret, "Why")
	p.reply(screen.Reply{Kind: screen.ReplySecret, Text: typedPIN})
	p.wants(screen.PromptChoice, "Item a/1")
	p.press("Add")
	if text := drawn(p.now); strings.Contains(text, "Item a/1") || strings.Count(text, "Item b") != 1 {
		t.Errorf("after another choice the screen is\n%s", text)
	}
	if strings.Contains(strings.Join(p.kept, "\n"), "SECRET") {
		t.Error("the value of a sensitive source is in a snapshot")
	}
}
