// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal_test

import (
	"context"
	"encoding/json"
	"errors"
	"net/http"
	"regexp"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ai/ops"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/proposal"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// selection finds the aliases of what the person selected and of the
// document it is in.
var selection = regexp.MustCompile(`The person selected (\S+) in the page ([a-z]\d+)\.`)

// editing answers with operations on the selection, <node>, and its page,
// <page>.
func editing(operations string) func(*http.Request, string) (int, string) {
	return func(_ *http.Request, body string) (int, string) {
		m := selection.FindStringSubmatch(body)
		if m == nil {
			return http.StatusTeapot, ""
		}
		text := strings.NewReplacer("<node>", m[1], "<page>", m[2]).Replace(operations)
		return http.StatusOK, `{"kind":"final","summary":"Changed it.","operations":[` + text + `]}`
	}
}

// Operations of the model.
const (
	setText    = `{"op":"setValue","target":"<node>","path":"/props/data","value":"Your plan"}`
	setTitle   = `{"op":"setValue","target":"<page>","path":"/title","value":"My account"}`
	dropGuards = `{"op":"unsetValue","target":"<page>","path":"/routeOptions/guards"}`
)

// number returns what a person calls a change by.
func number(c ops.Change) int32 { return int32(c.ID) } //nolint:gosec // a test

// Verifies: AI-001, AI-005, AI-006, AI-041.
func TestARequestBecomesAnEditOfTheDraft_AI_005(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	p := w.start(w.ask("A page with a counter"))
	if p.Status != proposal.Queued || p.UserID != w.ada.UserID || !slices.Equal(w.queued, []string{p.ID}) || p.ExpiresAt.Sub(w.Now).Round(time.Second) != 30*24*time.Hour {
		t.Fatalf("a request waits in the queue: %+v, %q", p, w.queued)
	}
	if got := w.document(counter); got != "" {
		t.Fatal("asking writes nothing")
	}
	p = w.run(p.ID)
	if p.Status != proposal.Ready || p.Summary != "Added a page." || len(p.Changes) != 1 || p.Changes[0].File != counter || p.PromptVersion == "" ||
		p.Provider != "first" || p.Model != "first-model" || p.Calls != 1 || p.Usage.InputTokens != 500 || p.Usage.OutputTokens != 70 || p.Usage.Estimated {
		t.Fatalf("the proposal says what it does and who made it: %+v", p)
	}
	if got := w.document(counter); got != "" {
		t.Fatal("a proposal writes nothing")
	}
	if n := w.count(`SELECT count(*) FROM ai_answers`); n != 0 {
		t.Errorf("%d answers are kept after the end", n)
	}

	preview, err := w.svc.Preview(ctx, w.ada, p.ID, nil)
	if err != nil || len(preview.Conflicts) != 0 {
		t.Fatalf("Preview: %+v, %v", preview, err)
	}
	var paths []string
	for i, d := range preview.After {
		if paths = append(paths, d.Path); preview.Before[i].Path != d.Path || len(d.Content) == 0 {
			t.Errorf("before and after go together: %s", d.Path)
		}
	}
	if want := []string{counter, "plugins/welcome/plugin.json"}; !slices.Equal(paths, want) || len(preview.Before[0].Content) != 0 {
		t.Errorf("the preview shows %q, want %q", paths, want)
	}

	// Without the lock nothing is written, and the proposal stays open.
	if _, err := w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab}); err == nil {
		t.Fatal("an edit needs the draft's lock")
	}
	w.lock(w.plugin.ID)
	done, err := w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab, EditorSession: "studio-1", Step: "step-1"})
	if err != nil {
		t.Fatal(err)
	}
	if done.Proposal.Status != proposal.Applied || !slices.Equal(done.Proposal.Accepted, []int32{1}) || len(done.Drafts) != 1 || done.Drafts[0].PluginID != w.plugin.ID || len(done.Conflicts) != 0 {
		t.Errorf("applied: %+v", done)
	}
	if got := w.document(counter); !strings.Contains(got, `"key":"counter"`) {
		t.Errorf("the page is not in the draft: %q", got)
	}
	if n := w.count(`SELECT count(*) FROM snapshots WHERE proposal_id = $1 AND editor_session_id = 'studio-1'`, storage.MustUUID(p.ID)); n != 1 {
		t.Errorf("%d steps of the history name the proposal", n)
	}
	_, err = w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab})
	wantCode(t, err, plxerr.AIProposalClosed)

	for action, detail := range map[audit.Action]string{
		audit.AIRequested:       "task=page",
		audit.AIAnswered:        `task=page outcome=ready provider="first" model="first-model" calls=1 inputTokens=500 outputTokens=70`,
		audit.AIProposalApplied: "accepted=1 of=1 conflicts=0",
	} {
		if got := w.Audit(t, action); len(got) != 1 || got[0].TargetID != p.ID || got[0].Detail != detail {
			t.Errorf("%s: %+v", action, got)
		}
	}
	if len(w.ended) != 1 || w.ended[0].Status != proposal.Ready || w.ended[0].Task != prompts.Page || !slices.Equal(w.called, []int{500}) {
		t.Errorf("the metrics get %+v, %v", w.ended, w.called)
	}
}

