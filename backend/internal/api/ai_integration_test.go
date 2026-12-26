// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api_test

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"connectrpc.com/connect"
	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/ai/loop"
	"github.com/nightCode42/plux3/backend/internal/ai/proposal"
	"github.com/nightCode42/plux3/backend/internal/ai/setup"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// aiFakes is AI generation as the server builds it, with a model that
// answers what the test says.
type aiFakes struct {
	proposals *proposal.Service
	setup     *setup.Service

	mu     sync.Mutex
	answer string
	// sent are the credentials the model's provider was given.
	sent []string
	// hold, when set, keeps the model waiting until it is closed.
	hold chan struct{}
}

// newAIFakes builds the AI services over the services of a world.
func newAIFakes(t *testing.T, models setup.Options, requests proposal.Options) *aiFakes {
	t.Helper()
	f := &aiFakes{}
	models.Enabled, models.Local = true, func(string) bool { return false }
	models.QueueTest = func(context.Context, pgx.Tx, string, string) error { return nil }
	models.Transport = func(string) http.RoundTripper { return f }
	var err error
	if f.setup, err = setup.New(models); err != nil {
		t.Fatal(err)
	}
	if requests.Runner, err = loop.New(requests.IDs.New); err != nil {
		t.Fatal(err)
	}
	requests.Models, requests.Retention, requests.Poll = f.setup, 24*time.Hour, 20*time.Millisecond
	requests.Queue = func(context.Context, pgx.Tx, string, string) error { return nil }
	requests.Check = func(lim limits.Set) loop.Check {
		opts := compiler.DefaultOptions()
		opts.Limits, opts.Mode, opts.Draft = lim, compiler.Development, true
		return loop.NewCheck(opts)
	}
	if f.proposals, err = proposal.New(requests); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(f.proposals.Close)
	return f
}

// says changes what the model answers.
func (f *aiFakes) says(answer string, hold chan struct{}) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.answer, f.hold = answer, hold
}

// RoundTrip is the model's provider.
func (f *aiFakes) RoundTrip(r *http.Request) (*http.Response, error) {
	f.mu.Lock()
	f.sent = append(f.sent, r.Header.Get("Authorization"))
	answer, hold := f.answer, f.hold
	f.mu.Unlock()
	if hold != nil {
		select {
		case <-hold:
		case <-r.Context().Done():
			return nil, r.Context().Err() //nolint:wrapcheck // a test
		}
	}
	content, err := json.Marshal(answer)
	if err != nil {
		return nil, err //nolint:wrapcheck // a test
	}
	body := fmt.Sprintf("data: {\"choices\":[{\"delta\":{\"content\":%s},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":500,\"completion_tokens\":70}}\n\ndata: [DONE]\n\n", content)
	return &http.Response{StatusCode: http.StatusOK, Header: http.Header{"Content-Type": {"text/event-stream"}}, Body: io.NopCloser(strings.NewReader(body)), Request: r}, nil
}

const aiCredential = "test-credential-4711" //nolint:gosec // a made-up value

// setUpAI has an administrator allow AI, add a provider and a model, and
// marks the model as tested. It returns the model.
func (w *world) setUpAI(t *testing.T, admin caller) *pluxv1.AiModel {
	t.Helper()
	ctx := context.Background()
	must(w.aiProviders.SetAiPolicy(ctx, req(admin, &pluxv1.SetAiPolicyRequest{Providers: pluxv1.AiProviders_AI_PROVIDERS_ANY})))(t)
	provider := must(w.aiProviders.CreateAiProvider(ctx, req(admin, &pluxv1.CreateAiProviderRequest{
		Key: "acme", Spec: &pluxv1.AiProviderSpec{Name: "Acme AI", BaseUrl: "https://ai.example/v1", Credential: aiCredential, Enabled: true},
	})))(t).GetProvider()
	model := must(w.aiProviders.CreateAiModel(ctx, req(admin, &pluxv1.CreateAiModelRequest{
		ProviderId: provider.GetId(), Model: "acme-large", ContextTokens: 128_000,
	})))(t).GetModel()
	if err := w.db.InTx(ctx, storage.Tenant{OrganizationID: admin.org}, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `UPDATE ai_models SET test_status = 'passed', profile = '{"format":"strict","reports":true}'`)
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	return model
}

// newAIPage is an answer that adds a page to the plugin "loans".
const newAIPage = `{"kind":"final","summary":"Added a page.","operations":[{"op":"createDocument","plugin":"loans","document":{"kind":"page","key":"counter","route":"counter","pageKind":"screen","title":"Counter","root":{"type":"Column","children":[{"id":"@hello","type":"Text","props":{"data":"Hello"}}]}}}]}`

