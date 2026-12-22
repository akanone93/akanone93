// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"context"
	"encoding/json"
	"errors"
	"io"
	"io/fs"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"slices"
	"sort"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"connectrpc.com/connect"
	"google.golang.org/protobuf/types/known/timestamppb"

	"github.com/nightCode42/plux3/backend/internal/builder"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// fakeFunctions is FunctionAdminService with scripted builds.
type fakeFunctions struct {
	pluxv1connect.UnimplementedFunctionAdminServiceHandler
	mu sync.Mutex
	// builds are the states GetBuild answers in turn; the last repeats.
	builds    []*pluxv1.Build
	polls     int
	deployErr error
	uploaded  []byte
	upload    *pluxv1.UploadSourceRequest
	// asked are the checksums ListMissingCrates was asked about; crates the
	// archives UploadCrate received, by checksum.
	asked   []string
	crates  map[string][]byte
	deploy  *pluxv1.DeployRequest
	alias   *pluxv1.SetAliasRequest
	promote *pluxv1.PromoteFunctionRequest
	logs    []*pluxv1.FunctionLogLine
	logReqs []*pluxv1.ListLogsRequest
}

func (f *fakeFunctions) UploadSource(_ context.Context, s *connect.ClientStream[pluxv1.UploadSourceRequest]) (*connect.Response[pluxv1.UploadSourceResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	for s.Receive() {
		m := s.Msg()
		if f.upload == nil {
			f.upload = m
			continue
		}
		f.uploaded = append(f.uploaded, m.GetChunk()...)
	}
	return connect.NewResponse(&pluxv1.UploadSourceResponse{SourceId: "src-1"}), s.Err()
}

// ListMissingCrates answers that every crate not yet received is missing.
func (f *fakeFunctions) ListMissingCrates(_ context.Context, r *connect.Request[pluxv1.ListMissingCratesRequest]) (*connect.Response[pluxv1.ListMissingCratesResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.asked = append(f.asked, r.Msg.GetChecksums()...)
	var missing []string
	for _, c := range r.Msg.GetChecksums() {
		if _, ok := f.crates[c]; !ok {
			missing = append(missing, c)
		}
	}
	return connect.NewResponse(&pluxv1.ListMissingCratesResponse{Missing: missing}), nil
}

// UploadCrate keeps the archive under the checksum it was sent as.
func (f *fakeFunctions) UploadCrate(_ context.Context, s *connect.ClientStream[pluxv1.UploadCrateRequest]) (*connect.Response[pluxv1.UploadCrateResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	var sum string
	var data []byte
	for s.Receive() {
		if sum == "" {
			sum = s.Msg().GetSha256()
			continue
		}
		data = append(data, s.Msg().GetChunk()...)
	}
	if f.crates == nil {
		f.crates = map[string][]byte{}
	}
	f.crates[sum] = data
	return connect.NewResponse(&pluxv1.UploadCrateResponse{Sha256: sum, Stored: true}), s.Err()
}

func (*fakeFunctions) Build(context.Context, *connect.Request[pluxv1.BuildRequest]) (*connect.Response[pluxv1.BuildResponse], error) {
	return connect.NewResponse(&pluxv1.BuildResponse{Build: &pluxv1.Build{Id: "b-1", State: pluxv1.BuildState_BUILD_STATE_QUEUED}}), nil
}

func (f *fakeFunctions) GetBuild(context.Context, *connect.Request[pluxv1.GetBuildRequest]) (*connect.Response[pluxv1.GetBuildResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	i := min(f.polls, len(f.builds)-1)
	f.polls++
	return connect.NewResponse(&pluxv1.GetBuildResponse{Build: f.builds[i]}), nil
}

func (f *fakeFunctions) Deploy(_ context.Context, r *connect.Request[pluxv1.DeployRequest]) (*connect.Response[pluxv1.DeployResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.deploy = r.Msg
	if f.deployErr != nil {
		return nil, f.deployErr
	}
	return connect.NewResponse(&pluxv1.DeployResponse{Version: &pluxv1.FunctionVersion{Name: "bank.fee", Version: 4, Placement: "server", ModuleSha256: strings.Repeat("ab", 32)}}), nil
}

func (f *fakeFunctions) PromoteFunction(_ context.Context, r *connect.Request[pluxv1.PromoteFunctionRequest]) (*connect.Response[pluxv1.PromoteFunctionResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.promote = r.Msg
	if f.deployErr != nil {
		return nil, f.deployErr
	}
	return connect.NewResponse(&pluxv1.PromoteFunctionResponse{Version: &pluxv1.FunctionVersion{Name: r.Msg.GetName(), Version: r.Msg.GetVersion(), Placement: "server", ModuleSha256: strings.Repeat("ab", 32)}}), nil
}

func (f *fakeFunctions) SetAlias(_ context.Context, r *connect.Request[pluxv1.SetAliasRequest]) (*connect.Response[pluxv1.SetAliasResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.alias = r.Msg
	return connect.NewResponse(&pluxv1.SetAliasResponse{Aliases: []*pluxv1.Alias{{Name: "prod", Version: r.Msg.GetAlias().GetVersion()}}}), nil
}

func (*fakeFunctions) ListVersions(_ context.Context, r *connect.Request[pluxv1.ListVersionsRequest]) (*connect.Response[pluxv1.ListVersionsResponse], error) {
	at := timestamppb.New(time.Date(2026, 10, 14, 8, 0, 0, 0, time.UTC))
	if r.Msg.GetPage().GetPageToken() == "" {
		return connect.NewResponse(&pluxv1.ListVersionsResponse{
			Versions: []*pluxv1.FunctionVersion{{
				Version: 2, Placement: "server", ModuleSha256: strings.Repeat("cd", 32), TestsPassed: true, CreatedAt: at,
				Assurance: "hardware", SourceId: "src-2", Capabilities: &pluxv1.FunctionCapabilities{Http: []string{"api.example.com"}, Kv: true, Secrets: []string{"key"}},
			}},
			Page: &pluxv1.PageResult{NextPageToken: "more"},
		}), nil
	}
	return connect.NewResponse(&pluxv1.ListVersionsResponse{
		Versions: []*pluxv1.FunctionVersion{{Version: 1, Placement: "server", ModuleSha256: strings.Repeat("ef", 32), TestsPassed: true, CreatedAt: at}},
	}), nil
}

func (*fakeFunctions) GetFunction(context.Context, *connect.Request[pluxv1.GetFunctionRequest]) (*connect.Response[pluxv1.GetFunctionResponse], error) {
	return connect.NewResponse(&pluxv1.GetFunctionResponse{Aliases: []*pluxv1.Alias{{Name: "stable", Version: 2}, {Name: "prod", Version: 2}}}), nil
}

func (f *fakeFunctions) ListLogs(_ context.Context, r *connect.Request[pluxv1.ListLogsRequest]) (*connect.Response[pluxv1.ListLogsResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.logReqs = append(f.logReqs, r.Msg)
	return connect.NewResponse(&pluxv1.ListLogsResponse{Lines: f.logs}), nil // newest first
}

func logLine(at time.Time, version uint32, level, msg string) *pluxv1.FunctionLogLine {
	return &pluxv1.FunctionLogLine{Time: timestamppb.New(at), Version: version, Level: level, Message: msg}
}

// fnRig runs plux fn commands against a fake server.
type fnRig struct {
	t        *testing.T
	f        *fakeFunctions
	srv      *httptest.Server
	project  string
	out, err bytes.Buffer
	ctx      context.Context
}

func newFnRig(t *testing.T) *fnRig {
	t.Helper()
	t.Setenv(tokenEnv, "plux_pat_fn")
	t.Setenv(serverEnv, "")
	t.Setenv(orgEnv, "")
	r := &fnRig{t: t, f: &fakeFunctions{}, project: t.TempDir(), ctx: context.Background()}
	mux := http.NewServeMux()
	mux.Handle(pluxv1connect.NewAppServiceHandler(fakeAppEnvs{}))
	mux.Handle(pluxv1connect.NewFunctionAdminServiceHandler(r.f))
	r.srv = httptest.NewServer(mux)
	t.Cleanup(r.srv.Close)
	return r
}

// run runs plux fn with the server and app flags added.
func (r *fnRig) run(args ...string) int {
	r.t.Helper()
	r.out.Reset()
	r.err.Reset()
	e := env{
		stdout: &r.out, stderr: &r.err, stdin: strings.NewReader(""), creds: credentials{dir: r.t.TempDir()}, httpClient: r.srv.Client(),
		pollInterval: time.Millisecond, ctx: r.ctx, fetch: noFetch, cargoHome: r.cargoHome(),
	}
	full := append([]string{args[0]}, "--server", r.srv.URL, "--app", "a1", "-C", r.project)
	return e.fn(append(full, args[1:]...))
}

// noFetch stands in for `cargo fetch`: the crate's lock file and Cargo's
// cache are already in place, and tests must not reach the network.
func noFetch(context.Context, string) error { return nil }

// depCrate is the published archive of the one dependency of the fixture
// crate: dep-1.0.0/Cargo.toml and src/lib.rs, packed the same way each time.
func depCrate(t *testing.T) []byte {
	t.Helper()
	var buf bytes.Buffer
	zw := gzip.NewWriter(&buf)
	tw := tar.NewWriter(zw)
	for _, f := range []struct{ name, body string }{
		{"dep-1.0.0/Cargo.toml", "[package]\nname = \"dep\"\nversion = \"1.0.0\"\n"},
		{"dep-1.0.0/src/lib.rs", "// dep\n"},
	} {
		if err := tw.WriteHeader(&tar.Header{Name: f.name, Mode: 0o644, Size: int64(len(f.body)), Typeflag: tar.TypeReg}); err != nil {
			t.Fatal(err)
		}
		if _, err := tw.Write([]byte(f.body)); err != nil {
			t.Fatal(err)
		}
	}
	if err := tw.Close(); err != nil {
		t.Fatal(err)
	}
	if err := zw.Close(); err != nil {
		t.Fatal(err)
	}
	return buf.Bytes()
}

// depLock is the fixture crate's lock file: the crate and its dependency.
func depLock(t *testing.T) string {
	t.Helper()
	return "version = 4\n\n[[package]]\nname = \"bank_fee\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"dep\"\nversion = \"1.0.0\"\n" +
		"source = \"registry+https://github.com/rust-lang/crates.io-index\"\nchecksum = \"" + builder.CrateSHA256(depCrate(t)) + "\"\n"
}

// cargoHome is a Cargo home whose cache holds the dependency's archive.
func (r *fnRig) cargoHome() string {
	r.t.Helper()
	home := filepath.Join(r.project, ".cargo-home")
	putFile2(r.t, filepath.Join(home, "registry", "cache", "index.crates.io-test", "dep-1.0.0.crate"), string(depCrate(r.t)))
	return home
}

// crate writes a minimal function crate, bank.fee.
func (r *fnRig) crate() {
	r.t.Helper()
	dir := crateDir(r.project, "bank.fee")
	for rel, content := range map[string]string{
		"Cargo.toml": "[package]\nname = \"bank_fee\"\n", "Cargo.lock": depLock(r.t), "src/lib.rs": "// code\n",
		"target/plux/module.wasm": "not part of the source", ".cargo/config.toml": "[patch.crates-io]\n",
		"function.json": `{"schemaVersion":"1.0.0","kind":"function","id":"01a137b5-6b91-728a-b602-f8bbfb8dee11","name":"bank.fee","placement":"server"}`,
	} {
		putFile2(r.t, filepath.Join(dir, filepath.FromSlash(rel)), content)
	}
}

func putFile2(t *testing.T, path, content string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o750); err != nil {
		t.Fatal(err)
	}
	putFile(t, path, content)
}

func succeeded(tests ...*pluxv1.FunctionTestResult) *pluxv1.Build {
	return &pluxv1.Build{Id: "b-1", State: pluxv1.BuildState_BUILD_STATE_SUCCEEDED, TestResults: tests}
}

// untar lists the files of a source archive.
func untar(t *testing.T, archive []byte) map[string]string {
	t.Helper()
	zr, err := gzip.NewReader(bytes.NewReader(archive))
	if err != nil {
		t.Fatal(err)
	}
	out := map[string]string{}
	tr := tar.NewReader(zr)
	for {
		h, err := tr.Next()
		if err == io.EOF {
			return out
		}
		if err != nil {
			t.Fatal(err)
		}
		data, _ := io.ReadAll(tr)
		out[h.Name] = string(data)
	}
}

// Verifies: FN-001, FN-008, FN-030.
// plux fn new writes a crate that depends on plux-fn = "0.1" through a
// .cargo patch, a typed handler for the placement, and a function.json that
// the function schema accepts with one stored test case.
func TestFnNew_FN_030(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	workspace := t.TempDir()
	sdk := filepath.Join(workspace, "plux-fn")
	const lock = "version = 4\n\n[[package]]\nname = \"serde\"\nversion = \"1.0.229\"\n"
	if err := os.Mkdir(sdk, 0o750); err != nil {
		t.Fatal(err)
	}
	putFile(t, filepath.Join(sdk, "Cargo.toml"), "[package]\nname = \"plux-fn\"\n")
	putFile(t, filepath.Join(workspace, "Cargo.lock"), lock)
	for _, placement := range []string{"server", "device"} {
		project := t.TempDir()
		var out, errOut bytes.Buffer
		e := env{stdout: &out, stderr: &errOut}
		if code := e.fn([]string{"new", "bank.transferFee", "--placement", placement, "--sdk", sdk, "-C", project}); code != exitOK {
			t.Fatalf("%s: %d %s", placement, code, errOut.String())
		}
		dir := crateDir(project, "bank.transferFee")
		if ignore, err := os.ReadFile(filepath.Join(project, "functions", ".gitignore")); err != nil || string(ignore) != "/.target\n" {
			t.Errorf("functions/.gitignore %q %v", ignore, err)
		}
		read := func(rel string) string {
			data, err := os.ReadFile(filepath.Join(dir, rel))
			if err != nil {
				t.Fatal(err)
			}
			return string(data)
		}
		if c := read("Cargo.toml"); !strings.Contains(c, `name = "bank_transfer_fee"`) || !strings.Contains(c, `plux-fn = "0.1"`) || !strings.Contains(c, "schemars") || !strings.Contains(c, "serde_json") {
			t.Errorf("Cargo.toml:\n%s", c)
		}
		if c := read(".cargo/config.toml"); !strings.Contains(c, "[patch.crates-io]") || !strings.Contains(c, sdk) || !strings.Contains(c, `target-dir = "../.target"`) || !strings.Contains(c, `debug = "line-tables-only"`) {
			t.Errorf("config.toml:\n%s", c)
		}
		// The new function starts from the versions the SDK is built with, which the
		// builder's allowlist lists; without a lock file Cargo takes the newest ones.
		if c := read("Cargo.lock"); c != lock {
			t.Errorf("Cargo.lock:\n%s", c)
		}
		if errOut.Len() > 0 {
			t.Errorf("standard error: %s", errOut.String())
		}
		want := map[string]string{"server": "ServerContext", "device": "DeviceContext"}[placement]
		if c := read("src/lib.rs"); !strings.Contains(c, "plux_fn::function!(handler);") || !strings.Contains(c, "_ctx: &"+want) || strings.Contains(c, "{{") {
			t.Errorf("lib.rs:\n%s", c)
		}
		files, err := collectSource(dir)
		if err != nil {
			t.Fatal(err)
		}
		decl, diags, err := readDeclaration(files, "bank.transferFee", limits.Defaults())
		if err != nil || decl == nil {
			t.Fatalf("function.json is not valid: %v %v", err, diags)
		}
		if string(decl.Function.Placement) != placement || len(decl.Function.Tests) != 1 || decl.Function.ID == "" {
			t.Errorf("declaration: %+v", decl.Function)
		}
	}
	bare := t.TempDir()
	putFile(t, filepath.Join(bare, "Cargo.toml"), "[package]\nname = \"plux-fn\"\n")
	var note bytes.Buffer
	if code := (env{stdout: io.Discard, stderr: &note}).fn([]string{"new", "bank.fee", "--sdk", bare, "-C", t.TempDir()}); code != exitOK || !strings.Contains(note.String(), "Cargo.lock") {
		t.Errorf("an SDK without a lock file: %d %q", code, note.String())
	}
	e := env{stdout: io.Discard, stderr: io.Discard}
	if code := e.fn([]string{"new", "Bad_Name", "--sdk", sdk}); code != exitUsage {
		t.Errorf("a bad name: %d", code)
	}
	if code := e.fn([]string{"new", "bank.fee", "--placement", "cloud", "--sdk", sdk}); code != exitUsage {
		t.Errorf("a bad placement: %d", code)
	}
}

// Verifies: FN-006, FN-016, FN-031.
// plux fn deploy packs the crate, lock file and function document, sends the
// dependency archives the server lacks (and only those), uploads the source
// in chunks, polls the build with backoff, prints the test results and
// deploys the version with the alias.
func TestFnDeploy_FN_006(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	r := newFnRig(t)
	r.crate()
	r.f.builds = []*pluxv1.Build{
		{Id: "b-1", State: pluxv1.BuildState_BUILD_STATE_QUEUED},
		{Id: "b-1", State: pluxv1.BuildState_BUILD_STATE_RUNNING},
		succeeded(&pluxv1.FunctionTestResult{Name: "adds", Passed: true}),
	}
	if code := r.run("deploy", "bank.fee", "--env", "development", "--alias", "stable"); code != exitOK {
		t.Fatalf("deploy: %d %s", code, r.err.String())
	}
	if r.out.String() != "deployed bank.fee version 4 (server, module abababababab), alias stable\n" {
		t.Errorf("stdout %q", r.out.String())
	}
	for _, want := range []string{"build b-1: queued", "build b-1: running", "build b-1: succeeded", "test adds: pass"} {
		if !strings.Contains(r.err.String(), want) {
			t.Errorf("stderr lacks %q:\n%s", want, r.err.String())
		}
	}
	up := r.f.upload
	if up.GetAppId() != "a1" || up.GetEnvironmentId() != "e-dev" || up.GetName() != "bank.fee" || len(up.GetChunk()) != 0 {
		t.Errorf("first message %v", up)
	}
	files := untar(t, r.f.uploaded)
	var names []string
	for n := range files {
		names = append(names, n)
	}
	sort.Strings(names)
	if strings.Join(names, ",") != "Cargo.lock,Cargo.toml,function.json,src/lib.rs" {
		t.Errorf("archive holds %v", names)
	}
	dep := builder.CrateSHA256(depCrate(t))
	if len(r.f.asked) != 1 || r.f.asked[0] != dep || !bytes.Equal(r.f.crates[dep], depCrate(t)) {
		t.Errorf("crates asked about %v, sent %d", r.f.asked, len(r.f.crates))
	}
	if r.f.deploy.GetBuildId() != "b-1" || r.f.deploy.GetAlias() != "stable" {
		t.Errorf("deploy %v", r.f.deploy)
	}
	if r.f.polls != 3 {
		t.Errorf("polled %d times", r.f.polls)
	}
	r.f.polls, r.f.builds = 0, []*pluxv1.Build{succeeded()}
	if code := r.run("deploy", "bank.fee", "--json"); code != exitOK || !strings.Contains(r.out.String(), `"version": 4`) {
		t.Errorf("--json: %d %s", code, r.out.String())
	}
	if !strings.Contains(r.err.String(), "1 already on the server, 0 sent") {
		t.Errorf("a crate the server holds was sent again:\n%s", r.err.String())
	}
}

// Verifies: FN-031.
// A build whose tests fail, or that fails, deploys nothing and exits 1 with
// the findings.
func TestFnDeployRefusals_FN_031(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	r := newFnRig(t)
	r.crate()
	r.f.builds = []*pluxv1.Build{succeeded(&pluxv1.FunctionTestResult{Name: "adds", Passed: true}, &pluxv1.FunctionTestResult{Name: "subtracts", Message: "expected 1; got 2"})}
	if code := r.run("deploy", "bank.fee"); code != exitFailed || r.f.deploy != nil {
		t.Errorf("failed tests: %d, deployed %v", code, r.f.deploy)
	}
	if !strings.Contains(r.err.String(), "test subtracts: FAIL (expected 1; got 2)") || !strings.Contains(r.err.String(), "nothing was deployed") {
		t.Errorf("stderr:\n%s", r.err.String())
	}

	r.f.polls = 0
	r.f.builds = []*pluxv1.Build{{Id: "b-1", State: pluxv1.BuildState_BUILD_STATE_FAILED, Diagnostics: []*pluxv1.Diagnostic{{
		Code: "PLX-7200", Severity: pluxv1.Severity_SEVERITY_ERROR, Message: "error[E0425]: cannot find value", Location: &pluxv1.Location{File: "src/lib.rs"},
	}}}}
	if code := r.run("deploy", "bank.fee"); code != exitFailed || r.f.deploy != nil {
		t.Errorf("failed build: %d, deployed %v", code, r.f.deploy)
	}
	if !strings.Contains(r.err.String(), "src/lib.rs: error PLX-7200: error[E0425]: cannot find value") {
		t.Errorf("stderr:\n%s", r.err.String())
	}

	r.f.builds = []*pluxv1.Build{succeeded()}
	r.f.upload, r.f.uploaded, r.f.polls = nil, nil, 0
	r.f.deployErr = connect.NewError(connect.CodePermissionDenied, errString("PLX-8030: function.deploy.production requires a second factor in this session"))
	if code := r.run("deploy", "bank.fee", "--env", "production"); code != exitFailed || !strings.Contains(r.err.String(), "step-up required") {
		t.Errorf("production: %d\n%s", code, r.err.String())
	}
	if r.f.upload.GetEnvironmentId() != "e-prod" {
		t.Errorf("environment %s", r.f.upload.GetEnvironmentId())
	}
	if code := r.run("deploy", "NotAName"); code != exitUsage {
		t.Errorf("a bad name: %d", code)
	}
}

type errString string

func (e errString) Error() string { return string(e) }

// Verifies: FN-006, FN-007.
// plux fn promote names the version as name@version, resolves both
// environment keys, passes the alias, and reports the copy.
func TestFnPromote_FN_006(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	r := newFnRig(t)
	if code := r.run("promote", "bank.fee@2", "--from", "development", "--to", "production", "--alias", "stable"); code != exitOK {
		t.Fatalf("promote: %d %s", code, r.err.String())
	}
	if r.out.String() != "promoted bank.fee version 2 from development to production (server, module abababababab), alias stable\n" {
		t.Errorf("output %q", r.out.String())
	}
	if m := r.f.promote; m.GetAppId() != "a1" || m.GetName() != "bank.fee" || m.GetVersion() != 2 || m.GetFromEnvironmentId() != "e-dev" || m.GetToEnvironmentId() != "e-prod" || m.GetAlias() != "stable" {
		t.Errorf("request %v", m)
	}
	if code := r.run("promote", "bank.fee@2", "--from", "development", "--to", "production", "--json"); code != exitOK || !strings.Contains(r.out.String(), `"version": 2`) {
		t.Errorf("promote --json: %d %s", code, r.out.String())
	}
	for _, bad := range [][]string{
		{"promote", "bank.fee", "--from", "development", "--to", "production"},
		{"promote", "bank.fee@zero", "--from", "development", "--to", "production"},
		{"promote", "bank.fee@0", "--from", "development", "--to", "production"},
		{"promote", "bank.fee@2", "--to", "production"},
		{"promote", "bank.fee@2", "--from", "development"},
		{"promote"},
	} {
		if code := r.run(bad...); code != exitUsage {
			t.Errorf("%v: %d, want usage", bad, code)
		}
	}
}

// Verifies: FN-006.
func TestFnAliasAndVersions_FN_006(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	r := newFnRig(t)
	if code := r.run("alias", "bank.fee", "prod", "2"); code != exitOK || r.out.String() != "prod -> 2\n" {
		t.Fatalf("alias: %d %s %s", code, r.out.String(), r.err.String())
	}
	if a := r.f.alias; a.GetName() != "bank.fee" || a.GetAlias().GetName() != "prod" || a.GetAlias().GetVersion() != 2 || a.GetEnvironmentId() != "e-dev" {
		t.Errorf("request %v", a)
	}
	if code := r.run("alias", "bank.fee", "prod", "zero"); code != exitUsage {
		t.Errorf("a bad version: %d", code)
	}
	if code := r.run("alias", "bank.fee", "prod"); code != exitUsage {
		t.Errorf("missing argument: %d", code)
	}
	want := `VERSION  PLACEMENT  MODULE        TESTS   ASSURANCE  CAPABILITIES         ALIASES      CREATED
2        server     cdcdcdcdcdcd  passed  hardware   http:1,kv,secrets:1  prod,stable  2026-10-14T08:00:00Z
1        server     efefefefefef  passed  default    none                              2026-10-14T08:00:00Z
`
	if code := r.run("versions", "bank.fee"); code != exitOK || r.out.String() != want {
		t.Errorf("versions: %d\n%s", code, r.out.String())
	}
	if code := r.run("versions", "bank.fee", "--json"); code != exitOK || !strings.Contains(r.out.String(), `"versions"`) || !strings.Contains(r.out.String(), `"source_id": "src-2"`) {
		t.Errorf("versions --json: %d %s", code, r.out.String())
	}
}

// Verifies: FN-032.
// plux fn logs prints the lines oldest first, passes the version and the
// time filter, and with --follow prints only new lines until interrupted.
func TestFnLogs_FN_032(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	r := newFnRig(t)
	base := time.Date(2026, 10, 14, 9, 0, 0, 0, time.UTC)
	r.f.logs = []*pluxv1.FunctionLogLine{logLine(base.Add(2*time.Second), 2, "error", "boom"), logLine(base, 2, "info", "started")}
	if code := r.run("logs", "bank.fee", "--version", "2", "--since", "15m"); code != exitOK {
		t.Fatalf("logs: %d %s", code, r.err.String())
	}
	want := "2026-10-14T09:00:00Z v2 INFO  started\n2026-10-14T09:00:02Z v2 ERROR boom\n"
	if r.out.String() != want {
		t.Errorf("stdout:\n%s", r.out.String())
	}
	req := r.f.logReqs[0]
	if req.GetVersion() != 2 || req.GetName() != "bank.fee" || req.GetSince() == nil || time.Since(req.GetSince().AsTime()) < 14*time.Minute || time.Since(req.GetSince().AsTime()) > 16*time.Minute {
		t.Errorf("request %v", req)
	}
	if code := r.run("logs", "bank.fee", "--since", "yesterday"); code != exitUsage {
		t.Errorf("a bad --since: %d", code)
	}

	ctx, cancel := context.WithCancel(context.Background())
	r.ctx = ctx
	r.f.mu.Lock()
	r.f.logReqs = nil
	r.f.mu.Unlock()
	done := make(chan int)
	var outBuf bytes.Buffer
	go func() {
		e := env{stdout: &outBuf, stderr: io.Discard, creds: credentials{dir: t.TempDir()}, httpClient: r.srv.Client(), pollInterval: time.Millisecond, ctx: ctx}
		done <- e.fn([]string{"logs", "bank.fee", "--follow", "--server", r.srv.URL, "--app", "a1"})
	}()
	deadline := time.After(5 * time.Second)
	for {
		r.f.mu.Lock()
		n := len(r.f.logReqs)
		r.f.mu.Unlock()
		if n >= 3 {
			break
		}
		select {
		case <-deadline:
			t.Fatal("follow did not poll")
		case <-time.After(time.Millisecond):
		}
	}
	cancel()
	if code := <-done; code != exitOK {
		t.Errorf("follow: %d", code)
	}
	if outBuf.String() != want {
		t.Errorf("follow printed every line once, got:\n%s", outBuf.String())
	}
}

// Verifies: FN-019.
func TestPackArchiveIsDeterministic_FN_019(t *testing.T) {
	t.Parallel()
	r := &fnRig{t: t, project: t.TempDir()}
	r.crate()
	dir := crateDir(r.project, "bank.fee")
	files, err := collectSource(dir)
	if err != nil {
		t.Fatal(err)
	}
	a, _ := packArchive(files)
	time.Sleep(10 * time.Millisecond)
	b, _ := packArchive(files)
	if !bytes.Equal(a, b) {
		t.Error("the same source packed to different archives")
	}
	if err := os.Symlink("/etc/passwd", filepath.Join(dir, "src", "link.rs")); err != nil {
		t.Skip("no symlinks")
	}
	if _, err := collectSource(dir); err == nil {
		t.Error("a symlink in src was accepted")
	}
}

// Verifies: FN-030.
// The same module answers the same cases on the compiling engine and on the
// interpreter that stands in for the device engine; a case that differs fails.
func TestInterpreterEngine_FN_030(t *testing.T) {
	t.Parallel()
	_ = json.Marshal
	outcomes := []caseOutcome{{Name: "a", Wasm: true}, {Name: "b", Wasm: true, Interpreter: boolPtr(false), Message: "interpreter: differs"}}
	table := caseTable(outcomes, true)
	if !strings.Contains(table, "CASE  WASM  INTERPRETER") || !strings.Contains(table, "b     pass  FAIL") || !strings.Contains(table, "b: interpreter: differs") {
		t.Errorf("table:\n%s", table)
	}
}

func boolPtr(b bool) *bool { return &b }

// Verifies: FN-030.
// plux fn new, build, test and invoke with the real toolchain: a scaffolded
// function builds, its stored case passes natively, on the compiling engine
// and, for a device function, on the interpreter, and it runs locally.
func TestFnEndToEnd_FN_030(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	if os.Getenv("PLUX_RUST_E2E") != "1" {
		t.Skip("set PLUX_RUST_E2E=1 to build with the real Rust toolchain and Binaryen")
	}
	sdk, err := filepath.Abs("../../../sdk/fn/plux-fn")
	if err != nil {
		t.Fatal(err)
	}
	for _, placement := range []string{"server", "device"} {
		t.Run(placement, func(t *testing.T) {
			project := t.TempDir()
			started := time.Now()
			run := func(args ...string) (int, string, string) {
				var out, errOut bytes.Buffer
				e := env{stdout: &out, stderr: &errOut, stdin: strings.NewReader("")}
				return e.fn(append(args, "-C", project)), out.String(), errOut.String()
			}
			const name = "demo.greet"
			if code, _, errOut := run("new", name, "--placement", placement, "--sdk", sdk); code != exitOK {
				t.Fatalf("new: %d %s", code, errOut)
			}
			if code, out, errOut := run("test", name, "--sdk", sdk); code != exitOK {
				t.Fatalf("test: %d\n%s\n%s", code, out, errOut)
			} else if !strings.Contains(out, "greets by name") || (placement == "device") != strings.Contains(out, "INTERPRETER") {
				t.Errorf("table:\n%s", out)
			}
			code, out, errOut := run("invoke", name, "--input", `{"name":"Grace"}`)
			if code != exitOK || strings.TrimSpace(out) != `{"greeting":"Hello, Grace!"}` {
				t.Errorf("invoke: %d %q %s", code, out, errOut)
			}
			if code, _, errOut := run("invoke", name, "--input", `{"name":""}`); code != exitFailed || !strings.Contains(errOut, "NAME_EMPTY") {
				t.Errorf("invoke business error: %d %s", code, errOut)
			}
			for _, f := range []string{moduleName, "input.schema.json", "output.schema.json", "provenance.json"} {
				if _, err := os.Stat(filepath.Join(crateDir(project, name), outputDir, f)); err != nil {
					t.Error(err)
				}
			}
			t.Logf("%s: new, test and invoke took %s", placement, time.Since(started).Round(time.Second))
		})
	}
}

// Verifies: FN-003.
// The dependencies are read as their published archives from Cargo's cache,
// by the checksum Cargo.lock records, so no function keeps a copy of them and
// nothing vendored is ever packed. A vendor/ directory an earlier plux fn
// wrote into the crate is removed; any other vendor/ is left alone.
func TestCrateSourceReadsCargosCache_FN_003(t *testing.T) {
	t.Parallel()
	r := &fnRig{t: t, project: t.TempDir()}
	r.crate()
	dir := crateDir(r.project, "bank.fee")
	putFile2(t, filepath.Join(dir, "vendor", "old", "Cargo.toml"), "stale")
	putFile2(t, filepath.Join(dir, "vendor", "old", ".cargo-checksum.json"), "{}")
	var errBuf bytes.Buffer
	e := env{stderr: &errBuf, fetch: noFetch, cargoHome: r.cargoHome()}
	files, crates, err := e.crateSource(context.Background(), dir, "")
	if err != nil {
		t.Fatal(err)
	}
	if len(crates) != 1 || !bytes.Equal(crates[0], depCrate(t)) {
		t.Errorf("crates = %d archives", len(crates))
	}
	for name := range files {
		if strings.HasPrefix(name, "vendor/") {
			t.Errorf("the source holds %s", name)
		}
	}
	if _, err := os.Stat(filepath.Join(dir, "vendor")); !errors.Is(err, fs.ErrNotExist) {
		t.Errorf("the old vendor/ written by cargo vendor was kept: %v", err)
	}
	if !strings.Contains(errBuf.String(), "removed") {
		t.Errorf("the removal was not reported: %q", errBuf.String())
	}
	putFile2(t, filepath.Join(dir, "vendor", "README.md"), "mine")
	if _, _, err := e.crateSource(context.Background(), dir, ""); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(filepath.Join(dir, "vendor", "README.md")); err != nil {
		t.Errorf("a vendor/ not written by cargo vendor was removed: %v", err)
	}
	e.cargoHome = t.TempDir()
	if _, _, err := e.crateSource(context.Background(), dir, ""); err == nil || !strings.Contains(err.Error(), "cargo fetch") {
		t.Errorf("a crate missing from Cargo's cache: %v", err)
	}
}

// Verifies: FN-030.
// The native tests of every function of a project build in one shared
// directory, which functions/.gitignore names exactly once; a
// CARGO_TARGET_DIR the developer set is kept.
func TestCargoTargetIsShared_FN_030(t *testing.T) { //nolint:paralleltest // t.Setenv
	project := t.TempDir()
	t.Setenv("CARGO_TARGET_DIR", "")
	for range 2 {
		extra, err := cargoTargetEnv(project)
		if err != nil {
			t.Fatal(err)
		}
		want, _ := filepath.Abs(filepath.Join(project, "functions", ".target"))
		if len(extra) != 1 || extra[0] != "CARGO_TARGET_DIR="+want {
			t.Errorf("env %v; want the shared directory %s", extra, want)
		}
	}
	ignore, err := os.ReadFile(filepath.Join(project, "functions", ".gitignore"))
	if err != nil || string(ignore) != "/.target\n" {
		t.Errorf("functions/.gitignore %q %v", ignore, err)
	}

	putFile2(t, filepath.Join(project, "functions", ".gitignore"), "*.log")
	if err := ignoreSharedTarget(project); err != nil {
		t.Fatal(err)
	}
	if ignore, _ := os.ReadFile(filepath.Join(project, "functions", ".gitignore")); string(ignore) != "*.log\n/.target\n" {
		t.Errorf("appended %q", ignore)
	}

	t.Setenv("CARGO_TARGET_DIR", "/elsewhere")
	if extra, err := cargoTargetEnv(project); err != nil || extra != nil {
		t.Errorf("overrode the developer's CARGO_TARGET_DIR: %v %v", extra, err)
	}
}

// Verifies: FN-003.
// A function builds wherever its project is checked out: Cargo is told on its
// command line to resolve plux-fn to the pinned SDK, because the
// .cargo/config.toml of plux fn new names one machine's path and is not
// committed. Without an SDK on the machine a crate's own config is used; a
// crate with neither gets the error that names --sdk, not Cargo's.
func TestCargoResolvesTheSDKWithoutTheCratesConfig_FN_003(t *testing.T) {
	sdk := t.TempDir()
	putFile2(t, filepath.Join(sdk, "Cargo.toml"), "[package]\nname = \"plux-fn\"\n")
	crate := t.TempDir()
	t.Setenv(sdkEnv, "")
	got, err := cargoArgs(crate, sdk, "fetch", "--quiet")
	want := []string{"--config", "patch.crates-io.plux-fn.path=" + strconv.Quote(sdk), "fetch", "--quiet"}
	if err != nil || !slices.Equal(got, want) {
		t.Errorf("with an SDK: %q, %v; want %q", got, err, want)
	}
	t.Setenv(sdkEnv, sdk)
	if got, err := cargoArgs(crate, "", "test"); err != nil || got[0] != "--config" {
		t.Errorf("with $%s: %q, %v", sdkEnv, got, err)
	}
	t.Setenv(sdkEnv, "")
	if _, err := cargoArgs(crate, "", "fetch"); err == nil || !strings.Contains(err.Error(), "--sdk") {
		t.Errorf("no SDK and no crate config: %v", err)
	}
	putFile2(t, filepath.Join(crate, ".cargo", "config.toml"), "[patch.crates-io]\n")
	if got, err := cargoArgs(crate, "", "fetch"); err != nil || !slices.Equal(got, []string{"fetch"}) {
		t.Errorf("the crate's own config: %q, %v", got, err)
	}
}