// The pages of a plugin that was just created come as one proposal: a page
// that is new, the blank first page with its content, and the way between
// them. Accepting it is one step of the history.
//
// Verifies: AI-005, AI-010.
func TestAPluginGetsItsPages_AI_010(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	shop, err := w.docs.CreateStarterPlugin(ctx, w.Owner, w.App, "shop", "Shop")
	if err != nil {
		t.Fatal(err)
	}
	blank := regexp.MustCompile(`shop/home: route shop\(\), still empty with the root (n\d+), entry page`)
	w.says(func(_ *http.Request, body string) (int, string) {
		root := blank.FindStringSubmatch(body)
		if root == nil {
			t.Error("the model must learn which page is still empty")
			return http.StatusOK, question
		}
		return http.StatusOK, `{"kind":"final","summary":"Built the shop.","operations":[` +
			`{"op":"createDocument","plugin":"shop","document":{"kind":"page","key":"product","route":"product","pageKind":"screen","title":"Product","params":[{"name":"name","type":"string","required":true,"mock":"Tea"}],"root":{"type":"Text","props":{"data":{"$expr":"params.name"}}}}},` +
			`{"op":"insertNode","parent":"` + root[1] + `","slot":"body","node":{"type":"FilledButton","slots":{"child":{"type":"Text","props":{"data":"Tea"}}},"events":{"onPressed":{"steps":[{"id":"open","action":"navigate","input":{"route":"product","params":{"name":"Tea"}}}]}}}}]}`
	})
	ask := w.ask("Show our products, and one of them")
	ask.PluginID, ask.Task = shop.ID, prompts.Plugin
	p := w.run(w.start(ask).ID)
	if p.Status != proposal.Ready || len(p.Changes) != 2 || p.Repairs != 0 || !strings.HasPrefix(p.PromptVersion, "plugin-") {
		t.Fatalf("got %+v", p)
	}
	if _, _, err := w.docs.AcquireScopedLock(ctx, w.ada, w.App, shop.ID, tab, "", false); err != nil {
		t.Fatal(err)
	}
	if done, err := w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab, EditorSession: "studio-1", Step: "step-1"}); err != nil || done.Proposal.Status != proposal.Applied || len(done.Conflicts) != 0 {
		t.Fatalf("applied: %+v, %v", done, err)
	}
	read := func(path string) (doc struct {
		ID    string
		Pages []string
	},
	) {
		got, err := w.docs.GetDocument(ctx, w.ada, w.App, shop.ID, path)
		if err != nil {
			t.Fatal(err)
		}
		if err := json.Unmarshal(got.Content, &doc); err != nil {
			t.Fatal(err)
		}
		return doc
	}
	product, home := read("plugins/shop/pages/product.page.json"), read("plugins/shop/pages/home.page.json")
	if got := read("plugins/shop/plugin.json").Pages; !slices.Equal(got, []string{home.ID, product.ID}) {
		t.Errorf("the plugin lists %q", got)
	}
	if n := w.count(`SELECT count(*) FROM snapshots WHERE proposal_id = $1`, storage.MustUUID(p.ID)); n != 1 {
		t.Errorf("accepting is one step, not %d", n)
	}
}

