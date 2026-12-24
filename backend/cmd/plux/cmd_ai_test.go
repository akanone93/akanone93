// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"connectrpc.com/connect"
	"google.golang.org/protobuf/proto"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

// fakeAI is a server with one request, which it finishes after some
// progress, and the settings an administrator makes.
type fakeAI struct {
	pluxv1connect.UnimplementedAiServiceHandler
	pluxv1connect.UnimplementedAiProviderServiceHandler
	pluxv1connect.UnimplementedPluginServiceHandler

	mu       sync.Mutex
	plugins  []*pluxv1.Plugin
	proposal *pluxv1.AiProposal
	// broken is how many times the stream is lost before it reaches the end;
	// refusal is what watching answers instead.
	broken  int
	refusal error
	started *pluxv1.StartProposalRequest
	applied *pluxv1.ApplyProposalRequest
	// locked are the drafts the caller holds the editing lock of; taken
	// counts how often it took one, and held refuses them.
	locked map[string]bool
	taken  int
	held   bool

	providers []*pluxv1.AiProvider
	tasks     []*pluxv1.AiTaskModel
	spec      *pluxv1.AiProviderSpec
	// polls counts the reads until a new model has passed its test.
	polls  int
	policy pluxv1.AiProviders
}

func (f *fakeAI) ListPlugins(context.Context, *connect.Request[pluxv1.ListPluginsRequest]) (*connect.Response[pluxv1.ListPluginsResponse], error) {
	return connect.NewResponse(&pluxv1.ListPluginsResponse{Plugins: f.plugins}), nil
}