// Verifies: AI-001, AI-005, AI-006, AI-040, AI-041.
// A person asks for a page through the API, watches it being made, looks at
// it and accepts it. Nothing reaches the draft before that.
func TestAIOverTheAPI_AI_005(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	f := newMatrixFixture(t)
	w, owner, developer := f.w, f.owner(), f.callers["developer"]
	available := func() map[pluxv1.AiTask]*pluxv1.AiTaskAvailability {
		out := map[pluxv1.AiTask]*pluxv1.AiTaskAvailability{}
		for _, a := range must(w.ai.GetAiAvailability(ctx, req(developer, &pluxv1.GetAiAvailabilityRequest{AppId: f.app})))(t).GetTasks() {
			out[a.GetTask()] = a
		}
		return out
	}

	// Nobody has allowed AI yet, and people are told so.
	if got := available()[pluxv1.AiTask_AI_TASK_PAGE]; got.GetAvailable() || got.GetCode() != "PLX-9006" || got.GetReason() == "" {
		t.Errorf("before anybody allowed AI: %v", got)
	}
	ask := &pluxv1.StartProposalRequest{AppId: f.app, PluginId: f.plugin, Task: pluxv1.AiTask_AI_TASK_PAGE, Prompt: "Add a counter page."}
	_, err := w.ai.StartProposal(ctx, req(developer, ask))
	if codeOf(err) != connect.CodePermissionDenied || !strings.Contains(err.Error(), "PLX-9006") {
		t.Errorf("a request without the organisation's permission: %v", err)
	}

	// An administrator sets it up. The credential goes to the provider and
	// nowhere else.
	model := w.setUpAI(t, owner)
	listed := must(w.aiProviders.ListAiProviders(ctx, req(owner, &pluxv1.ListAiProvidersRequest{})))(t)
	if text := listed.String(); strings.Contains(text, aiCredential) || len(listed.GetProviders()) != 1 || listed.GetProviders()[0].GetCredentialHint() == "" {
		t.Errorf("the providers: %s", text)
	}
	if got := listed.GetProviders()[0].GetModels()[0]; got.GetId() != model.GetId() || got.GetTest() != pluxv1.AiModelTest_AI_MODEL_TEST_PASSED || got.GetFormat() != "strict" {
		t.Errorf("the model: %v", got)
	}
	if tasks := listed.GetTasks(); len(tasks) != 1 || tasks[0].GetTask() != pluxv1.AiTask_AI_TASK_UNSPECIFIED || tasks[0].GetModelId() != model.GetId() {
		t.Errorf("the first model does every task: %v", tasks)
	}
	if got := available()[pluxv1.AiTask_AI_TASK_PAGE]; !got.GetAvailable() || got.GetProvider() != "Acme AI" || got.GetModel() != "acme-large" {
		t.Errorf("after the set-up: %v", got)
	}

	// The request runs elsewhere; the watcher sees its stages and its result.
	hold := make(chan struct{})
	w.aiFakes.says(newAIPage, hold)
	started := must(w.ai.StartProposal(ctx, req(developer, ask)))(t).GetProposal()
	if started.GetStatus() != pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_QUEUED || started.GetActor().GetId() == "" {
		t.Fatalf("started: %v", started)
	}
	stream, err := w.ai.WatchProposal(ctx, req(developer, &pluxv1.WatchProposalRequest{Id: started.GetId()}))
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = stream.Close() }()
	ran := make(chan error, 1)
	go func() { ran <- w.aiFakes.proposals.Run(ctx, f.org, started.GetId()) }()
	var stages []pluxv1.AiStage
	var ready *pluxv1.AiProposal
	for released := false; stream.Receive(); {
		m := stream.Msg()
		stages = append(stages, m.GetStage())
		if !released && m.GetStage() == pluxv1.AiStage_AI_STAGE_THINKING {
			released = true
			close(hold)
		}
		if m.GetProposal() != nil {
			ready = m.GetProposal()
		}
	}
	if err := stream.Err(); err != nil {
		t.Fatal(err)
	}
	if err := <-ran; err != nil {
		t.Fatal(err)
	}
	if ready.GetStatus() != pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_READY || len(ready.GetChanges()) != 1 || !slices.Contains(stages, pluxv1.AiStage_AI_STAGE_THINKING) {
		t.Fatalf("the watcher saw %v and %v", stages, ready)
	}
	if c := ready.GetChanges()[0]; c.GetOp() != "createDocument" || c.GetFile() != "plugins/loans/pages/counter.page.json" || !json.Valid(c.GetAfter()) || len(c.GetBefore()) != 0 || c.GetIndex() != 1 {
		t.Errorf("the change: %v", c)
	}
	if got := w.aiFakes.sent; len(got) != 1 || got[0] != "Bearer "+aiCredential {
		t.Errorf("the provider was given %q", got)
	}

	// The page is a proposal: the draft does not have it, another person does
	// not see it.
	page := &pluxv1.GetDocumentRequest{AppId: f.app, PluginId: f.plugin, Path: "plugins/loans/pages/counter.page.json"}
	if _, err := w.document.GetDocument(ctx, req(developer, page)); codeOf(err) != connect.CodeNotFound {
		t.Errorf("the draft before anybody accepted: %v", err)
	}
	if _, err := w.ai.GetProposal(ctx, req(owner, &pluxv1.GetProposalRequest{Id: started.GetId()})); codeOf(err) != connect.CodeNotFound {
		t.Errorf("another person reads the proposal: %v", err)
	}
	preview := must(w.ai.PreviewProposal(ctx, req(developer, &pluxv1.PreviewProposalRequest{Id: started.GetId()})))(t)
	// The new page, and the plugin document that lists it.
	if len(preview.GetAfter()) != 2 || !json.Valid(preview.GetAfter()[0].GetContent()) || len(preview.GetBefore()[0].GetContent()) != 0 || len(preview.GetConflicts()) != 0 {
		t.Errorf("the preview: %v", preview)
	}

	// Accepting it takes the lock, as every edit does.
	accept := &pluxv1.ApplyProposalRequest{Id: started.GetId(), SessionId: "tab-ai", EditorSessionId: "tab-ai", StepId: "1"}
	if _, err := w.ai.ApplyProposal(ctx, req(developer, accept)); codeOf(err) != connect.CodeFailedPrecondition {
		t.Errorf("without the lock: %v", err)
	}
	must(w.plugin.ReleaseLock(ctx, req(owner, &pluxv1.ReleaseLockRequest{AppId: f.app, PluginId: f.plugin, Session: "tab-1"})))(t)
	must(w.plugin.AcquireLock(ctx, req(developer, &pluxv1.AcquireLockRequest{AppId: f.app, PluginId: f.plugin, Session: "tab-ai"})))(t)
	applied := must(w.ai.ApplyProposal(ctx, req(developer, accept)))(t)
	if applied.GetProposal().GetStatus() != pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_APPLIED || !applied.GetProposal().GetChanges()[0].GetAccepted() ||
		len(applied.GetDrafts()) != 1 || len(applied.GetDrafts()[0].GetDocuments()) != 2 {
		t.Errorf("applied: %v", applied)
	}
	if got := must(w.document.GetDocument(ctx, req(developer, page)))(t); !json.Valid(got.GetDocument().GetContent()) {
		t.Errorf("the page: %v", got)
	}
	_, err = w.ai.RejectProposal(ctx, req(developer, &pluxv1.RejectProposalRequest{Id: started.GetId()}))
	if codeOf(err) != connect.CodeFailedPrecondition || !strings.Contains(err.Error(), "PLX-9011") {
		t.Errorf("rejecting an applied proposal: %v", err)
	}

	// What was used is counted, for the person and for the administrator.
	for who, c := range map[string]caller{"the person": developer, "the administrator": owner} {
		used := must(w.ai.GetAiUsage(ctx, req(c, &pluxv1.GetAiUsageRequest{})))(t)
		if len(used.GetRows()) != 1 || used.GetTotal().GetRequests() != 1 || used.GetTotal().GetInputTokens() != 500 || used.GetRows()[0].GetTask() != pluxv1.AiTask_AI_TASK_PAGE {
			t.Errorf("%s sees the use %v", who, used)
		}
	}
	for _, bad := range []*pluxv1.GetAiUsageRequest{{From: "yesterday"}, {To: "31.01.2026"}, {From: "2026-02-01", To: "2026-01-31"}} {
		if _, err := w.ai.GetAiUsage(ctx, req(developer, bad)); codeOf(err) != connect.CodeInvalidArgument {
			t.Errorf("the use from %q to %q: %v", bad.GetFrom(), bad.GetTo(), err)
		}
	}
}