// Verifies: AI-005, AI-040, AI-044.
func TestARequestIsCheckedBeforeItIsStored_AI_040(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	secret := "use the key AKIA" + "IOSFODNN7EXAMPLE for it"
	page := func(change func(*proposal.Ask)) proposal.Ask {
		a := w.ask("A page")
		change(&a)
		return a
	}
	other, err := w.Tenancy.CreateApp(context.Background(), w.Owner, "other", "Other")
	if err != nil {
		t.Fatal(err)
	}
	for name, tc := range map[string]struct {
		who  auth.Principal
		ask  proposal.Ask
		want plxerr.Code
	}{
		"a viewer":                       {w.Viewer, w.ask("A page"), plxerr.PermissionDenied},
		"a developer on the app itself":  {w.ada, page(func(a *proposal.Ask) { a.PluginID = "" }), plxerr.PermissionDenied},
		"no prompt":                      {w.ada, w.ask(" \n"), plxerr.MissingProperty},
		"a long prompt":                  {w.ada, w.ask(strings.Repeat("a page ", 5000)), plxerr.LimitExceeded},
		"a credential in the prompt":     {w.ada, w.ask(secret), plxerr.AISecretInText},
		"no such task":                   {w.ada, page(func(a *proposal.Ask) { a.Task = "poem" }), plxerr.InvalidFormat},
		"an edit of nothing":             {w.ada, page(func(a *proposal.Ask) { a.Task = prompts.Edit }), plxerr.MissingProperty},
		"a graph in a page":              {w.ada, page(func(a *proposal.Ask) { a.Task, a.Document = prompts.Graph, account }), plxerr.InvalidFormat},
		"a file that is no document":     {w.ada, page(func(a *proposal.Ask) { a.Document = "../secrets.json" }), plxerr.InvalidFormat},
		"a document that is not there":   {w.ada, page(func(a *proposal.Ask) { a.Document = counter }), plxerr.ResourceNotFound},
		"a selection in no document":     {w.ada, page(func(a *proposal.Ask) { a.Nodes = []string{planNode} }), plxerr.MissingProperty},
		"a selection that is none":       {w.ada, page(func(a *proposal.Ask) { a.Document, a.Nodes = account, []string{"n1"} }), plxerr.InvalidFormat},
		"a plugin of another app":        {w.Owner, page(func(a *proposal.Ask) { a.AppID = other.ID }), plxerr.ResourceNotFound},
		"an app that is not there":       {w.ada, page(func(a *proposal.Ask) { a.AppID = "nowhere" }), plxerr.ResourceNotFound},
		"a plugin made from a page":      {w.ada, page(func(a *proposal.Ask) { a.Task, a.Document = prompts.Plugin, account }), plxerr.InvalidFormat},
		"the pages of no plugin":         {w.Owner, page(func(a *proposal.Ask) { a.Task, a.PluginID = prompts.Plugin, "" }), plxerr.MissingProperty},
		"a new page in no plugin at all": {w.Owner, page(func(a *proposal.Ask) { a.PluginID = "" }), plxerr.MissingProperty},
	} {
		t.Run(name, func(t *testing.T) {
			_, err := w.svc.Start(context.Background(), tc.who, tc.ask)
			wantCode(t, err, tc.want)
			if err != nil && strings.Contains(err.Error(), "AKIA") {
				t.Error("the error repeats the credential")
			}
		})
	}
	if err := w.setup.SetPolicy(context.Background(), w.admin, "off"); err != nil {
		t.Fatal(err)
	}
	_, err = w.svc.Start(context.Background(), w.ada, w.ask("A page"))
	wantCode(t, err, plxerr.AINotAllowed)
	if n := w.count(`SELECT count(*) FROM ai_proposals`); n != 0 || len(w.queued) != 0 {
		t.Errorf("%d refused requests were stored, %d queued", n, len(w.queued))
	}
}

