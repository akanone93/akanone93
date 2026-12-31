// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

// started is what a command handed to plux-ussd.
type started struct{ args, vars []string }

func ussdStarts(t *testing.T, args ...string) (started, int, string) {
	t.Helper()
	var got started
	var out, errOut strings.Builder
	e := newEnv(&out, &errOut)
	e.ussdProgram = func(_ env, args, vars []string) int {
		got = started{args, vars}
		return 7
	}
	code := e.ussd(args)
	return got, code, errOut.String()
}

// Verifies: CLI-009, CLI-011.
// plux passes a local session and a contract test on as they are, with the
// exit code, and no token of a server goes with them.
func TestUssdProgramStarted_CLI_009(t *testing.T) {
	t.Parallel()
	got, code, _ := ussdStarts(t, "simulate", "-C", "app", "--locale", "am", "--dial", "*847#", "--json")
	slices.Sort(got.args[1:])
	if want := []string{"simulate", "--C=app", "--dial=*847#", "--json=true", "--locale=am"}; code != 7 || !slices.Equal(got.args, want) || got.vars != nil {
		t.Errorf("simulate: %d %q", code, got.args)
	}
	got, code, _ = ussdStarts(t, "adapters", "test", "--profile", "simulator")
	if want := []string{"contract", "--profile", "simulator"}; code != 7 || !slices.Equal(got.args, want) || got.vars != nil {
		t.Errorf("contract: %d %q", code, got.args)
	}
	if got, code, _ = ussdStarts(t, "simulate", "--nope"); code != exitUsage || got.args != nil {
		t.Errorf("an unknown flag: %d %q", code, got.args)
	}
}

type fakeApps struct {
	pluxv1connect.UnimplementedAppServiceHandler
}

func (fakeApps) ListEnvironments(context.Context, *connect.Request[pluxv1.ListEnvironmentsRequest]) (*connect.Response[pluxv1.ListEnvironmentsResponse], error) {
	return connect.NewResponse(&pluxv1.ListEnvironmentsResponse{Environments: []*pluxv1.Environment{{Id: "env-dev", Key: "development"}, {Id: "env-prod", Key: "production"}}}), nil
}

// Verifies: CLI-009.
// For an app of the server plux finds the environment and hands the token over
// in the environment of the program, never as an argument.
func TestUssdProgramForAnApp_CLI_009(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	mux := http.NewServeMux()
	mux.Handle(pluxv1connect.NewAppServiceHandler(fakeApps{}))
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	t.Setenv(tokenEnv, "plux_pat_ussd")
	t.Setenv(serverEnv, srv.URL)
	t.Setenv(orgEnv, "org-1")

	got, code, errOut := ussdStarts(t, "simulate", "--app", "app-1", "--environment", "production", "--release", "12")
	want := []string{"simulate", "--release=12", "--server=" + srv.URL, "--org=org-1", "--app=app-1", "--environment-id=env-prod"}
	if code != 7 || !slices.Equal(got.args, want) || !slices.Equal(got.vars, []string{tokenEnv + "=plux_pat_ussd"}) {
		t.Errorf("%d %q %q", code, got.args, errOut)
	}
	if got, _, _ = ussdStarts(t, "simulate", "--app", "app-1"); !slices.Contains(got.args, "--environment-id=env-dev") {
		t.Errorf("the default environment: %q", got.args)
	}
	if got, code, errOut = ussdStarts(t, "simulate", "--app", "app-1", "--environment", "staging"); code != exitUsage || !strings.Contains(errOut, "staging") || got.args != nil {
		t.Errorf("environment: %d %q", code, errOut)
	}
	if got, code, errOut = ussdStarts(t, "simulate", "--release", "3"); code != exitUsage || !strings.Contains(errOut, "--app") || got.args != nil {
		t.Errorf("no app: %d %q", code, errOut)
	}
}

// Verifies: CLI-009, CLI-011.
// The two programs as they are installed: plux finds the other one beside it,
// connects it to the terminal and hides the token it holds, and says what is
// missing when it is alone.
func TestUssdProgramInstalled_CLI_009(t *testing.T) {
	t.Parallel()
	dir := t.TempDir()
	build := func(out, pkg string) {
		if msg, err := exec.CommandContext(t.Context(), "go", "build", "-o", filepath.Join(dir, out), pkg).CombinedOutput(); err != nil { //nolint:gosec // fixed arguments
			t.Fatalf("%v: %s", err, msg)
		}
	}
	plux := func(stdin string, args ...string) (string, error) {
		c := exec.CommandContext(t.Context(), filepath.Join(dir, "plux"), args...) //nolint:gosec // the program built above
		c.Stdin = strings.NewReader(stdin)
		c.Env = []string{"PATH=" + filepath.Join(dir, "none"), "HOME=" + dir}
		out, err := c.CombinedOutput()
		return string(out), err
	}
	build("plux", ".")
	if out, err := plux("", "ussd", "adapters", "test", "--profile", "simulator"); err == nil || !strings.Contains(out, "plux-ussd is missing") {
		t.Errorf("alone: %v %q", err, out)
	}
	build("plux-ussd", "../plux-ussd")
	if out, err := plux("", "ussd", "adapters", "test", "--profile", "simulator"); err != nil || !strings.Contains(out, "PASS\tsession") {
		t.Errorf("contract: %v %q", err, out)
	}
	bank := filepath.Join("..", "..", "internal", "ussd", "simulator", "testdata", "bank")
	out, err := plux("1\n1\n250\nS3CRETWORD\n4711\n00\n4\n", "ussd", "simulate", "-C", bank, "--locale", "en", "--dial", "*847#")
	if err != nil || !strings.Contains(out, "It was sent") || strings.Contains(out, "4711") {
		t.Errorf("simulate: %v %q", err, out)
	}
}

// agplLinked are the packages of server code that plux links although it is
// under Apache-2.0, each with what is to happen to it.
var agplLinked = map[string]string{
	"edition/licensefile": "plux license inspect reads licence files with it since P9; the maintainer decides (D-25)",
}

// plux is under Apache-2.0, so it links no package of the server, which is
// under the AGPL (ADR-0022).
func TestLinksNoServerCode(t *testing.T) {
	t.Parallel()
	const module = "github.com/nightCode42/plux3/backend/"
	list, err := exec.CommandContext(t.Context(), "go", "list", "-deps", "-f", `{{$p := .}}{{range .GoFiles}}{{$p.ImportPath}} {{$p.Dir}}/{{.}}{{"\n"}}{{end}}`, ".").Output()
	if err != nil {
		t.Fatal(err)
	}
	read, found := 0, map[string]bool{}
	for line := range strings.Lines(string(list)) {
		pkg, file, _ := strings.Cut(strings.TrimSpace(line), " ")
		pkg, ours := strings.CutPrefix(pkg, module)
		if !ours {
			continue
		}
		b, err := os.ReadFile(file) //nolint:gosec // G304: a file of this module
		if err != nil {
			t.Fatal(err)
		}
		read++
		head, _, _ := strings.Cut(string(b), "\npackage ")
		if strings.Contains(head, "AGPL") || strings.HasPrefix(pkg, "internal/storage") {
			found[pkg] = true
		}
	}
	if read < 100 {
		t.Fatalf("only %d files were read", read)
	}
	for pkg := range found {
		if agplLinked[pkg] == "" {
			t.Errorf("plux links %s, which is under the AGPL: move what needs it to plux-ussd", pkg)
		}
	}
	for pkg := range agplLinked {
		if !found[pkg] {
			t.Errorf("plux no longer links %s: take it off the list", pkg)
		}
	}
}