// Verifies: AI-005.
// The rest of a request's life over the API: it is refined, cancelled,
// rejected and listed page by page.
func TestAIProposalsAreListedAndClosedOverTheAPI_AI_005(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	f := newMatrixFixture(t)
	w, c := f.w, f.callers["developer"]
	w.setUpAI(t, f.owner())
	w.aiFakes.says(newAIPage, nil)
	start := func(prompt string) string {
		return must(w.ai.StartProposal(ctx, req(c, &pluxv1.StartProposalRequest{
			AppId: f.app, PluginId: f.plugin, Task: pluxv1.AiTask_AI_TASK_PAGE, Prompt: prompt,
		})))(t).GetProposal().GetId()
	}
	run := func(id string) {
		if err := w.aiFakes.proposals.Run(ctx, f.org, id); err != nil {
			t.Fatal(err)
		}
	}
	first := start("first")
	run(first)
	second := must(w.ai.RefineProposal(ctx, req(c, &pluxv1.RefineProposalRequest{Id: first, Prompt: "second"})))(t).GetProposal()
	if second.GetFollows() != first {
		t.Errorf("the refined request: %v", second)
	}
	w.aiFakes.says(strings.ReplaceAll(newAIPage, "counter", "second"), nil)
	run(second.GetId())
	if got := must(w.ai.GetProposal(ctx, req(c, &pluxv1.GetProposalRequest{Id: first})))(t).GetProposal(); got.GetStatus() != pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_REPLACED {
		t.Errorf("the first request is %s", got.GetStatus())
	}
	if got := must(w.ai.RejectProposal(ctx, req(c, &pluxv1.RejectProposalRequest{Id: second.GetId()})))(t).GetProposal(); got.GetStatus() != pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_REJECTED {
		t.Errorf("the second request is %s", got.GetStatus())
	}
	third := start("third")
	if got := must(w.ai.CancelProposal(ctx, req(c, &pluxv1.CancelProposalRequest{Id: third})))(t).GetProposal(); got.GetStatus() != pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_CANCELLED {
		t.Errorf("the third request is %s", got.GetStatus())
	}

	var prompts []string
	for token := ""; ; {
		got := must(w.ai.ListProposals(ctx, req(c, &pluxv1.ListProposalsRequest{AppId: f.app, Page: &pluxv1.Page{PageSize: 2, PageToken: token}})))(t)
		for _, p := range got.GetProposals() {
			if len(p.GetChanges()) != 0 {
				t.Errorf("a list holds changes: %v", p)
			}
			prompts = append(prompts, p.GetPrompt())
		}
		if token = got.GetPage().GetNextPageToken(); token == "" {
			break
		}
	}
	if !slices.Equal(prompts, []string{"third", "second", "first"}) {
		t.Errorf("listed %q, want the newest first", prompts)
	}
	if got := must(w.ai.ListProposals(ctx, req(f.owner(), &pluxv1.ListProposalsRequest{AppId: f.app})))(t); len(got.GetProposals()) != 0 {
		t.Errorf("the owner sees the requests of another person: %v", got)
	}

	// A task this server does not know is refused, not taken for another one.
	for _, task := range []pluxv1.AiTask{pluxv1.AiTask_AI_TASK_UNSPECIFIED, 99} {
		if _, err := w.ai.StartProposal(ctx, req(c, &pluxv1.StartProposalRequest{AppId: f.app, PluginId: f.plugin, Task: task, Prompt: "x"})); codeOf(err) != connect.CodeInvalidArgument {
			t.Errorf("the task %d: %v", task, err)
		}
	}
	if _, err := w.aiProviders.SetAiTaskModel(ctx, req(f.owner(), &pluxv1.SetAiTaskModelRequest{Task: 99})); codeOf(err) != connect.CodeInvalidArgument {
		t.Errorf("a model for the task 99: %v", err)
	}
	if _, err := w.aiProviders.SetAiPolicy(ctx, req(f.owner(), &pluxv1.SetAiPolicyRequest{})); codeOf(err) != connect.CodeInvalidArgument {
		t.Errorf("a policy that says nothing: %v", err)
	}
}