// Verifies: AI-005.
func TestAProposalIsItsAuthors_AI_005(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	first := w.ready(w.ask("A page"))
	second := w.ready(w.edit("Another text"))
	bob := w.member("bob@example.com", "developer")
	for name, call := range map[string]func() error{
		"Get":     func() error { _, err := w.svc.Get(ctx, bob, first.ID); return err },
		"Preview": func() error { _, err := w.svc.Preview(ctx, bob, first.ID, nil); return err },
		"Apply":   func() error { _, err := w.svc.Apply(ctx, bob, first.ID, proposal.Decision{Session: tab}); return err },
		"Reject":  func() error { _, err := w.svc.Reject(ctx, bob, first.ID); return err },
		"Cancel":  func() error { _, err := w.svc.Cancel(ctx, bob, first.ID); return err },
		"Refine":  func() error { _, err := w.svc.Refine(ctx, bob, first.ID, "Smaller"); return err },
		"Watch": func() error {
			return w.svc.Watch(ctx, bob, first.ID, nil, func(proposal.Update) error { return nil })
		},
	} {
		if err := call(); !errors.Is(err, plxerr.Sentinel(plxerr.ResourceNotFound)) {
			t.Errorf("%s: %v", name, err)
		}
	}
	if list, err := w.svc.List(ctx, bob, w.App, storage.Cursor{}, 10); err != nil || len(list) != 0 {
		t.Errorf("another person lists %+v, %v", list, err)
	}
	list, err := w.svc.List(ctx, w.ada, w.App, storage.Cursor{}, 10)
	if err != nil || len(list) != 2 || list[0].ID != second.ID || list[1].ID != first.ID || list[0].Prompt != "Another text" || len(list[0].Changes) != 0 {
		t.Fatalf("the newest first, without changes: %+v, %v", list, err)
	}
	next, err := w.svc.List(ctx, w.ada, w.App, storage.Cursor{Time: list[0].CreatedAt, ID: list[0].ID}, 10)
	if err != nil || len(next) != 1 || next[0].ID != first.ID {
		t.Errorf("the page after the first: %+v, %v", next, err)
	}
	_, err = w.svc.Get(ctx, w.ada, "nothing")
	wantCode(t, err, plxerr.InvalidFormat)
}

// Verifies: AI-041, LIM-001.
func TestQuotasHoldPeopleBack_AI_041(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	w.tighten(limits.AiQueuedPerOrganization, 1)
	first := w.start(w.ask("A page"))
	_, err := w.svc.Start(ctx, w.ada, w.ask("Another page"))
	if wantCode(t, err, plxerr.AIQuotaExceeded); !strings.Contains(err.Error(), "waiting") {
		t.Errorf("the reason is the queue: %v", err)
	}
	w.run(first.ID)
	w.tighten(limits.AiRequestsPerHourPerUser, 1)
	_, err = w.svc.Start(ctx, w.ada, w.ask("Another page"))
	if wantCode(t, err, plxerr.AIQuotaExceeded); !strings.Contains(err.Error(), "ai.requestsPerHourPerUser") {
		t.Errorf("the reason is the number of requests: %v", err)
	}
	// Somebody else still may.
	if _, err := w.svc.Start(ctx, w.Owner, w.ask("Another page")); err != nil {
		t.Errorf("a quota is a person's own: %v", err)
	}
	// An hour later there is room again.
	w.Now = w.Now.Add(61 * time.Minute)
	w.tighten(limits.AiQueuedPerOrganization, 100)
	w.start(w.ask("Another page"))
}

// Verifies: AI-041.
func TestARunningRequestEndsWithItsTokens_AI_041(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.says(each(question, newPage))
	p := w.start(w.ask("A page"))
	w.tighten(limits.AiTokensPerDayPerUser, 550)
	p = w.run(p.ID)
	if p.Status != proposal.Failed || p.ErrorCode != "PLX-9007" || p.Calls != 1 || len(p.Changes) != 0 {
		t.Errorf("the second call is not made: %s %s %q after %d calls", p.Status, p.ErrorCode, p.ErrorMessage, p.Calls)
	}
}

// Verifies: LIM-001, AI-006.
func TestOnlySoManyRunAtOnce_LIM_001(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	w.tighten(limits.AiConcurrentPerUser, 1)
	entered, leave := make(chan struct{}), make(chan struct{})
	w.says(func(*http.Request, string) (int, string) {
		entered <- struct{}{}
		<-leave
		return http.StatusOK, newPage
	})
	first, second := w.start(w.ask("A page")), w.start(w.edit("Another text"))
	ran := make(chan error, 1)
	go func() { ran <- w.svc.Run(ctx, w.Org, first.ID) }()
	<-entered
	var later proposal.Later
	if err := w.svc.Run(ctx, w.Org, second.ID); !errors.As(err, &later) || later.After != 2*time.Second {
		t.Errorf("the second waits for the first: %v", err)
	}
	w.tighten(limits.AiConcurrentPerUser, 2)
	if err := w.svc.Run(ctx, w.Org, first.ID); !errors.As(err, &later) || later.After < 10*time.Second {
		t.Errorf("a request belongs to one process: %v", err)
	}
	leave <- struct{}{}
	if err := <-ran; err != nil {
		t.Fatal(err)
	}
	// A job that comes late or twice finds nothing to do.
	if err := w.svc.Run(ctx, w.Org, first.ID); err != nil || w.get(first.ID).Status != proposal.Ready || len(w.calls()) != 1 {
		t.Errorf("a request runs once: %v after %d calls", err, len(w.calls()))
	}
	if err := w.svc.Run(ctx, w.Org, w.NewID(t)); err != nil {
		t.Errorf("a request that is gone: %v", err)
	}
}