func (f *fakeAI) ReleaseLock(_ context.Context, r *connect.Request[pluxv1.ReleaseLockRequest]) (*connect.Response[pluxv1.ReleaseLockResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	delete(f.locked, r.Msg.GetPluginId()+"/"+r.Msg.GetSession())
	return connect.NewResponse(&pluxv1.ReleaseLockResponse{}), nil
}

func (f *fakeAI) AcquireLock(_ context.Context, r *connect.Request[pluxv1.AcquireLockRequest]) (*connect.Response[pluxv1.AcquireLockResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.held {
		return nil, connect.NewError(connect.CodeFailedPrecondition, errors.New("PLX-8020: Grace holds the editing lock"))
	}
	f.locked[r.Msg.GetPluginId()+"/"+r.Msg.GetSession()] = true
	f.taken++
	return connect.NewResponse(&pluxv1.AcquireLockResponse{}), nil
}

func (f *fakeAI) StartProposal(_ context.Context, r *connect.Request[pluxv1.StartProposalRequest]) (*connect.Response[pluxv1.StartProposalResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.started = r.Msg
	return connect.NewResponse(&pluxv1.StartProposalResponse{Proposal: &pluxv1.AiProposal{Id: "r1", Status: pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_QUEUED}}), nil
}

func (*fakeAI) RefineProposal(_ context.Context, r *connect.Request[pluxv1.RefineProposalRequest]) (*connect.Response[pluxv1.RefineProposalResponse], error) {
	return connect.NewResponse(&pluxv1.RefineProposalResponse{Proposal: &pluxv1.AiProposal{Id: "r1", Follows: r.Msg.GetId(), Prompt: r.Msg.GetPrompt()}}), nil
}

func (f *fakeAI) WatchProposal(_ context.Context, _ *connect.Request[pluxv1.WatchProposalRequest], s *connect.ServerStream[pluxv1.WatchProposalResponse]) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.refusal != nil {
		return f.refusal
	}
	running := pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_RUNNING
	steps := []*pluxv1.WatchProposalResponse{
		{Status: pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_QUEUED},
		{Status: running, Stage: pluxv1.AiStage_AI_STAGE_THINKING},
		{Status: running, Stage: pluxv1.AiStage_AI_STAGE_READING, Items: []string{"text", "button\x1b[2J"}},
		{Status: running, Stage: pluxv1.AiStage_AI_STAGE_WRITING, Applied: 1},
		{Status: running, Stage: pluxv1.AiStage_AI_STAGE_WRITING, Applied: 7},
		{Status: running, Stage: pluxv1.AiStage_AI_STAGE_CHECKING},
		{Status: running, Stage: pluxv1.AiStage_AI_STAGE_REPAIRING, Attempt: 1, Findings: 1},
	}
	for _, step := range steps {
		if err := s.Send(step); err != nil {
			return err //nolint:wrapcheck // a fake
		}
	}
	if f.broken > 0 {
		f.broken--
		return connect.NewError(connect.CodeUnavailable, errors.New("the server restarts"))
	}
	return s.Send(&pluxv1.WatchProposalResponse{Status: f.proposal.GetStatus(), Proposal: f.proposal}) //nolint:wrapcheck // a fake
}

func (f *fakeAI) GetProposal(context.Context, *connect.Request[pluxv1.GetProposalRequest]) (*connect.Response[pluxv1.GetProposalResponse], error) {
	return connect.NewResponse(&pluxv1.GetProposalResponse{Proposal: f.proposal}), nil
}

func (f *fakeAI) ListProposals(context.Context, *connect.Request[pluxv1.ListProposalsRequest]) (*connect.Response[pluxv1.ListProposalsResponse], error) {
	return connect.NewResponse(&pluxv1.ListProposalsResponse{Proposals: []*pluxv1.AiProposal{f.proposal}}), nil
}

func (f *fakeAI) RejectProposal(context.Context, *connect.Request[pluxv1.RejectProposalRequest]) (*connect.Response[pluxv1.RejectProposalResponse], error) {
	return connect.NewResponse(&pluxv1.RejectProposalResponse{Proposal: f.proposal}), nil
}

func (f *fakeAI) CancelProposal(context.Context, *connect.Request[pluxv1.CancelProposalRequest]) (*connect.Response[pluxv1.CancelProposalResponse], error) {
	return connect.NewResponse(&pluxv1.CancelProposalResponse{Proposal: f.proposal}), nil
}

func (f *fakeAI) ApplyProposal(_ context.Context, r *connect.Request[pluxv1.ApplyProposalRequest]) (*connect.Response[pluxv1.ApplyProposalResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	// Like the server, it writes only under the lock of every draft it changes.
	for _, draft := range []string{"", "p1"} {
		if !f.locked[draft+"/"+r.Msg.GetSessionId()] {
			return nil, connect.NewError(connect.CodeFailedPrecondition, errors.New("PLX-8020: acquire the editing lock first"))
		}
	}
	f.applied = r.Msg
	done := proto.CloneOf(f.proposal)
	done.Changes[0].Accepted = true
	return connect.NewResponse(&pluxv1.ApplyProposalResponse{
		Proposal: done, Drafts: []*pluxv1.ChangeSetDraftResult{{PluginId: "p1"}, {PluginId: ""}},
		Conflicts: []*pluxv1.AiConflict{{Change: 2, Reason: "the element is gone"}},
	}), nil
}

func (*fakeAI) GetAiAvailability(context.Context, *connect.Request[pluxv1.GetAiAvailabilityRequest]) (*connect.Response[pluxv1.GetAiAvailabilityResponse], error) {
	return connect.NewResponse(&pluxv1.GetAiAvailabilityResponse{
		Tasks: []*pluxv1.AiTaskAvailability{
			{Task: pluxv1.AiTask_AI_TASK_PAGE, Available: true, Provider: "Ollama", Model: "small", Local: true},
			{Task: pluxv1.AiTask_AI_TASK_EDIT, Code: "PLX-9005", Reason: "no model does this task"},
		},
		Limits: []*pluxv1.LimitUsage{{Key: "ai.requestsPerHourPerUser", Value: 55, Effective: 60, Warning: true}},
	}), nil
}

func (*fakeAI) GetAiUsage(_ context.Context, r *connect.Request[pluxv1.GetAiUsageRequest]) (*connect.Response[pluxv1.GetAiUsageResponse], error) {
	if r.Msg.GetFrom() != "2026-12-01" {
		return nil, connect.NewError(connect.CodeInvalidArgument, errors.New("from"))
	}
	use := &pluxv1.AiUsage{Requests: 3, InputTokens: 1200, OutputTokens: 340}
	return connect.NewResponse(&pluxv1.GetAiUsageResponse{
		Rows:  []*pluxv1.AiUsageRow{{Actor: &pluxv1.Actor{Display: "Ada"}, Task: pluxv1.AiTask_AI_TASK_PAGE, Model: "small", Usage: use}},
		Total: use,
	}), nil
}

func (f *fakeAI) ListAiProviders(context.Context, *connect.Request[pluxv1.ListAiProvidersRequest]) (*connect.Response[pluxv1.ListAiProvidersResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	for _, p := range f.providers {
		for _, m := range p.GetModels() {
			if m.GetTest() != pluxv1.AiModelTest_AI_MODEL_TEST_TESTING {
				continue
			}
			if f.polls--; f.polls < 0 {
				m.Test, m.Format, m.Images = pluxv1.AiModelTest_AI_MODEL_TEST_PASSED, "schema", true
				if m.GetModel() == "broken" {
					m.Test, m.TestCode, m.TestMessage = pluxv1.AiModelTest_AI_MODEL_TEST_FAILED, "PLX-9002", "the provider cannot be reached"
				}
			}
		}
	}
	out := &pluxv1.ListAiProvidersResponse{Tasks: f.tasks}
	for _, p := range f.providers {
		out.Providers = append(out.Providers, proto.CloneOf(p))
	}
	return connect.NewResponse(out), nil
}

func (f *fakeAI) CreateAiProvider(_ context.Context, r *connect.Request[pluxv1.CreateAiProviderRequest]) (*connect.Response[pluxv1.CreateAiProviderResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.spec = r.Msg.GetSpec()
	p := &pluxv1.AiProvider{Id: "v-" + r.Msg.GetKey(), Key: r.Msg.GetKey(), Name: f.spec.GetName(), BaseUrl: f.spec.GetBaseUrl(), Enabled: f.spec.GetEnabled(), Installation: r.Msg.GetInstallationWide()}
	f.providers = append(f.providers, p)
	return connect.NewResponse(&pluxv1.CreateAiProviderResponse{Provider: p}), nil
}

func (f *fakeAI) UpdateAiProvider(_ context.Context, r *connect.Request[pluxv1.UpdateAiProviderRequest]) (*connect.Response[pluxv1.UpdateAiProviderResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.spec = r.Msg.GetSpec()
	for _, p := range f.providers {
		if p.GetId() == r.Msg.GetId() {
			p.Name, p.BaseUrl, p.Enabled = f.spec.GetName(), f.spec.GetBaseUrl(), f.spec.GetEnabled()
			p.OfferedToAll, p.OfferedTo = f.spec.GetOfferedToAll(), f.spec.GetOfferedTo()
			return connect.NewResponse(&pluxv1.UpdateAiProviderResponse{Provider: proto.CloneOf(p)}), nil
		}
	}
	return nil, connect.NewError(connect.CodeNotFound, nil)
}

func (f *fakeAI) DeleteAiProvider(_ context.Context, r *connect.Request[pluxv1.DeleteAiProviderRequest]) (*connect.Response[pluxv1.DeleteAiProviderResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.providers = slices.DeleteFunc(f.providers, func(p *pluxv1.AiProvider) bool { return p.GetId() == r.Msg.GetId() })
	return connect.NewResponse(&pluxv1.DeleteAiProviderResponse{}), nil
}

func (f *fakeAI) CreateAiModel(_ context.Context, r *connect.Request[pluxv1.CreateAiModelRequest]) (*connect.Response[pluxv1.CreateAiModelResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	m := &pluxv1.AiModel{
		Id: "m-" + r.Msg.GetModel(), ProviderId: r.Msg.GetProviderId(), Model: r.Msg.GetModel(), Name: firstOf(r.Msg.GetName(), r.Msg.GetModel()),
		ContextTokens: r.Msg.GetContextTokens(), Test: pluxv1.AiModelTest_AI_MODEL_TEST_TESTING,
	}
	for _, p := range f.providers {
		if p.GetId() == r.Msg.GetProviderId() {
			p.Models = append(p.Models, m)
		}
	}
	f.polls = 2
	return connect.NewResponse(&pluxv1.CreateAiModelResponse{Model: proto.CloneOf(m)}), nil
}

// change edits one model.
func (f *fakeAI) change(id string, edit func(*pluxv1.AiModel)) *pluxv1.AiModel {
	f.mu.Lock()
	defer f.mu.Unlock()
	for _, p := range f.providers {
		for _, m := range p.GetModels() {
			if m.GetId() == id {
				edit(m)
				return proto.CloneOf(m)
			}
		}
	}
	return nil
}

func (f *fakeAI) UpdateAiModel(_ context.Context, r *connect.Request[pluxv1.UpdateAiModelRequest]) (*connect.Response[pluxv1.UpdateAiModelResponse], error) {
	return connect.NewResponse(&pluxv1.UpdateAiModelResponse{Model: f.change(r.Msg.GetId(), func(m *pluxv1.AiModel) {
		m.Name, m.ContextTokens = r.Msg.GetName(), r.Msg.GetContextTokens()
	})}), nil
}

func (f *fakeAI) TestAiModel(_ context.Context, r *connect.Request[pluxv1.TestAiModelRequest]) (*connect.Response[pluxv1.TestAiModelResponse], error) {
	return connect.NewResponse(&pluxv1.TestAiModelResponse{Model: f.change(r.Msg.GetId(), func(m *pluxv1.AiModel) {
		m.Test = pluxv1.AiModelTest_AI_MODEL_TEST_TESTING
	})}), nil
}

func (f *fakeAI) DeleteAiModel(_ context.Context, r *connect.Request[pluxv1.DeleteAiModelRequest]) (*connect.Response[pluxv1.DeleteAiModelResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	for _, p := range f.providers {
		p.Models = slices.DeleteFunc(p.Models, func(m *pluxv1.AiModel) bool { return m.GetId() == r.Msg.GetId() })
	}
	return connect.NewResponse(&pluxv1.DeleteAiModelResponse{}), nil
}

func (f *fakeAI) SetAiTaskModel(_ context.Context, r *connect.Request[pluxv1.SetAiTaskModelRequest]) (*connect.Response[pluxv1.SetAiTaskModelResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.tasks = nil
	if r.Msg.GetModelId() != "" {
		f.tasks = []*pluxv1.AiTaskModel{{Task: r.Msg.GetTask(), ModelId: r.Msg.GetModelId(), FallbackModelId: r.Msg.GetFallbackModelId(), Installation: r.Msg.GetInstallationWide()}}
	}
	return connect.NewResponse(&pluxv1.SetAiTaskModelResponse{Tasks: f.tasks}), nil
}

func (f *fakeAI) GetAiPolicy(context.Context, *connect.Request[pluxv1.GetAiPolicyRequest]) (*connect.Response[pluxv1.GetAiPolicyResponse], error) {
	return connect.NewResponse(&pluxv1.GetAiPolicyResponse{Providers: f.policy}), nil
}

func (f *fakeAI) SetAiPolicy(_ context.Context, r *connect.Request[pluxv1.SetAiPolicyRequest]) (*connect.Response[pluxv1.SetAiPolicyResponse], error) {
	f.policy = r.Msg.GetProviders()
	return connect.NewResponse(&pluxv1.SetAiPolicyResponse{Providers: f.policy}), nil
}

// aiCLI serves f and returns a function that runs plux ai against it.
func aiCLI(t *testing.T, f *fakeAI) func(stdin string, args ...string) (code int, stdout, stderr string) {
	t.Helper()
	t.Setenv(tokenEnv, "plux_pat_ai")
	t.Setenv(serverEnv, "")
	t.Setenv(orgEnv, "")
	t.Chdir(t.TempDir())
	mux := http.NewServeMux()
	mux.Handle(pluxv1connect.NewAiServiceHandler(f))
	mux.Handle(pluxv1connect.NewAiProviderServiceHandler(f))
	mux.Handle(pluxv1connect.NewPluginServiceHandler(f))
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	return func(stdin string, args ...string) (int, string, string) {
		var out, errOut bytes.Buffer
		e := newEnv(&out, &errOut)
		e.creds, e.stdin, e.pollInterval, e.ctx = credentials{dir: t.TempDir()}, strings.NewReader(stdin), time.Millisecond, t.Context()
		return e.ai(append(args, "--server", srv.URL)), out.String(), errOut.String()
	}
}

// readyProposal is a finished proposal with two ordinary changes that need
// each other and one that touches security. Its texts try to write to the
// terminal.
func readyProposal() *pluxv1.AiProposal {
	return &pluxv1.AiProposal{
		Id: "r1", AppId: "a1", PluginId: "p1", Task: pluxv1.AiTask_AI_TASK_PAGE, Status: pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_READY,
		Prompt: strings.Repeat("a list of loans ", 8), Provider: "Ollama", Model: "small", Local: true, Usage: &pluxv1.AiUsage{InputTokens: 1000, OutputTokens: 234},
		Summary: "A list\x1b[31m of loans.\r\u202e", Warnings: []*pluxv1.Diagnostic{{Code: "PLX-1500", Severity: pluxv1.Severity_SEVERITY_WARNING, Message: "low contrast", Location: &pluxv1.Location{File: "plugins/loans/pages/loans.json"}}},
		Changes: []*pluxv1.AiChange{
			{Id: 1, Group: 1, Op: "createDocument", File: "plugins/loans/pages/loans.json", After: []byte(`{"key":"loans"}`)},
			{Id: 2, Group: 1, Op: "upsertEntry", File: "plugins/loans/plugin.json", Path: "/routes", Name: "loans"},
			{Id: 3, Group: 2, Op: "setValue", File: "app.json", Path: "/permissions", Before: []byte(`[]`), After: []byte(`["camera"]`), Security: []string{"asks for a permission"}},
		},
	}
}

// Verifies: CLI-003, CLI-007, AI-005.
// plux ai page picks the app's only plugin, tells each step once on standard
// error, and shows the proposal without a control character of the model.
func TestAIPageShowsTheProposal(t *testing.T) {
	f := &fakeAI{plugins: []*pluxv1.Plugin{{Id: "p1", Key: "loans"}, {Id: "p0", Key: "old", Archived: true}}, proposal: readyProposal(), broken: 2}
	ai := aiCLI(t, f)
	code, out, stderr := ai("a list of loans\n", "page", "--app", "a1", "-")
	if code != exitOK {
		t.Fatalf("exit %d: %s", code, stderr)
	}
	if f.started.GetPluginId() != "p1" || f.started.GetPrompt() != "a list of loans" || f.started.GetTask() != pluxv1.AiTask_AI_TASK_PAGE {
		t.Errorf("request = %v", f.started)
	}
	for _, want := range []string{
		"Proposal r1: ready, by small, inside the installation, 1234 tokens\n", "A list[31m of loans.\n", "  1  create  plugins/loans/pages/loans.json           goes with 2\n", "  2  add     plugins/loans/plugin.json /routes loans  goes with 1\n",
		"  3  set     app.json /permissions                    SECURITY: asks for a permission\n", "plugins/loans/pages/loans.json: warning PLX-1500 low contrast\n", "plux ai accept r1\n",
	} {
		if !strings.Contains(out, want) {
			t.Errorf("no %q in\n%s", want, out)
		}
	}
	if strings.ContainsAny(out+stderr, "\x1b\r\u202e") {
		t.Errorf("a control character reached the terminal: %q %q", out, stderr)
	}
	// Two lost connections were taken up again, each telling the steps once.
	if n := strings.Count(stderr, "Writing\n"); n != 3 || !strings.Contains(stderr, "Reading about text, button[2J\n") || !strings.Contains(stderr, "Repairing, attempt 1: 1 finding\n") {
		t.Errorf("%d times Writing in\n%s", n, stderr)
	}
}

// Verifies: CLI-007.
// With --json, standard output is one JSON object with the values; a failed
// request exits with 1 and says why.
func TestAIPageAsJSONAndFailed(t *testing.T) {
	f := &fakeAI{plugins: []*pluxv1.Plugin{{Id: "p1", Key: "loans"}, {Id: "p2", Key: "cards"}}, proposal: readyProposal()}
	ai := aiCLI(t, f)
	code, out, stderr := ai("", "page", "--app", "a1", "--plugin", "cards", "--json", "a card")
	var got struct {
		Status  string `json:"status"`
		Changes []struct {
			After any `json:"after"`
		} `json:"changes"`
	}
	if err := json.Unmarshal([]byte(out), &got); err != nil || code != exitOK {
		t.Fatalf("exit %d, %v: %s %s", code, err, out, stderr)
	}
	if after, _ := got.Changes[0].After.(map[string]any); got.Status != "ready" || after["key"] != "loans" || f.started.GetPluginId() != "p2" {
		t.Errorf("got %+v, plugin %s", got, f.started.GetPluginId())
	}

	f.proposal = &pluxv1.AiProposal{
		Id: "r1", Status: pluxv1.AiProposalStatus_AI_PROPOSAL_STATUS_FAILED, ErrorCode: "PLX-9001", ErrorMessage: "no usable answer",
		Errors: []*pluxv1.Diagnostic{{Code: "PLX-1003", Severity: pluxv1.Severity_SEVERITY_ERROR, Message: "unknown widget", Location: &pluxv1.Location{File: "pages/x.json"}}},
	}
	if code, out, _ := ai("", "refine", "r0", "smaller"); code != exitFailed || !strings.Contains(out, "PLX-9001: no usable answer\npages/x.json: error PLX-1003 unknown widget\n") {
		t.Errorf("exit %d: %s", code, out)
	}
	if code, out, _ := ai("", "refine", "r0", "smaller", "--detach"); code != exitOK || !strings.Contains(out, "plux ai show r1") {
		t.Errorf("exit %d: %s", code, out)
	}
}

// Verifies: CLI-007.
// What a person has to correct is a usage error that says how.
func TestAIPageNeedsAPlugin(t *testing.T) {
	f := &fakeAI{proposal: readyProposal()}
	ai := aiCLI(t, f)
	for _, c := range []struct {
		plugins []*pluxv1.Plugin
		args    []string
		want    string
	}{
		{nil, []string{"page", "--app", "a1", "x"}, "the app has no plugin"},
		{[]*pluxv1.Plugin{{Key: "a"}, {Key: "b"}}, []string{"page", "--app", "a1", "x"}, "--plugin: a, b"},
		{[]*pluxv1.Plugin{{Key: "a"}}, []string{"page", "--app", "a1", "--plugin", "c", "x"}, `no plugin "c"; it has a`},
		{nil, []string{"page", "x"}, "no app"},
		{nil, []string{"page", "--app", "a1", "two", "words"}, "Usage: plux ai page"},
		{nil, []string{"paint"}, "Usage: plux ai <command>"},
		{nil, []string{"model", "paint"}, "Usage: plux ai model"},
	} {
		f.plugins = c.plugins
		if code, _, stderr := ai("", c.args...); code != exitUsage || !strings.Contains(stderr, c.want) {
			t.Errorf("%v: exit %d: %s", c.args, code, stderr)
		}
	}
}

// Verifies: CLI-003, AI-010.
// Each task has its command. What is about a document is told by its path,
// which also says the plugin; the rest makes something new in a plugin.
func TestAIAsksForEveryTask(t *testing.T) {
	f := &fakeAI{plugins: []*pluxv1.Plugin{{Id: "p1", Key: "loans"}, {Id: "p2", Key: "cards"}}, proposal: readyProposal()}
	ai := aiCLI(t, f)
	page := "plugins/cards/pages/home.page.json"
	for _, c := range []struct {
		args             []string
		task             pluxv1.AiTask
		plugin, document string
	}{
		{[]string{"page", "--document", page}, pluxv1.AiTask_AI_TASK_PAGE, "p2", page},
		{[]string{"plugin", "--plugin", "loans"}, pluxv1.AiTask_AI_TASK_PLUGIN, "p1", ""},
		{[]string{"graph", "--plugin", "cards"}, pluxv1.AiTask_AI_TASK_GRAPH, "p2", ""},
		{[]string{"graph", "--document", "plugins/loans/actions/pay.graph.json"}, pluxv1.AiTask_AI_TASK_GRAPH, "p1", "plugins/loans/actions/pay.graph.json"},
		{[]string{"mock", "--document", page}, pluxv1.AiTask_AI_TASK_MOCK, "p2", page},
		{[]string{"mock", "--document", "app.json"}, pluxv1.AiTask_AI_TASK_MOCK, "", "app.json"},
	} {
		f.started = nil
		code, out, stderr := ai("", append(c.args, "--app", "a1", "do it")...)
		if code != exitOK || !strings.Contains(out, "Proposal r1: ready") {
			t.Errorf("%v: exit %d: %s", c.args, code, stderr)
		}
		if got := f.started; got.GetTask() != c.task || got.GetPluginId() != c.plugin || got.GetDocument() != c.document || got.GetPrompt() != "do it" {
			t.Errorf("%v: request = %v", c.args, got)
		}
	}
	for _, c := range []struct {
		args []string
		want string
	}{
		{[]string{"mock"}, "name the document with --document"},
		{[]string{"page", "--document", "home.page.json"}, "is no document of a project"},
		{[]string{"page", "--document", "plugins/shop/pages/home.page.json"}, `no plugin "shop"; it has loans, cards`},
		{[]string{"page", "--plugin", "cards", "--document", page}, "--plugin is for something new"},
		{[]string{"plugin", "--document", page}, "Usage: plux ai plugin"},
	} {
		f.started = nil
		if code, _, stderr := ai("", append(c.args, "--app", "a1", "do it")...); code != exitUsage || f.started != nil || !strings.Contains(stderr, c.want) {
			t.Errorf("%v: exit %d: %s", c.args, code, stderr)
		}
	}
}

// Verifies: AI-005.
// The server's answer ends the waiting; a connection that never comes back
// ends it after some tries, and both name the request.
func TestAIPageWhenWatchingFails(t *testing.T) {
	f := &fakeAI{plugins: []*pluxv1.Plugin{{Id: "p1", Key: "loans"}}, proposal: readyProposal()}
	ai := aiCLI(t, f)
	f.refusal = connect.NewError(connect.CodePermissionDenied, errors.New("PLX-6001: no longer allowed"))
	if code, _, stderr := ai("", "page", "--app", "a1", "x"); code != exitFailed || !strings.Contains(stderr, "no longer allowed") {
		t.Errorf("exit %d: %s", code, stderr)
	}
	f.refusal = connect.NewError(connect.CodeUnavailable, errors.New("down"))
	if code, _, stderr := ai("", "page", "--app", "a1", "x"); code != exitUnavailable || !strings.Contains(stderr, "the request goes on. See it with plux ai show r1") {
		t.Errorf("exit %d: %s", code, stderr)
	}
}

// Verifies: AI-005, AI-042, SRV-040.
// Accepting never leaves out a change that touches security without being
// told to, and gives up the editing locks it took.
func TestAIAcceptAsksAboutSecurity(t *testing.T) {
	f := &fakeAI{proposal: readyProposal(), locked: map[string]bool{}}
	ai := aiCLI(t, f)
	code, _, stderr := ai("", "accept", "r1")
	if code != exitUsage || f.applied != nil || !strings.Contains(stderr, "SECURITY: asks for a permission") || !strings.Contains(stderr, "--skip-security") {
		t.Fatalf("exit %d, applied %v: %s", code, f.applied, stderr)
	}
	for _, c := range []struct {
		args []string
		want []int32
	}{{[]string{"--skip-security"}, nil}, {[]string{"--changes", "1, 3"}, []int32{1, 3}}} {
		f.applied, f.taken = nil, 0
		code, out, stderr := ai("", append([]string{"accept", "r1"}, c.args...)...)
		if code != exitOK || !slices.Equal(f.applied.GetChanges(), c.want) || f.applied.GetSessionId() != importSession {
			t.Errorf("%v: exit %d, applied %v: %s", c.args, code, f.applied, stderr)
		}
		if !strings.Contains(out, "Accepted 1 of 3 changes") || !strings.Contains(out, "2, the element is gone") {
			t.Errorf("%v: %s", c.args, out)
		}
		if f.taken != 2 || len(f.locked) != 0 {
			t.Errorf("took %d locks and kept %v", f.taken, f.locked)
		}
	}
	f.applied, f.held = nil, true
	if code, _, stderr := ai("", "accept", "r1", "--skip-security"); code != exitFailed || f.applied != nil || !strings.Contains(stderr, "Grace holds the editing lock") {
		t.Errorf("under somebody else's lock: exit %d: %s", code, stderr)
	}
	for _, args := range [][]string{{"--changes", "one"}, {"--changes", "0"}, {"--changes", "1", "--skip-security"}} {
		if code, _, stderr := ai("", append([]string{"accept", "r1"}, args...)...); code != exitUsage {
			t.Errorf("%v: exit %d: %s", args, code, stderr)
		}
	}
}

// Verifies: AI-005, AI-041.
func TestAIReviewAndUsage(t *testing.T) {
	ai := aiCLI(t, &fakeAI{proposal: readyProposal()})
	for _, c := range []struct {
		args []string
		want string
	}{
		{[]string{"list", "--app", "a1"}, "a list of loans a list of loans a list of loans a list of l…\n"},
		{[]string{"show", "r1"}, "Proposal r1: ready"},
		{[]string{"reject", "r1"}, "Rejected. The draft is as it was.\n"},
		{[]string{"cancel", "r1"}, "Cancelled.\n"},
		{[]string{"status", "--app", "a1"}, "page  yes, by small, inside the installation\nedit  no: PLX-9005 no model does this task\n\nai.requestsPerHourPerUser  55 of 60  nearly used up\n"},
		{[]string{"usage", "--from", "2026-12-01"}, "Ada     page  small  3         1200       340\nTotal"},
	} {
		if code, out, stderr := ai("", c.args...); code != exitOK || !strings.Contains(out, c.want) {
			t.Errorf("%v: exit %d:\n%s%s", c.args, code, out, stderr)
		}
	}
}

// Verifies: AI-001, AI-040, CLI-003.
// An administrator sets up a provider from the terminal: the credential
// comes from standard input and is never printed, a change keeps what is
// not named, and adding a model shows the result of its test.
func TestAIProviderSetup(t *testing.T) {
	f := &fakeAI{policy: pluxv1.AiProviders_AI_PROVIDERS_OFF}
	ai := aiCLI(t, f)
	run := func(want int, stdin string, args ...string) (stdout, stderr string) {
		t.Helper()
		code, out, errOut := ai(stdin, args...)
		if code != want {
			t.Fatalf("%v: exit %d: %s", args, code, errOut)
		}
		if strings.Contains(out+errOut, "a-made-up-value") {
			t.Fatalf("%v printed the credential", args)
		}
		return out, errOut
	}
	expect := func(got, want string) {
		t.Helper()
		if !strings.Contains(got, want) {
			t.Errorf("no %q in\n%s", want, got)
		}
	}
	out, _ := run(exitOK, "a-made-up-value\n", "provider", "add", "hosted", "--url", "https://api.example.com/v1", "--credential-stdin")
	expect(out, "plux ai model add hosted <model>\n")
	if f.spec.GetCredential() != "a-made-up-value" || !f.spec.GetEnabled() || f.spec.GetName() != "hosted" {
		t.Error("the provider was not sent as given")
	}
	out, _ = run(exitOK, "", "provider", "set", "hosted", "--name", "Hosted")
	expect(out, "hosted: Hosted, https://api.example.com/v1\n")
	if f.spec.GetCredential() != "" || !f.spec.GetEnabled() || f.spec.GetBaseUrl() != "https://api.example.com/v1" {
		t.Errorf("a change of the name sent %v", f.spec)
	}
	out, _ = run(exitOK, "", "provider", "set", "hosted", "--disable", "--clear-credential")
	expect(out, "switched off")
	if !f.spec.GetClearCredential() {
		t.Error("the credential was not removed")
	}
	run(exitOK, "", "provider", "set", "hosted", "--enable")

	out, _ = run(exitOK, "", "provider", "add", "ollama", "--url", "http://ollama:11434/v1", "--installation")
	expect(out, "No organisation may use it yet")
	run(exitOK, "", "provider", "set", "ollama", "--installation", "--offer", "o1,o2")
	if f.spec.GetOfferedToAll() || !slices.Equal(f.spec.GetOfferedTo(), []string{"o1", "o2"}) {
		t.Errorf("offered: %v", f.spec)
	}
	run(exitOK, "", "provider", "set", "ollama", "--installation", "--offer", "all")
	_, stderr := run(exitUsage, "", "provider", "set", "ollama", "--name", "x")
	expect(stderr, "with --installation")

	out, _ = run(exitOK, "", "model", "add", "hosted", "vendor/large", "--name", "Large", "--context", "128000")
	expect(out, "vendor/large (Large): passed, format schema, reads images, tokens are estimated, 128000 tokens of context\n")
	out, _ = run(exitFailed, "", "model", "add", "hosted", "broken")
	expect(out, "broken: failed, PLX-9002 the provider cannot be reached\n")
	out, _ = run(exitOK, "", "model", "test", "hosted/broken", "--detach")
	expect(out, "the test is running")
	out, _ = run(exitOK, "", "model", "set", "Large", "--name", "Big")
	expect(out, "(Big)")
	expect(out, "128000 tokens")

	out, _ = run(exitOK, "", "model", "use", "Big", "--task", "page", "--fallback", "broken")
	expect(out, "page  hosted/vendor/large, then hosted/broken\n")
	out, _ = run(exitOK, "", "provider", "list")
	expect(out, "ollama: ollama, http://ollama:11434/v1, of the installation\nModels by task:\n")
	out, _ = run(exitOK, "", "model", "use", "none")
	expect(out, "No model is chosen")

	out, _ = run(exitOK, "", "policy")
	expect(out, "off: nobody")
	expect(out, "does not permit AI")
	out, _ = run(exitOK, "", "policy", "local")
	expect(out, "local: only models inside")
	run(exitUsage, "", "policy", "everything")

	run(exitOK, "", "model", "remove", "broken")
	_, stderr = run(exitUsage, "", "model", "remove", "broken")
	expect(stderr, "there is no model")
	out, _ = run(exitOK, "", "provider", "remove", "hosted")
	expect(out, "Removed hosted and its 1 model.\n")
	out, _ = run(exitOK, "", "provider", "list", "--json")
	var list struct {
		Providers []struct {
			Key          string `json:"key"`
			OfferedToAll bool   `json:"offeredToAll"`
		} `json:"providers"`
	}
	if err := json.Unmarshal([]byte(out), &list); err != nil || len(list.Providers) != 1 || !list.Providers[0].OfferedToAll {
		t.Errorf("%v: %s", err, out)
	}
}

// Verifies: AI-001.
func TestAIProviderFlagsThatContradict(t *testing.T) {
	f := &fakeAI{providers: []*pluxv1.AiProvider{{Id: "v1", Key: "a", Models: []*pluxv1.AiModel{{Id: "m1", Model: "same"}}}, {Id: "v2", Key: "b", Models: []*pluxv1.AiModel{{Id: "m2", Model: "same"}}}}}
	ai := aiCLI(t, f)
	for _, args := range [][]string{
		{"provider", "add", "x"},
		{"provider", "add", "x", "--url", "https://x.example", "--offer", "all"},
		{"provider", "add", "x", "--url", "https://x.example", "--credential-stdin"},
		{"provider", "set", "a", "--enable", "--disable"},
		{"provider", "set", "a", "--credential-stdin", "--clear-credential"},
		{"provider", "set", "missing"},
		{"model", "add", "a", "m", "--context", "-1"},
		{"model", "set", "a/same", "--context", "-1"},
		{"model", "test", "same"},
		{"model", "use", "a/same", "--task", "paint"},
		{"policy", "off", "local"},
	} {
		if code, _, stderr := ai("", args...); code != exitUsage {
			t.Errorf("%v: exit %d: %s", args, code, stderr)
		}
	}
	if f.spec != nil {
		t.Errorf("something was sent: %v", f.spec)
	}
}
