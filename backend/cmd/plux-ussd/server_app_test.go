// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package main

import (
	"context"
	"net/http"
	"net/http/httptest"
	"slices"
	"strings"
	"testing"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

// fakeSimulator is the server's side of a small app: a menu, a PIN and an end.
type fakeSimulator struct {
	pluxv1connect.UnimplementedUssdSimulatorServiceHandler

	start      *pluxv1.SimulateStartRequest
	token, org string
	typed      []string
	ended      int
}

func (f *fakeSimulator) SimulateStart(_ context.Context, r *connect.Request[pluxv1.SimulateStartRequest]) (*connect.Response[pluxv1.SimulateStartResponse], error) {
	f.start, f.token, f.org = r.Msg, r.Header().Get("Authorization"), r.Header().Get("X-Plux-Organization")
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
	mux.Handle(pluxv1connect.NewUssdSimulatorServiceHandler(fake))
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	t.Setenv(tokenEnv, "plux_pat_ussd")
	app := []string{"--server", srv.URL, "--org", "org-1", "--app", "app-1", "--environment-id", "env-prod"}
	play := func(args ...string) (int, string, string) {
		return simulate(nil, "", append(slices.Clone(app), args...)...)
	}

	script := writeTemp(t, "s.json", `{"dial":"*847*2#","expect":"1 Balance","steps":[{"reply":"1","expect":"Enter PIN"},{"reply":"4321","expect":"10 ETB"}]}`)
	code, out, errOut := play("--release", "12", "--locale", "am", "--script", script)
	if code != cliio.ExitOK || !strings.Contains(out, "> ****\n10 ETB\n(the session ended)") || !strings.Contains(errOut, "PLX-4504") || strings.Contains(out+errOut, "4321") {
		t.Fatalf("%d %q %q", code, out, errOut)
	}
	if s := fake.start; s.GetAppId() != "app-1" || s.GetEnvironmentId() != "env-prod" || s.GetReleaseSequence() != 12 || s.GetLocale() != "am" || s.GetProfile() != "simulator" || s.GetDial() != "*847*2#" {
		t.Errorf("start: %v", s)
	}
	if fake.token != "Bearer plux_pat_ussd" || fake.org != "org-1" {
		t.Error("the call carries another token or organisation")
	}
	if got := strings.Join(fake.typed, " "); got != "s-1:1 s-1:4321" || fake.ended != 0 {
		t.Errorf("steps: %q, %d ended", got, fake.ended)
	}
	if code, _, _ := play("--release", "12", "--dial", "*847#"); code != cliio.ExitOK || fake.ended != 1 {
		t.Errorf("hang up: %d, %d ended, %v", code, fake.ended, fake.start)
	}
	if code, _, errOut := play("--dial", "*847#"); code == cliio.ExitOK || !strings.Contains(errOut, "PLX-2400") {
		t.Errorf("draft: %d %q", code, errOut)
	}
	if code, _, errOut := simulate(nil, "", "--app", "app-1", "--dial", "*847#"); code != cliio.ExitUsage || !strings.Contains(errOut, "--server") {
		t.Errorf("no server: %d %q", code, errOut)
	}
}