// Verifies: AI-006.
func TestCancellingStopsTheModel_AI_006(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	entered := make(chan struct{})
	w.says(func(r *http.Request, _ string) (int, string) {
		close(entered)
		<-r.Context().Done()
		return http.StatusOK, ""
	})
	p := w.start(w.ask("A page"))
	ran := make(chan error, 1)
	go func() { ran <- w.svc.Run(ctx, w.Org, p.ID) }()
	<-entered
	got, err := w.svc.Cancel(ctx, w.ada, p.ID)
	if err != nil || got.Status != proposal.Cancelled {
		t.Fatalf("Cancel: %+v, %v", got, err)
	}
	select {
	case err := <-ran:
		if err != nil {
			t.Errorf("a cancelled request is no failure: %v", err)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("the model goes on after the request was cancelled")
	}
	if got, err := w.svc.Cancel(ctx, w.ada, p.ID); err != nil || got.Status != proposal.Cancelled {
		t.Errorf("cancelling twice: %+v, %v", got, err)
	}
	waiting := w.start(w.ask("A page"))
	if _, err := w.svc.Cancel(ctx, w.ada, waiting.ID); err != nil {
		t.Fatal(err)
	}
	if err := w.svc.Run(ctx, w.Org, waiting.ID); err != nil || len(w.calls()) != 1 {
		t.Errorf("a request cancelled in the queue never runs: %v", err)
	}
	w.says(say(newPage))
	ready := w.ready(w.ask("A page"))
	_, err = w.svc.Cancel(ctx, w.ada, ready.ID)
	wantCode(t, err, plxerr.AIProposalClosed)
	if got := w.Audit(t, audit.AIAnswered); len(got) != 3 || got[0].Detail != "task=page outcome=cancelled" {
		t.Errorf("the audit log has %+v", got)
	}
}

// Verifies: AI-006.
func TestAnotherProcessGoesOn_AI_006(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	first := w.svc
	w.says(func(r *http.Request, _ string) (int, string) {
		if len(w.calls()) == 1 {
			return http.StatusOK, question
		}
		first.Close()
		<-r.Context().Done()
		return http.StatusOK, ""
	})
	p := w.start(w.ask("A page"))
	var later proposal.Later
	if err := first.Run(ctx, w.Org, p.ID); !errors.As(err, &later) {
		t.Fatalf("a process that stops gives its requests back: %v", err)
	}
	if got := w.get(p.ID); got.Status != proposal.Queued || got.Calls != 1 {
		t.Fatalf("the request waits for another process: %+v", got)
	}
	if err := first.Run(ctx, w.Org, p.ID); !errors.As(err, &later) || later.After == 0 {
		t.Errorf("a process that stops takes no request: %v", err)
	}
	w.svc = w.service()
	w.says(say(newPage))
	if p = w.run(p.ID); p.Status != proposal.Ready || p.Calls != 2 || p.Usage.InputTokens != 1000 {
		t.Errorf("the other process goes on: %+v", p)
	}
	calls := w.calls()
	if len(calls) != 1 || !strings.Contains(calls[0], `"kind\":\"need\"`) {
		t.Errorf("the answer that was there is not asked for again: %d calls", len(calls))
	}
	if n := w.count(`SELECT sum(requests)::int FROM ai_usage`); n != 1 {
		t.Errorf("one request counts %d times", n)
	}
}

// Verifies: AI-006.
func TestAnotherDraftStartsAnew_AI_006(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	p := w.start(w.ask("A page"))
	w.exec(`INSERT INTO ai_answers (proposal_id, organization_id, sequence, answer) VALUES ($1, $2, 0, '{"Text":"stale"}')`, storage.MustUUID(p.ID), storage.MustUUID(w.Org))
	w.exec(`UPDATE ai_proposals SET draft = 'another' WHERE id = $1`, storage.MustUUID(p.ID))
	if p = w.run(p.ID); p.Status != proposal.Ready || p.Calls != 1 {
		t.Errorf("answers about another draft are not used: %+v", p)
	}
	// A request that breaks every process it runs in ends some time.
	p = w.start(w.ask("A page"))
	w.exec(`UPDATE ai_proposals SET attempts = 5 WHERE id = $1`, storage.MustUUID(p.ID))
	if p = w.run(p.ID); p.Status != proposal.Failed || p.ErrorCode != "PLX-8090" {
		t.Errorf("the sixth attempt: %s %s", p.Status, p.ErrorCode)
	}
}

// Verifies: AI-001.
func TestTheSecondModelTakesOver_AI_001(t *testing.T) {
	t.Parallel()
	for name, status := range map[string]int{"refused credential": http.StatusUnauthorized, "rate limit": http.StatusTooManyRequests} {
		t.Run(name, func(t *testing.T) {
			w := newWorld(t)
			w.says(func(r *http.Request, _ string) (int, string) {
				if strings.HasPrefix(r.URL.Host, "first") {
					return status, ""
				}
				return http.StatusOK, newPage
			})
			if p := w.ready(w.ask("A page")); p.Provider != "second" || p.Model != "second-model" || p.Calls != 1 {
				t.Errorf("who answered: %+v", p)
			}
		})
	}
	w := newWorld(t)
	w.says(func(*http.Request, string) (int, string) { return http.StatusUnauthorized, "" })
	if p := w.run(w.start(w.ask("A page")).ID); p.Status != proposal.Failed || p.ErrorCode != "PLX-9003" {
		t.Errorf("nobody answers: %s %s", p.Status, p.ErrorCode)
	}
}

// Verifies: AI-005.
func TestARefinementReplacesTheProposal_AI_005(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	w.says(editing(setText))
	first := w.ready(w.edit("Another text"))
	next, err := w.svc.Refine(ctx, w.ada, first.ID, "And a title")
	if err != nil || next.Follows != first.ID || next.Document != account || !slices.Equal(next.Nodes, []string{planNode}) {
		t.Fatalf("Refine: %+v, %v", next, err)
	}
	if w.get(first.ID).Status != proposal.Ready {
		t.Error("the first one stands until the second is ready")
	}
	w.says(editing(setTitle))
	next = w.run(next.ID)
	if next.Status != proposal.Ready || len(next.Changes) != 2 {
		t.Fatalf("the refinement holds both changes: %+v", next)
	}
	if body := w.calls()[0]; !strings.Contains(body, "Another text") || !strings.Contains(body, "Your plan") {
		t.Error("the model is told what was asked and done before")
	}
	if w.get(first.ID).Status != proposal.Replaced {
		t.Error("the first one is replaced")
	}
	_, err = w.svc.Refine(ctx, w.ada, first.ID, "Smaller")
	wantCode(t, err, plxerr.AIProposalClosed)
	_, err = w.svc.Refine(ctx, w.ada, next.ID, "")
	wantCode(t, err, plxerr.MissingProperty)
	third, err := w.svc.Refine(ctx, w.ada, next.ID, "Shorter")
	if err != nil {
		t.Fatal(err)
	}
	w.says(editing(""))
	if third = w.run(third.ID); third.Status != proposal.Ready || len(third.Changes) != 2 {
		t.Fatalf("a refinement that changes nothing keeps the changes: %+v", third)
	}
	if body := w.calls()[0]; strings.Index(body, "Another text") > strings.Index(body, "And a title") {
		t.Error("what was asked before is in order")
	}
}

// Verifies: AI-005.
func TestNobodysEditIsOverwritten_AI_005(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	w.says(editing(setText + "," + setTitle))
	p := w.ready(w.edit("Another text and title"))
	if len(p.Changes) != 2 || p.Changes[0].Group == p.Changes[1].Group {
		t.Fatalf("two changes that stand alone: %+v", p.Changes)
	}
	w.lock(w.plugin.ID)
	doc, err := w.docs.GetDocument(ctx, w.ada, w.App, w.plugin.ID, account)
	if err != nil {
		t.Fatal(err)
	}
	mine := strings.Replace(string(doc.Content), `"\"Plan: \" + (user.tier ?? \"free\")"`, `"user.tier"`, 1)
	if mine == string(doc.Content) {
		t.Fatal("the sample has changed")
	}
	if _, err := w.docs.PutDocument(ctx, w.ada, w.App, w.plugin.ID, tab, account, []byte(mine), doc.Revision); err != nil {
		t.Fatal(err)
	}
	text := p.Changes[slices.IndexFunc(p.Changes, func(c ops.Change) bool { return c.Path == "/props/data" })]
	_, err = w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab, Changes: []int32{number(text)}})
	wantCode(t, err, plxerr.AIChangeConflict)
	if w.get(p.ID).Status != proposal.Ready {
		t.Error("a proposal of which nothing fits stays open")
	}
	preview, err := w.svc.Preview(ctx, w.ada, p.ID, nil)
	if err != nil || len(preview.Conflicts) != 1 || preview.Conflicts[0].Change != text.ID {
		t.Errorf("the preview shows the conflict: %+v, %v", preview.Conflicts, err)
	}
	done, err := w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab})
	if err != nil || len(done.Conflicts) != 1 || len(done.Proposal.Accepted) != 1 {
		t.Fatalf("what fits is applied: %+v, %v", done, err)
	}
	if got := w.document(account); !strings.Contains(got, `"user.tier"`) || !strings.Contains(got, "My account") {
		t.Errorf("the draft holds both edits: %s", got)
	}
}

