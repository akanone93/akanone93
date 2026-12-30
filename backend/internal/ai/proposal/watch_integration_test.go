// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal_test

import (
	"context"
	"errors"
	"net/http"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/prompts"
	"github.com/nightCode42/plux3/backend/internal/ai/proposal"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// watch follows a request of ada in the background. The channel gets every
// update, the other one how it ended.
func (w *world) watch(ctx context.Context, id string) (<-chan proposal.Update, <-chan error) {
	updates, ended := make(chan proposal.Update, 100), make(chan error, 1)
	go func() {
		defer close(updates)
		ended <- w.svc.Watch(ctx, w.ada, id, nil, func(u proposal.Update) error {
			updates <- u
			return nil
		})
	}()
	return updates, ended
}

// Verifies: AI-006, STU-024.
func TestAPersonSeesTheAnswerArrive_AI_006(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	w.says(each(question, newPage))
	p := w.start(w.ask("A page"))
	updates, ended := w.watch(ctx, p.ID)
	if u := <-updates; u.Status != proposal.Queued {
		t.Fatalf("first the status: %+v", u)
	}
	if err := w.svc.Run(ctx, w.Org, p.ID); err != nil {
		t.Fatal(err)
	}
	var stages []loop.Stage
	var last proposal.Update
	shown := ""
	for u := range updates {
		if last = u; u.Step == nil {
			continue
		}
		stages = append(stages, u.Step.Stage)
		for _, d := range u.Step.Documents {
			if d.Path == counter {
				shown = string(d.Content)
			}
		}
	}
	if err := <-ended; err != nil {
		t.Fatal(err)
	}
	if last.Proposal == nil || last.Status != proposal.Ready || last.Proposal.ID != p.ID || len(last.Proposal.Changes) != 1 {
		t.Errorf("the last message holds the proposal: %+v", last)
	}
	// The log may lose steps when the request ends; what it shows is right.
	if len(stages) > 0 && (stages[0] != loop.StageThinking || shown != "" && !strings.Contains(shown, "Hello")) {
		t.Errorf("steps %q show %q", stages, shown)
	}
	// Watching a request that has ended gives the proposal at once.
	updates, ended = w.watch(ctx, p.ID)
	if u := <-updates; u.Proposal == nil || <-ended != nil {
		t.Errorf("a request that has ended: %+v", u)
	}
}

// Verifies: AI-006.
func TestAWatcherSeesTheDocumentsSoFar_AI_006(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	broken := strings.Replace(newPage, `"data":"Hello"`, `"data":{"$expr":"page.nothing"}`, 1)
	asked, leave := make(chan struct{}, 2), make(chan struct{})
	first := true
	w.says(func(*http.Request, string) (int, string) {
		if first {
			first = false
			return http.StatusOK, broken
		}
		asked <- struct{}{}
		<-leave
		return http.StatusOK, `{"kind":"final","summary":"Repaired.","operations":[{"op":"setValue","target":"@hello","path":"/props/data","value":"Hi"}]}`
	})
	p := w.start(w.ask("A page"))
	ran := make(chan error, 1)
	go func() { ran <- w.svc.Run(ctx, w.Org, p.ID) }()
	<-asked
	// Whoever starts to watch now gets what has happened so far.
	updates, _ := w.watch(ctx, p.ID)
	var repairing *proposal.Step
	seen := false
	for u := range updates {
		if u.Step == nil {
			continue
		}
		seen = seen || slices.ContainsFunc(u.Step.Documents, func(d proposal.Document) bool {
			return d.Path == counter && strings.Contains(string(d.Content), "page.nothing")
		})
		if u.Step.Stage == loop.StageRepairing {
			repairing = u.Step
		}
		if repairing != nil && u.Step.Stage == loop.StageThinking {
			break
		}
	}
	if !seen || repairing == nil || repairing.Attempt != 1 || repairing.Findings == 0 || repairing.Applied != 1 {
		t.Errorf("the page so far was seen: %v; the repair: %+v", seen, repairing)
	}
	if got := w.document(counter); got != "" {
		t.Error("what a watcher sees is not in the draft")
	}
	leave <- struct{}{}
	if err := <-ran; err != nil {
		t.Fatal(err)
	}
	if p = w.get(p.ID); p.Status != proposal.Ready || p.Repairs != 1 || p.Summary != "Repaired." {
		t.Errorf("the proposal: %+v", p)
	}
}

// Verifies: AI-006, SEC-101.
func TestAWatcherWhoLosesAccessIsCutOff_SEC_101(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	p := w.start(w.ask("A page"))
	updates, ended := w.watch(context.Background(), p.ID)
	<-updates
	w.exec(`DELETE FROM ai_proposals`)
	if err := <-ended; !errors.Is(err, plxerr.Sentinel(plxerr.ResourceNotFound)) {
		t.Errorf("a request that is gone ends the stream: %v", err)
	}
	// Who goes away is told nothing.
	ctx, cancel := context.WithCancel(context.Background())
	p = w.start(w.ask("A page"))
	updates, ended = w.watch(ctx, p.ID)
	<-updates
	cancel()
	if err := <-ended; err != nil {
		t.Errorf("a watcher who leaves: %v", err)
	}
	// A request whose process is gone is queued again by whoever watches it.
	w.exec(`UPDATE ai_proposals SET status = 'running', attempts = 1, lease_until = now() - interval '1 minute' WHERE id = $1`, storage.MustUUID(p.ID))
	w.queued = nil
	updates, _ = w.watch(t.Context(), p.ID)
	for u := range updates {
		if u.Status == proposal.Queued {
			break
		}
	}
	if w.mu.Lock(); !slices.Equal(w.queued, []string{p.ID}) {
		t.Errorf("queued again: %q", w.queued)
	}
	w.mu.Unlock()
}

// Verifies: AI-040, AI-041.
func TestAPersonLearnsWhatTheyCanUse_AI_040(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	tasks, levels, err := w.svc.Available(ctx, w.ada, w.App)
	if err != nil || len(tasks) != len(prompts.Tasks()) || len(levels) != 3 || levels[0].Key != limits.AiRequestsPerHourPerUser {
		t.Fatalf("Available: %+v, %+v, %v", tasks, levels, err)
	}
	for _, a := range tasks {
		if a.Refusal != nil || a.Target.Model != "first-model" {
			t.Errorf("%s: %+v", a.Task, a)
		}
	}
	tasks, levels, err = w.svc.Available(ctx, w.Viewer, w.App)
	if err != nil || len(levels) != 0 || tasks[0].Refusal == nil || tasks[0].Refusal.Code != plxerr.PermissionDenied {
		t.Errorf("a viewer learns why not: %+v, %v", tasks[0], err)
	}
	if err := w.setup.SetPolicy(ctx, w.admin, setup.PolicyLocal); err != nil {
		t.Fatal(err)
	}
	tasks, _, err = w.svc.Available(ctx, w.ada, w.App)
	if err != nil || tasks[0].Refusal == nil || tasks[0].Refusal.Code != plxerr.AINotAllowed {
		t.Errorf("the organisation allows local models only: %+v, %v", tasks[0], err)
	}
	_, _, err = w.svc.Available(ctx, w.ada, "nowhere")
	wantCode(t, err, plxerr.InvalidFormat)
}

// Verifies: AI-041.
func TestWhoSeesWhatWasUsed_AI_041(t *testing.T) {
	t.Parallel()
	w := newWorld(t)
	ctx := context.Background()
	w.ready(w.ask("A page"))
	w.ready(w.ask("Another page"))
	from, to := w.Now.Add(-24*time.Hour), w.Now
	for name, who := range map[string]auth.Principal{"the person": w.ada, "the administrator": w.Owner} {
		r, err := w.svc.Usage(ctx, who, from, to)
		if err != nil || len(r.Rows) != 1 || r.Rows[0].UserID != w.ada.UserID || r.Rows[0].Requests != 2 || r.Total.Tokens.InputTokens != 1000 || len(r.Limits) != 3 {
			t.Errorf("%s sees %+v, %v", name, r, err)
		}
	}
	if r, err := w.svc.Usage(ctx, w.Viewer, from, to); err != nil || len(r.Rows) != 0 || r.Total.Requests != 0 {
		t.Errorf("somebody else sees %+v, %v", r, err)
	}
	_, err := w.svc.Usage(ctx, w.ada, to, from)
	wantCode(t, err, plxerr.OutOfRange)
	_, err = w.svc.Usage(ctx, auth.System(w.Org), from, to)
	wantCode(t, err, plxerr.PermissionDenied)
}