// Verifies: AI-001, SEC-103.
// The providers of the whole installation are its administrator's, who needs
// a fresh step-up. An organisation may use what it is offered and cannot
// change it.
func TestInstallationAIProvidersOverTheAPI_AI_001(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	f := newMatrixFixture(t)
	w, owner, admin := f.w, f.owner(), f.callers["admin"]
	spec := func(name string) *pluxv1.AiProviderSpec {
		return &pluxv1.AiProviderSpec{Name: name, BaseUrl: "https://ai.example/v1", Enabled: true, OfferedTo: []string{f.org}}
	}
	provider := must(w.aiProviders.CreateAiProvider(ctx, req(owner, &pluxv1.CreateAiProviderRequest{Key: "shared", Spec: spec("Shared"), InstallationWide: true})))(t).GetProvider()
	if !provider.GetInstallation() || !slices.Equal(provider.GetOfferedTo(), []string{f.org}) {
		t.Errorf("the provider: %v", provider)
	}
	model := must(w.aiProviders.CreateAiModel(ctx, req(owner, &pluxv1.CreateAiModelRequest{ProviderId: provider.GetId(), Model: "large", InstallationWide: true})))(t).GetModel()
	seen := must(w.aiProviders.ListAiProviders(ctx, req(admin, &pluxv1.ListAiProvidersRequest{})))(t).GetProviders()
	if len(seen) != 1 || seen[0].GetId() != provider.GetId() || len(seen[0].GetOfferedTo()) != 0 {
		t.Errorf("the organisation sees %v", seen)
	}
	if _, err := w.aiProviders.UpdateAiProvider(ctx, req(admin, &pluxv1.UpdateAiProviderRequest{
		Id: provider.GetId(), Spec: &pluxv1.AiProviderSpec{Name: "Mine", BaseUrl: "https://ai.example/v1"},
	})); codeOf(err) != connect.CodeNotFound {
		t.Errorf("the organisation changes the installation's provider: %v", err)
	}
	if got := must(w.aiProviders.UpdateAiProvider(ctx, req(owner, &pluxv1.UpdateAiProviderRequest{Id: provider.GetId(), Spec: spec("Renamed"), InstallationWide: true})))(t).GetProvider(); got.GetName() != "Renamed" {
		t.Errorf("the changed provider: %v", got)
	}
	if got := must(w.aiProviders.UpdateAiModel(ctx, req(owner, &pluxv1.UpdateAiModelRequest{Id: model.GetId(), Name: "Large", ContextTokens: 64_000, InstallationWide: true})))(t).GetModel(); got.GetName() != "Large" || got.GetContextTokens() != 64_000 {
		t.Errorf("the changed model: %v", got)
	}
	if got := must(w.aiProviders.TestAiModel(ctx, req(owner, &pluxv1.TestAiModelRequest{Id: model.GetId(), InstallationWide: true})))(t).GetModel(); got.GetTest() != pluxv1.AiModelTest_AI_MODEL_TEST_TESTING {
		t.Errorf("the tested model: %v", got)
	}
	tasks := must(w.aiProviders.SetAiTaskModel(ctx, req(owner, &pluxv1.SetAiTaskModelRequest{Task: pluxv1.AiTask_AI_TASK_EDIT, ModelId: model.GetId(), InstallationWide: true})))(t).GetTasks()
	if !slices.ContainsFunc(tasks, func(c *pluxv1.AiTaskModel) bool {
		return c.GetTask() == pluxv1.AiTask_AI_TASK_EDIT && c.GetInstallation() && c.GetModelId() == model.GetId()
	}) {
		t.Errorf("the choices: %v", tasks)
	}

	// The same person an hour after the step-up.
	w.recordStepUpAt(t, owner, time.Now().Add(-time.Hour))
	for _, installation := range []bool{true, false} {
		if _, err := w.aiProviders.ListAiProviders(ctx, req(owner, &pluxv1.ListAiProvidersRequest{InstallationWide: installation})); codeOf(err) != connect.CodePermissionDenied {
			t.Errorf("without a fresh step-up, installation %t: %v", installation, err)
		}
	}
	w.recordStepUp(t, owner)

	must(w.aiProviders.DeleteAiModel(ctx, req(owner, &pluxv1.DeleteAiModelRequest{Id: model.GetId(), InstallationWide: true})))(t)
	must(w.aiProviders.DeleteAiProvider(ctx, req(owner, &pluxv1.DeleteAiProviderRequest{Id: provider.GetId(), InstallationWide: true})))(t)
	if got := must(w.aiProviders.ListAiProviders(ctx, req(owner, &pluxv1.ListAiProvidersRequest{InstallationWide: true})))(t); len(got.GetProviders()) != 0 {
		t.Errorf("after the removal: %v", got)
	}
	if got := must(w.aiProviders.GetAiPolicy(ctx, req(f.callers["viewer"], &pluxv1.GetAiPolicyRequest{})))(t); !got.GetEnabled() || got.GetProviders() != pluxv1.AiProviders_AI_PROVIDERS_OFF {
		t.Errorf("the policy of an organisation that chose none: %v", got)
	}
}

// allowAI sets AI up once, so that a refusal is the role's.
func (f *matrixFixture) allowAI(t *testing.T) {
	t.Helper()
	if !f.aiAllowed {
		f.w.setUpAI(t, f.owner())
		f.aiAllowed = true
	}
}