// Studio holds the lock of the open plugin and that of the app's own draft in
// two editing sessions.
//
// Verifies: AI-005.
func TestEveryDraftIsWrittenUnderItsOwnLock_AI_005(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.ada = w.member("lead@example.com", "admin") // the app's own draft needs app.manage
	ctx := context.Background()
	badge := `{"op":"createDocument","document":{"kind":"component","id":"@badge","key":"badge","name":"Badge","version":1,"root":{"type":"Text","props":{"data":"New"}}}}`
	w.says(editing(setTitle + "," + badge))
	p := w.ready(w.edit("Add a badge"))
	w.lock(w.plugin.ID)
	if _, _, err := w.docs.AcquireLock(ctx, w.ada, w.App, "", "tab-app", false); err != nil {
		t.Fatal(err)
	}
	if _, err := w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab}); err == nil {
		t.Fatal("the plugin's session does not hold the lock of the app's draft")
	}
	done, err := w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab, AppSession: "tab-app"})
	if err != nil {
		t.Fatal(err)
	}
	var plugins []string
	for _, d := range done.Drafts {
		plugins = append(plugins, d.PluginID)
	}
	if !slices.Equal(plugins, []string{"", w.plugin.ID}) {
		t.Errorf("the drafts written are %q", plugins)
	}
}

