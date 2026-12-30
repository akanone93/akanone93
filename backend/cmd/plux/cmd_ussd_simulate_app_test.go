// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

// fakeSimulator is the server's side of a small app: a menu, a PIN and an end.
type fakeSimulator struct {
	pluxv1connect.UnimplementedAppServiceHandler
	pluxv1connect.UnimplementedUssdSimulatorServiceHandler

	start *pluxv1.SimulateStartRequest
	typed []string
	ended int
}

func (*fakeSimulator) ListEnvironments(context.Context, *connect.Request[pluxv1.ListEnvironmentsRequest]) (*connect.Response[pluxv1.ListEnvironmentsResponse], error) {
	return connect.NewResponse(&pluxv1.ListEnvironmentsResponse{Environments: []*pluxv1.Environment{{Id: "env-dev", Key: "development"}, {Id: "env-prod", Key: "production"}}}), nil
}

func (f *fakeSimulator) SimulateStart(_ context.Context, r *connect.Request[pluxv1.SimulateStartRequest]) (*connect.Response[pluxv1.SimulateStartResponse], error) {
	f.start = r.Msg
	if r.Msg.GetReleaseSequence() == 0 {
		return connect.NewResponse(&pluxv1.SimulateStartResponse{Diagnostics: []*pluxv1.Diagnostic{{Code: "PLX-2400", Message: "a map has no text form"}}}), nil
	}
	return connect.NewResponse(&pluxv1.SimulateStartResponse{SessionId: "s-1", Screen: &pluxv1.SimulatedScreen{Text: "1 Balance", Kind: pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_CHOICE}}), nil
}

func (f *fakeSimulator) SimulateStep(_ context.Context, r *connect.Request[pluxv1.SimulateStepRequest]) (*connect.Response[pluxv1.SimulateStepResponse], error) {
	f.typed = append(f.typed, r.Msg.GetSessionId()+":"+r.Msg.GetReply())
	s := &pluxv1.SimulatedScreen{Text: "10 ETB", Kind: pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_END, Problems: []string{"PLX-4504"}}
	if r.Msg.GetReply() == "1" {
		s = &pluxv1.SimulatedScreen{Text: "Enter PIN", Kind: pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_SECRET}
	}
	return connect.NewResponse(&pluxv1.SimulateStepResponse{Screen: s}), nil
}

func (f *fakeSimulator) SimulateEnd(context.Context, *connect.Request[pluxv1.SimulateEndRequest]) (*connect.Response[pluxv1.SimulateEndResponse], error) {
	f.ended++
	return connect.NewResponse(&pluxv1.SimulateEndResponse{}), nil
}

// Verifies: CLI-009.
// With --app the server plays the release: a script checks its screens, the
// PIN reaches the server and is printed nowhere, and hanging up ends the
// session. A draft that does not compile says why.
func TestUssdSimulatePlaysAReleasedApp_CLI_009(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	fake := &fakeSimulator{}
	mux := http.NewServeMux()
	mux.Handle(pluxv1connect.NewAppServiceHandler(fake))
	mux.Handle(pluxv1connect.NewUssdSimulatorServiceHandler(fake))
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	t.Setenv(tokenEnv, "plux_pat_ussd")
	t.Setenv(serverEnv, srv.URL)
	t.Setenv(orgEnv, "org-1")

	script := writeTemp(t, "s.json", `{"dial":"*847*2#","expect":"1 Balance","steps":[{"reply":"1","expect":"Enter PIN"},{"reply":"4321","expect":"10 ETB"}]}`)
	code, out, errOut := simulate(nil, "", "--app", "app-1", "--environment", "production", "--release", "12", "--locale", "am", "--script", script)
	if code != exitOK || !strings.Contains(out, "> ****\n10 ETB\n(the session ended)") || !strings.Contains(errOut, "PLX-4504") || strings.Contains(out+errOut, "4321") {
		t.Fatalf("%d %q %q", code, out, errOut)
	}
	if s := fake.start; s.GetAppId() != "app-1" || s.GetEnvironmentId() != "env-prod" || s.GetReleaseSequence() != 12 || s.GetLocale() != "am" || s.GetProfile() != "simulator" || s.GetDial() != "*847*2#" {
		t.Errorf("start: %v", s)
	}
	if got := strings.Join(fake.typed, " "); got != "s-1:1 s-1:4321" || fake.ended != 0 {
		t.Errorf("steps: %q, %d ended", got, fake.ended)
	}
	if code, _, _ := simulate(nil, "", "--app", "app-1", "--release", "12", "--dial", "*847#"); code != exitOK || fake.ended != 1 || fake.start.GetEnvironmentId() != "env-dev" {
		t.Errorf("hang up: %d, %d ended, %v", code, fake.ended, fake.start)
	}
	if code, _, errOut := simulate(nil, "", "--app", "app-1", "--dial", "*847#"); code == exitOK || !strings.Contains(errOut, "PLX-2400") {
		t.Errorf("draft: %d %q", code, errOut)
	}
	if code, _, errOut := simulate(nil, "", "--app", "app-1", "--environment", "staging", "--dial", "*847#"); code != exitUsage || !strings.Contains(errOut, "staging") {
		t.Errorf("environment: %d %q", code, errOut)
	}
	if code, _, errOut := simulate(nil, "", "--release", "3", "--dial", "*847#"); code != exitUsage || !strings.Contains(errOut, "--app") {
		t.Errorf("no app: %d %q", code, errOut)
	}
}