// Verifies: AI-042.
func TestWhatTouchesSecurityIsAcceptedByName_AI_042(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	w.lock(w.plugin.ID)
	w.says(editing(dropGuards + "," + setTitle))
	p := w.ready(w.edit("Open it for everybody"))
	guard := slices.IndexFunc(p.Changes, func(c ops.Change) bool { return len(c.Security) > 0 })
	if len(p.Changes) != 2 || guard < 0 {
		t.Fatalf("the change of a guard is marked: %+v", p.Changes)
	}
	done, err := w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab})
	if err != nil || len(done.Proposal.Accepted) != 1 || slices.Contains(done.Proposal.Accepted, number(p.Changes[guard])) {
		t.Fatalf(`"accept all" leaves it out: %+v, %v`, done.Proposal.Accepted, err)
	}
	if got := w.document(account); !strings.Contains(got, `"guards"`) || !strings.Contains(got, "My account") {
		t.Errorf("the guard stays: %s", got)
	}

	w.says(editing(dropGuards))
	p = w.ready(w.edit("Open it for everybody"))
	_, err = w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab})
	wantCode(t, err, plxerr.PreconditionFailed)
	_, err = w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab, Changes: []int32{99}})
	wantCode(t, err, plxerr.InvalidFormat)
	if _, err := w.svc.Apply(ctx, w.ada, p.ID, proposal.Decision{Session: tab, Changes: []int32{number(p.Changes[0])}}); err != nil {
		t.Fatal(err)
	}
	if got := w.document(account); strings.Contains(got, `"guards"`) {
		t.Errorf("a person decided, and it is done: %s", got)
	}
}

// Verifies: AI-005, AI-043.
func TestAProposalEnds_AI_043(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	p := w.ready(w.ask("A page"))
	got, err := w.svc.Reject(ctx, w.ada, p.ID)
	if err != nil || got.Status != proposal.Rejected || len(got.Accepted) != 0 || w.document(counter) != "" {
		t.Fatalf("Reject: %+v, %v", got, err)
	}
	if got := w.Audit(t, audit.AIProposalRejected); len(got) != 1 || got[0].TargetID != p.ID {
		t.Errorf("the audit log has %+v", got)
	}
	_, err = w.svc.Reject(ctx, w.ada, p.ID)
	wantCode(t, err, plxerr.AIProposalClosed)

	waiting := w.start(w.ask("A page"))
	_, err = w.svc.Reject(ctx, w.ada, waiting.ID)
	wantCode(t, err, plxerr.PreconditionFailed)
	w.run(waiting.ID)
	w.Now = w.Now.Add(31 * 24 * time.Hour)
	if got := w.get(waiting.ID); got.Status != proposal.Expired {
		t.Errorf("after its time it is %s", got.Status)
	}
	_, err = w.svc.Apply(ctx, w.ada, waiting.ID, proposal.Decision{Session: tab})
	wantCode(t, err, plxerr.AIProposalClosed)

	w.exec(`UPDATE ai_proposals SET expires_at = now() - interval '1 second'`)
	if n, err := w.svc.Sweep(ctx, w.Org); err != nil || n != 2 {
		t.Errorf("the sweep deletes %d, %v", n, err)
	}
	if n := w.count(`SELECT count(*) FROM ai_proposals`); n != 0 {
		t.Errorf("%d proposals are left", n)
	}
}

// Verifies: AI-006.
func TestWhatNobodyWorksOnIsQueuedAgain_AI_006(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	gone, lost, fresh := w.start(w.ask("One")), w.start(w.ask("Two")), w.start(w.ask("Three"))
	w.exec(`UPDATE ai_proposals SET status = 'running', attempts = 1, lease_until = now() - interval '1 second' WHERE id = $1`, storage.MustUUID(gone.ID))
	w.exec(`UPDATE ai_proposals SET created_at = now() - interval '2 hours' WHERE id = $1`, storage.MustUUID(lost.ID))
	w.queued = nil
	if n, err := w.svc.Sweep(ctx, w.Org); err != nil || n != 0 {
		t.Fatalf("Sweep: %d, %v", n, err)
	}
	slices.Sort(w.queued)
	if want := []string{gone.ID, lost.ID}; !slices.Equal(w.queued, want) || w.get(gone.ID).Status != proposal.Queued {
		t.Errorf("queued again: %q, want %q and not %s", w.queued, want, fresh.ID)
	}
}

// Verifies: AI-005, SEC-101.
func TestARequestRunsWithTheRightsOfNow_AI_005(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	p := w.start(w.ask("A page"))
	w.exec(`UPDATE users SET disabled_at = now() WHERE id = $1`, storage.MustUUID(w.ada.UserID))
	if p = w.run(p.ID); p.Status != proposal.Failed || p.ErrorCode != "PLX-8030" || len(w.calls()) != 0 {
		t.Errorf("a disabled account: %s %s after %d calls", p.Status, p.ErrorCode, len(w.calls()))
	}
	w.exec(`UPDATE users SET disabled_at = NULL WHERE id = $1`, storage.MustUUID(w.ada.UserID))
	p = w.start(w.ask("A page"))
	if err := w.Tenancy.RemoveMember(context.Background(), w.Owner, "", w.ada.UserID); err != nil {
		t.Fatal(err)
	}
	if p = w.run(p.ID); p.Status != proposal.Failed || len(w.calls()) != 0 {
		t.Errorf("a person who left: %s %s after %d calls", p.Status, p.ErrorCode, len(w.calls()))
	}
	p = w.start(w.edit("Another text"))
	w.exec(`UPDATE ai_proposals SET document = 'plugins/welcome/pages/old.page.json', user_id = $2 WHERE id = $1`, storage.MustUUID(p.ID), storage.MustUUID(w.Owner.UserID))
	if err := w.svc.Run(context.Background(), w.Org, p.ID); err != nil {
		t.Fatal(err)
	}
	if got, err := w.svc.Get(context.Background(), w.Owner, p.ID); err != nil || got.ErrorCode != "PLX-8031" {
		t.Errorf("a document that was renamed: %+v, %v", got, err)
	}
}

// Verifies: LIM-001.
func TestARequestTakesOnlySoLong_LIM_001(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	w.says(func(r *http.Request, _ string) (int, string) {
		<-r.Context().Done()
		return http.StatusOK, ""
	})
	p := w.start(w.ask("A page"))
	w.exec(`UPDATE ai_proposals SET started_at = now() - interval '599800 milliseconds' WHERE id = $1`, storage.MustUUID(p.ID))
	if p = w.run(p.ID); p.Status != proposal.Failed || !strings.Contains(p.ErrorMessage, "ai.jobDuration") {
		t.Errorf("after its time: %s %s %q", p.Status, p.ErrorCode, p.ErrorMessage)
	}
}
