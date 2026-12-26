// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"encoding/hex"
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"os"
	"path"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"connectrpc.com/connect"
	"github.com/zalando/go-keyring"
	"google.golang.org/protobuf/proto"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

// fake is a Plux Server with just enough behaviour for the CLI.
type fake struct {
	pluxv1connect.UnimplementedIdentityServiceHandler
	pluxv1connect.UnimplementedAppServiceHandler
	pluxv1connect.UnimplementedPluginServiceHandler
	pluxv1connect.UnimplementedDocumentServiceHandler
	pluxv1connect.UnimplementedPublishServiceHandler
	pluxv1connect.UnimplementedReleaseServiceHandler
	pluxv1connect.UnimplementedManifestServiceHandler

	mu      sync.Mutex
	token   string
	polls   int
	drafts  map[string][]byte
	bundle  []byte
	hash    string
	fail    bool
	promote []string
	// refuseRelease answers CreateRelease with diagnostics and no release.
	refuseRelease bool
	// released lists the drafts whose lock the CLI gave up, by plugin ID
	// ("" for the app's draft) and session.
	released []string
	// channels by environment ID and key; after a promotion the
	// worker "signs" its manifest once ListChannels has been asked lag
	// more times, and never while unsigned.
	channels map[string]*pluxv1.Channel
	lag      int
	unsigned bool
	// release and blobs, when set, are the release GetRelease returns and
	// its bundles by hash.
	release []*pluxv1.PluginVersion
	// confidential makes the served release a confidential one (SEC-053).
	confidential bool
	blobs        map[string][]byte
	// extraPlugins are plugins the app has beside loans; deletedPlugins the
	// IDs DeletePlugin moved to the trash.
	extraPlugins   []*pluxv1.Plugin
	deletedPlugins []string
}

// point moves a channel to a release, not yet signed.
func (f *fake) point(env, key string, seq int64) {
	f.mu.Lock()
	defer f.mu.Unlock()
	if key == "" {
		key = "production"
	}
	ch := f.channels[env+"/"+key]
	if ch == nil {
		ch = &pluxv1.Channel{EnvironmentId: env, Key: key}
		f.channels[env+"/"+key] = ch
	}
	ch.ReleaseSequence = seq
	f.lag = 2
}

func (f *fake) authorised(h http.Header) error {
	if h.Get("Authorization") != "Bearer "+f.token {
		return connect.NewError(connect.CodeUnauthenticated, nil)
	}
	return nil
}

func (*fake) StartDeviceAuthorization(context.Context, *connect.Request[pluxv1.StartDeviceAuthorizationRequest]) (*connect.Response[pluxv1.StartDeviceAuthorizationResponse], error) {
	return connect.NewResponse(&pluxv1.StartDeviceAuthorizationResponse{DeviceCode: "dc", UserCode: "ABCD-EFGH", VerificationUri: "https://studio/device", IntervalSeconds: 0}), nil
}

func (f *fake) PollDeviceAuthorization(_ context.Context, r *connect.Request[pluxv1.PollDeviceAuthorizationRequest]) (*connect.Response[pluxv1.PollDeviceAuthorizationResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.polls++
	if f.polls < 2 {
		return connect.NewResponse(&pluxv1.PollDeviceAuthorizationResponse{Status: "pending"}), nil
	}
	return connect.NewResponse(&pluxv1.PollDeviceAuthorizationResponse{Status: "approved", Secret: f.token}), nil
}

func (f *fake) GetCurrentUser(_ context.Context, r *connect.Request[pluxv1.GetCurrentUserRequest]) (*connect.Response[pluxv1.GetCurrentUserResponse], error) {
	if err := f.authorised(r.Header()); err != nil {
		return nil, err
	}
	return connect.NewResponse(&pluxv1.GetCurrentUserResponse{
		User:        &pluxv1.User{Id: "u1", DisplayName: "Ada", Email: "ada@example.com"},
		Memberships: []*pluxv1.Member{{OrganizationId: "o1", Role: "owner"}},
	}), nil
}

func (f *fake) ListApps(_ context.Context, r *connect.Request[pluxv1.ListAppsRequest]) (*connect.Response[pluxv1.ListAppsResponse], error) {
	if err := f.authorised(r.Header()); err != nil {
		return nil, err
	}
	return connect.NewResponse(&pluxv1.ListAppsResponse{Apps: []*pluxv1.App{{Id: "a1", Key: "demo", OrganizationId: "o1"}}}), nil
}

// GetApp takes an app's ID only, as the server does: a key is not a valid
// identifier (PLX-1005).
func (*fake) GetApp(_ context.Context, r *connect.Request[pluxv1.GetAppRequest]) (*connect.Response[pluxv1.GetAppResponse], error) {
	if r.Msg.GetId() != "a1" {
		return nil, connect.NewError(connect.CodeInvalidArgument, errors.New("PLX-1005: the app identifier is not valid"))
	}
	return connect.NewResponse(&pluxv1.GetAppResponse{App: &pluxv1.App{Id: r.Msg.GetId()}}), nil
}

func (*fake) ListEnvironments(context.Context, *connect.Request[pluxv1.ListEnvironmentsRequest]) (*connect.Response[pluxv1.ListEnvironmentsResponse], error) {
	return connect.NewResponse(&pluxv1.ListEnvironmentsResponse{Environments: []*pluxv1.Environment{{Id: "e-dev", Key: "development"}, {Id: "e-prod", Key: "production"}}}), nil
}

func (f *fake) ListChannels(_ context.Context, r *connect.Request[pluxv1.ListChannelsRequest]) (*connect.Response[pluxv1.ListChannelsResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.lag--
	out := &pluxv1.ListChannelsResponse{}
	for _, ch := range f.channels {
		if ch.GetEnvironmentId() != r.Msg.GetEnvironmentId() {
			continue
		}
		if f.lag < 0 && !f.unsigned {
			ch.SignedReleaseSequence = ch.GetReleaseSequence()
		}
		out.Channels = append(out.Channels, proto.CloneOf(ch))
	}
	return connect.NewResponse(out), nil
}

func (f *fake) ListPlugins(context.Context, *connect.Request[pluxv1.ListPluginsRequest]) (*connect.Response[pluxv1.ListPluginsResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	plugins := []*pluxv1.Plugin{{Id: "p1", Key: "loans"}}
	for _, p := range f.extraPlugins {
		if !slices.Contains(f.deletedPlugins, p.GetId()) {
			plugins = append(plugins, proto.CloneOf(p))
		}
	}
	return connect.NewResponse(&pluxv1.ListPluginsResponse{Plugins: plugins}), nil
}

func (f *fake) DeletePlugin(_ context.Context, req *connect.Request[pluxv1.DeletePluginRequest]) (*connect.Response[pluxv1.DeletePluginResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.deletedPlugins = append(f.deletedPlugins, req.Msg.GetId())
	return connect.NewResponse(&pluxv1.DeletePluginResponse{}), nil
}

func (f *fake) ExportDraft(_ context.Context, _ *connect.Request[pluxv1.ExportDraftRequest], s *connect.ServerStream[pluxv1.ExportDraftResponse]) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	for p, c := range f.drafts {
		if err := s.Send(&pluxv1.ExportDraftResponse{Path: p, Content: c}); err != nil {
			return err
		}
	}
	return nil
}

func (f *fake) ReleaseLock(_ context.Context, r *connect.Request[pluxv1.ReleaseLockRequest]) (*connect.Response[pluxv1.ReleaseLockResponse], error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.released = append(f.released, r.Msg.GetPluginId()+"@"+r.Msg.GetSession())
	return connect.NewResponse(&pluxv1.ReleaseLockResponse{}), nil
}

func (f *fake) ImportDraft(_ context.Context, s *connect.ClientStream[pluxv1.ImportDraftRequest]) (*connect.Response[pluxv1.ImportDraftResponse], error) {
	files := map[string][]byte{}
	for s.Receive() {
		files[s.Msg().GetPath()] = s.Msg().GetContent()
	}
	f.mu.Lock()
	f.drafts = files
	f.mu.Unlock()
	return connect.NewResponse(&pluxv1.ImportDraftResponse{Revision: 7}), s.Err()
}

func (*fake) Publish(_ context.Context, r *connect.Request[pluxv1.PublishRequest]) (*connect.Response[pluxv1.PublishResponse], error) {
	return connect.NewResponse(&pluxv1.PublishResponse{Job: &pluxv1.PublishJob{Id: "j-" + r.Msg.GetPluginId(), State: "queued"}}), nil
}

func (f *fake) WatchPublish(_ context.Context, r *connect.Request[pluxv1.WatchPublishRequest], s *connect.ServerStream[pluxv1.WatchPublishResponse]) error {
	state := "succeeded"
	if f.fail {
		state = "failed"
	}
	_ = s.Send(&pluxv1.WatchPublishResponse{Job: &pluxv1.PublishJob{Id: r.Msg.GetJobId(), State: "running"}})
	return s.Send(&pluxv1.WatchPublishResponse{Job: &pluxv1.PublishJob{
		Id: r.Msg.GetJobId(), State: state, Version: 2,
		Diagnostics: []*pluxv1.Diagnostic{{Code: "PLX-1401", Severity: pluxv1.Severity_SEVERITY_WARNING, Message: "no name"}},
	}})
}

func (f *fake) CreateRelease(_ context.Context, r *connect.Request[pluxv1.CreateReleaseRequest]) (*connect.Response[pluxv1.CreateReleaseResponse], error) {
	if r.Msg.GetPluginVersions()["loans"] != 2 {
		return nil, connect.NewError(connect.CodeInvalidArgument, nil)
	}
	if f.refuseRelease {
		return connect.NewResponse(&pluxv1.CreateReleaseResponse{Diagnostics: []*pluxv1.Diagnostic{{Code: "PLX-7031", Message: "a function is unknown"}}}), nil
	}
	return connect.NewResponse(&pluxv1.CreateReleaseResponse{Release: &pluxv1.Release{Sequence: 4}}), nil
}

func (f *fake) PromoteRelease(_ context.Context, r *connect.Request[pluxv1.PromoteReleaseRequest]) (*connect.Response[pluxv1.PromoteReleaseResponse], error) {
	f.mu.Lock()
	f.promote = append(f.promote, r.Msg.GetEnvironmentId()+"/"+r.Msg.GetChannelKey())
	f.mu.Unlock()
	f.point(r.Msg.GetEnvironmentId(), r.Msg.GetChannelKey(), r.Msg.GetSequence())
	return connect.NewResponse(&pluxv1.PromoteReleaseResponse{}), nil
}

func (f *fake) RollbackRelease(_ context.Context, r *connect.Request[pluxv1.RollbackReleaseRequest]) (*connect.Response[pluxv1.RollbackReleaseResponse], error) {
	f.point(r.Msg.GetEnvironmentId(), r.Msg.GetChannelKey(), 5)
	return connect.NewResponse(&pluxv1.RollbackReleaseResponse{Release: &pluxv1.Release{Sequence: 5}}), nil
}

// GetReport answers with a page for the HTML form of release 3 and JSON
// otherwise, so a test sees which form the command asked for.
func (*fake) GetReport(_ context.Context, req *connect.Request[pluxv1.GetReportRequest]) (*connect.Response[pluxv1.GetReportResponse], error) {
	m := req.Msg
	if m.GetKind() == pluxv1.ReportKind_REPORT_KIND_LOCALISATION {
		return nil, connect.NewError(connect.CodeNotFound, errors.New("no such report"))
	}
	if m.GetFormat() == pluxv1.ReportFormat_REPORT_FORMAT_HTML {
		return connect.NewResponse(&pluxv1.GetReportResponse{Content: []byte("<html>report</html>"), ContentType: "text/html; charset=utf-8"}), nil
	}
	return connect.NewResponse(&pluxv1.GetReportResponse{Content: []byte(`{"checks":[]}`), ContentType: "application/json"}), nil
}

func (*fake) ListReleases(context.Context, *connect.Request[pluxv1.ListReleasesRequest]) (*connect.Response[pluxv1.ListReleasesResponse], error) {
	return connect.NewResponse(&pluxv1.ListReleasesResponse{Releases: []*pluxv1.Release{{Sequence: 3, Notes: "n", CreatedBy: &pluxv1.Actor{Display: "Ada"}}}}), nil
}

func (f *fake) GetRelease(context.Context, *connect.Request[pluxv1.GetReleaseRequest]) (*connect.Response[pluxv1.GetReleaseResponse], error) {
	if f.release != nil {
		return connect.NewResponse(&pluxv1.GetReleaseResponse{Release: &pluxv1.Release{Sequence: 3, Confidential: f.confidential}, Versions: f.release}), nil
	}
	return connect.NewResponse(&pluxv1.GetReleaseResponse{Release: &pluxv1.Release{Sequence: 3}, Versions: []*pluxv1.PluginVersion{
		{PluginKey: "", Version: 1, BundleSha256: f.hash, KeyId: "k1", Algorithm: "ed25519", Signature: []byte{9, 9}},
		{PluginKey: "loans", Version: 2, BundleSha256: f.hash, KeyId: "k1", Algorithm: "ed25519", Signature: []byte{8, 8}},
	}}), nil
}

func (*fake) GetRootKeys(_ context.Context, req *connect.Request[pluxv1.GetRootKeysRequest]) (*connect.Response[pluxv1.GetRootKeysResponse], error) {
	if req.Msg.GetEnvironment() == "fresh" { // an environment nothing was promoted to
		return connect.NewResponse(&pluxv1.GetRootKeysResponse{}), nil
	}
	return connect.NewResponse(&pluxv1.GetRootKeysResponse{
		Keys:  []*pluxv1.PublicKey{{KeyId: "k1", Algorithm: "ed25519", Role: "targets", PublicKey: []byte{1, 2}}},
		Roots: [][]byte{[]byte(`{"root":1}`), []byte(`{"root":2}`)},
	}), nil
}

// newFake starts the fake server and returns it with its URL.
func newFake(t *testing.T) (*fake, string) {
	t.Helper()
	b, err := bundle.Encode(bundle.KindPlugin, []bundle.Section{{Kind: bundle.SectionStrings, Data: []byte("hello")}})
	if err != nil {
		t.Fatal(err)
	}
	read, _ := bundle.ReadStructure(b)
	f := &fake{token: "plux_pat_test", bundle: b, hash: hex.EncodeToString(read.Hash[:]), drafts: map[string][]byte{}, //nolint:gosec // G101: a test token.
		channels: map[string]*pluxv1.Channel{
			"e-prod/production": {EnvironmentId: "e-prod", Key: "production", ReleaseSequence: 3, SignedReleaseSequence: 3},
		}}
	mux := http.NewServeMux()
	for _, r := range []func() (string, http.Handler){
		func() (string, http.Handler) { return pluxv1connect.NewIdentityServiceHandler(f) },
		func() (string, http.Handler) { return pluxv1connect.NewAppServiceHandler(f) },
		func() (string, http.Handler) { return pluxv1connect.NewPluginServiceHandler(f) },
		func() (string, http.Handler) { return pluxv1connect.NewDocumentServiceHandler(f) },
		func() (string, http.Handler) { return pluxv1connect.NewPublishServiceHandler(f) },
		func() (string, http.Handler) { return pluxv1connect.NewReleaseServiceHandler(f) },
		func() (string, http.Handler) { return pluxv1connect.NewManifestServiceHandler(f) },
	} {
		p, h := r()
		mux.Handle(p, h)
	}
	// The object route as it answers for what is not public: a signed-in caller gets the bundle, anybody else the 404 of
	// an absent one (DEP-041).
	mux.HandleFunc("GET /v1/objects/bundles/", func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Authorization") != "Bearer "+f.token {
			http.NotFound(w, r)
			return
		}
		if b, ok := f.blobs[path.Base(r.URL.Path)]; ok {
			_, _ = w.Write(b)
			return
		}
		_, _ = w.Write(f.bundle)
	})
	mux.HandleFunc("GET /readyz", func(w http.ResponseWriter, _ *http.Request) { w.WriteHeader(http.StatusOK) })
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	return f, srv.URL
}

// cli runs the CLI with a mocked keychain and a private config dir.
func cli(t *testing.T, config string, args ...string) (int, string, string) {
	t.Helper()
	var out, errOut bytes.Buffer
	e := newEnv(&out, &errOut)
	e.creds = credentials{dir: config}
	cmd, ok := e.commands()[args[0]]
	if !ok {
		t.Fatalf("no command %s", args[0])
	}
	return cmd(args[1:]), out.String(), errOut.String()
}

// Verifies: CLI-003, CLI-007.
// An error about the server names where the server came from — plux.json or
// $PLUX_SERVER — and plux init points a project at another server, taking the
// app from its flags, not from the plux.json of the old server (#280).
func TestProjectServerSource(t *testing.T) { //nolint:paralleltest // the keychain mock and environment are process-wide
	keyring.MockInit()
	t.Setenv(tokenEnv, "")
	t.Setenv(serverEnv, "")
	t.Setenv(orgEnv, "")
	_, url := newFake(t)
	config := t.TempDir()
	project := t.TempDir()
	if code, _, _ := cli(t, config, "login", "--server", url); code != exitOK {
		t.Fatalf("login: %d", code)
	}
	const elsewhere = "https://elsewhere.example:8443"
	stale := `{"server": "` + elsewhere + `", "organization": "o-old", "app": "a-old"}` + "\n"
	if err := os.WriteFile(filepath.Join(project, projectFile), []byte(stale), 0o600); err != nil {
		t.Fatal(err)
	}
	named := filepath.Join(project, projectFile)
	if code, _, stderr := cli(t, config, "diff", "-C", project); code != exitAuth ||
		!strings.Contains(stderr, "not signed in to "+elsewhere+" (named by "+named+")") || !strings.Contains(stderr, "plux init --server") {
		t.Errorf("a server from plux.json: %d %s", code, stderr)
	}
	t.Setenv(serverEnv, elsewhere)
	if code, _, stderr := cli(t, config, "diff", "-C", project); code != exitAuth || !strings.Contains(stderr, "(from $"+serverEnv+")") {
		t.Errorf("a server from the environment: %d %s", code, stderr)
	}
	t.Setenv(serverEnv, "")
	if code, _, stderr := cli(t, config, "init", "--server", url, "-C", project); code != exitUsage || !strings.Contains(stderr, "pass --app") {
		t.Errorf("init on another server without an app: %d %s", code, stderr)
	}
	code, out, _ := cli(t, config, "init", "--server", url, "--app", "demo", "-C", project)
	if code != exitOK || !strings.Contains(out, "Pointed "+named+" at app demo on "+url+" (it named app a-old on "+elsewhere+")") {
		t.Fatalf("init pointing the project at another server: %d %s", code, out)
	}
	data, err := os.ReadFile(named) //nolint:gosec // G304: the test's own file
	if err != nil || strings.Contains(string(data), "o-old") || strings.Contains(string(data), elsewhere) {
		t.Errorf("plux.json after init: %s %v", data, err)
	}
	empty := t.TempDir()
	if code, _, stderr := cli(t, config, "diff", "-C", empty); code != exitUsage || !strings.Contains(stderr, "no "+projectFile+" in "+empty) {
		t.Errorf("no server and no plux.json: %d %s", code, stderr)
	}
	if code, _, stderr := cli(t, config, "diff", "-C", empty, "--server", url); code != exitUsage || !strings.Contains(stderr, "no app: pass --app") ||
		!strings.Contains(stderr, "pass -C dir") {
		t.Errorf("no app and no plux.json: %d %s", code, stderr)
	}
}

// Verifies: CLI-002, CLI-003, CLI-004, CLI-007, CLI-008.
// Every server command, against a fake server: sign-in through the
// device grant into the keychain, the project commands with --json, and
// the documented exit codes.
func TestServerCommands(t *testing.T) { //nolint:paralleltest // the keychain mock and environment are process-wide
	keyring.MockInit()
	t.Setenv(tokenEnv, "")
	t.Setenv(serverEnv, "")
	t.Setenv(orgEnv, "")
	f, url := newFake(t)
	config := t.TempDir()
	project := t.TempDir()
	if err := os.WriteFile(filepath.Join(project, "app.json"), []byte(`{"b": 1, "a": 2}`), 0o600); err != nil {
		t.Fatal(err)
	}

	if code, _, _ := cli(t, config, "whoami", "--server", url); code != exitAuth {
		t.Errorf("whoami before login: %d", code)
	}
	if code, _, stderr := cli(t, config, "whoami"); code != exitUsage || !strings.Contains(stderr, "no server") {
		t.Errorf("whoami without a server: %d %s", code, stderr)
	}
	if code, _, _ := cli(t, config, "whoami", "--server", "ftp://x"); code != exitUsage {
		t.Errorf("a non-HTTP server: %d", code)
	}
	code, out, stderr := cli(t, config, "login", "--server", url, "--json")
	if code != exitOK || !strings.Contains(out, `"stored": "keychain"`) || !strings.Contains(stderr, "ABCD-EFGH") {
		t.Fatalf("login: %d %s %s", code, out, stderr)
	}
	if tok, _ := keyring.Get(keyringService, url); tok != f.token {
		t.Errorf("the keychain holds %q", tok)
	}
	if code, out, _ := cli(t, config, "whoami", "--server", url, "--json"); code != exitOK || !strings.Contains(out, "ada@example.com") {
		t.Errorf("whoami: %d %s", code, out)
	}
	if code, out, _ := cli(t, config, "init", "--server", url, "--app", "demo", "-C", project, "--json"); code != exitOK || !strings.Contains(out, `"app": "a1"`) {
		t.Fatalf("init: %d %s", code, out)
	}
	if code, _, _ := cli(t, config, "init", "--server", url, "--app", "nope", "-C", project); code != exitFailed {
		t.Errorf("init with an unknown app: %d", code)
	}
	if code, out, _ := cli(t, config, "diff", "-C", project, "--json"); code != exitFailed || !strings.Contains(out, `"added"`) {
		t.Errorf("diff before import: %d %s", code, out)
	}
	if code, _, _ := cli(t, config, "import", "-C", project); code != exitOK {
		t.Errorf("import: %d", code)
	}
	if !slices.Equal(f.released, []string{"@plux-cli", "p1@plux-cli"}) {
		t.Errorf("the import kept its editing locks: released %v", f.released)
	}
	// A plugin the app has and the project does not, such as a Studio starter, is named and kept; --prune moves it to
	// the trash, an archived one is left alone (build log row 209). This project holds app.json alone, so loans is one.
	f.extraPlugins = []*pluxv1.Plugin{{Id: "p2", Key: "main"}, {Id: "p3", Key: "old", Archived: true}}
	if code, out, _ := cli(t, config, "import", "-C", project); code != exitOK || !strings.Contains(out, "plugins the project does not: loans, main.") || len(f.deletedPlugins) != 0 {
		t.Errorf("an import beside a leftover plugin: %d %s %v", code, out, f.deletedPlugins)
	}
	if code, out, _ := cli(t, config, "import", "-C", project, "--prune"); code != exitOK || !strings.Contains(out, "Moved to the trash") || !slices.Equal(f.deletedPlugins, []string{"p1", "p2"}) {
		t.Errorf("an import with --prune: %d %s %v", code, out, f.deletedPlugins)
	}
	f.extraPlugins, f.deletedPlugins = nil, nil
	f.drafts["app.json"] = []byte(`{"a":2,"b":1}`) // canonical on the server
	if code, out, _ := cli(t, config, "diff", "-C", project); code != exitOK || out != "" {
		t.Errorf("diff after import: %d %q", code, out)
	}
	exported := t.TempDir()
	if code, _, _ := cli(t, config, "export", "-C", project, "-o", exported); code != exitOK {
		t.Errorf("export: %d", code)
	}
	if _, err := os.Stat(filepath.Join(exported, "app.json")); err != nil {
		t.Errorf("export wrote nothing: %v", err)
	}
	code, out, _ = cli(t, config, "publish", "-C", project, "--release", "--promote", "production/beta", "--json")
	var pub struct {
		OK        bool
		Release   int64
		Publishes []published
	}
	if code != exitOK || json.Unmarshal([]byte(out), &pub) != nil || !pub.OK || pub.Release != 4 || len(pub.Publishes) != 2 || f.promote[0] != "e-prod/beta" {
		t.Errorf("publish: %d %s %v", code, out, f.promote)
	}
	// A folder without documents is named, and nothing is sent (E-B2-19).
	empty := t.TempDir()
	for _, command := range []string{"publish", "import"} {
		if code, _, stderr := cli(t, config, command, "-C", empty, "--server", url, "--org", "o1", "--app", "a1"); code != exitUsage || !strings.Contains(stderr, "no documents in "+empty) {
			t.Errorf("%s in an empty folder: %d %s", command, code, stderr)
		}
	}
	// A release the server refuses with diagnostics fails the publish and
	// names them, rather than reporting release 0.
	f.refuseRelease = true
	if code, _, stderr := cli(t, config, "publish", "-C", project, "--release"); code != exitFailed || !strings.Contains(stderr, "PLX-7031") {
		t.Errorf("a refused release: %d %s", code, stderr)
	}
	f.refuseRelease = false
	f.fail = true
	if code, out, _ := cli(t, config, "publish", "-C", project, "--no-import"); code != exitFailed || !strings.Contains(out, "PLX-1401") {
		t.Errorf("a failed publish: %d %s", code, out)
	}
	f.fail = false
	host := t.TempDir()
	code, out, _ = cli(t, config, "pull", "-C", project, "-o", host, "--json")
	if code != exitOK || !strings.Contains(out, `"releaseSequence": 3`) {
		t.Errorf("pull: %d %s", code, out)
	}
	for _, p := range []string{"bundles/_app.pxb", "bundles/loans.pxb", "keys.json", "baseline.json"} {
		if _, err := os.Stat(filepath.Join(host, p)); err != nil {
			t.Errorf("pull did not write %s", p)
		}
	}
	// The newest root is embedded beside the keys, the runtime's anchor (SEC-051).
	if data, err := os.ReadFile(filepath.Join(host, "root.json")); err != nil || string(data) != `{"root":2}` {
		t.Errorf("root.json: %v %s", err, data)
	}
	// Each bundle carries its publish signature, so the runtime can verify
	// the baseline under the embedded keys (SEC-052, ADR-0029).
	if data, err := os.ReadFile(filepath.Join(host, "baseline.json")); err != nil ||
		!strings.Contains(string(data), `"signature": "CQk="`) || !strings.Contains(string(data), `"keyId": "k1"`) {
		t.Errorf("baseline.json lacks the bundle signatures: %v %s", err, data)
	}
	f.bundle = []byte("tampered")
	if code, _, stderr := cli(t, config, "pull", "-C", project, "-o", host); code != exitFailed || !strings.Contains(stderr, "does not match") {
		t.Errorf("a tampered bundle: %d %s", code, stderr)
	}
	// Before a first release, pull writes the environment's keys alone and no baseline, so a host app's debug build gets
	// its development keys and syncs its first release when one is published (#274).
	// A baseline an earlier pull left for another channel is removed: the runtime would refuse it.
	fresh := t.TempDir()
	if err := os.WriteFile(filepath.Join(fresh, "baseline.json"), []byte("{}\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if code, out, _ := cli(t, config, "pull", "-C", project, "--env", "development", "-o", fresh); code != exitOK || !strings.Contains(out, "has no release yet") {
		t.Errorf("pull before a first release: %d %s", code, out)
	}
	if _, err := os.Stat(filepath.Join(fresh, "keys.json")); err != nil {
		t.Errorf("pull before a first release wrote no keys: %v", err)
	}
	if _, err := os.Stat(filepath.Join(fresh, "baseline.json")); !os.IsNotExist(err) {
		t.Errorf("pull before a first release wrote a baseline: %v", err)
	}
	if code, out, _ := cli(t, config, "keys", "-C", project); code != exitOK || !strings.Contains(out, "k1  ed25519  targets  0102") {
		t.Errorf("keys: %d %s", code, out)
	}
	if code, _, stderr := cli(t, config, "keys", "-C", project, "--env", "fresh"); code != exitFailed || !strings.Contains(stderr, "signed nothing yet") {
		t.Errorf("keys of an environment with none: %d %s", code, stderr)
	}
	if code, out, _ := cli(t, config, "release", "list", "-C", project); code != exitOK || !strings.Contains(out, "Ada") {
		t.Errorf("release list: %d %s", code, out)
	}
	// Each subcommand's help lists its own flags only (E-B2-19).
	if code, _, help := cli(t, config, "release", "list", "-h"); code != exitOK || !strings.Contains(help, "-env") || strings.Contains(help, "-break-glass") || strings.Contains(help, "-wait") || strings.Contains(help, "-kind") {
		t.Errorf("release list -h: %d %s", code, help)
	}
	if code, _, help := cli(t, config, "release", "report", "-h"); code != exitOK || !strings.Contains(help, "-kind") || strings.Contains(help, "-notes") {
		t.Errorf("release report -h: %d %s", code, help)
	}
	if code, _, stderr := cli(t, config, "release", "promote", "-C", project, "--env", "production", "--break-glass", "--justification", "x", "3"); code != exitUsage || !strings.Contains(stderr, "applies to rollback only") {
		t.Errorf("a promotion as break-glass: %d %s", code, stderr)
	}
	// Verifies: A11Y-008.
	report := filepath.Join(t.TempDir(), "a11y.html")
	if code, _, stderr := cli(t, config, "release", "report", "-C", project, "--format", "html", "--out", report, "3"); code != exitOK {
		t.Errorf("release report: %d %s", code, stderr)
	} else if data, err := os.ReadFile(report); err != nil || string(data) != "<html>report</html>" {
		t.Errorf("the report file: %v %s", err, data)
	}
	if code, out, _ := cli(t, config, "release", "report", "-C", project, "3"); code != exitOK || out != `{"checks":[]}` {
		t.Errorf("release report to standard output: %d %s", code, out)
	}
	if code, _, _ := cli(t, config, "release", "report", "-C", project, "--kind", "localisation", "3"); code != exitFailed {
		t.Errorf("a report that does not exist: %d", code)
	}
	if code, _, _ := cli(t, config, "release", "report", "-C", project, "--format", "pdf", "3"); code == exitOK {
		t.Error("an unknown format was accepted")
	}
	if code, _, _ := cli(t, config, "release", "promote", "-C", project, "--env", "production", "3"); code != exitOK {
		t.Errorf("release promote: %d", code)
	}
	if code, out, _ := cli(t, config, "release", "rollback", "-C", project, "--env", "production", "--json", "2"); code != exitOK || !strings.Contains(out, `"sequence": 5`) {
		t.Errorf("release rollback: %d %s", code, out)
	}
	// A promotion returns once its manifest is signed; while the worker
	// has not signed it, --wait bounds the wait, and --wait 0 skips it.
	f.mu.Lock()
	f.unsigned = true
	f.mu.Unlock()
	start := time.Now()
	if code, _, stderr := cli(t, config, "release", "promote", "-C", project, "--env", "production", "--wait", "300ms", "3"); code != exitFailed || !strings.Contains(stderr, "was not signed within 300ms") {
		t.Errorf("an unsigned promotion: %d %s", code, stderr)
	}
	if waited := time.Since(start); waited < 300*time.Millisecond {
		t.Errorf("the promotion waited only %s", waited)
	}
	f.mu.Lock()
	if ch := f.channels["e-prod/production"]; ch.GetReleaseSequence() != 3 || ch.GetSignedReleaseSequence() != 5 {
		t.Errorf("the channel: %v", ch)
	}
	f.mu.Unlock()
	if code, _, _ := cli(t, config, "release", "promote", "-C", project, "--env", "production", "--wait", "0", "3"); code != exitOK {
		t.Errorf("release promote --wait 0: %d", code)
	}
	for _, args := range [][]string{
		{"release"},
		{"release", "nope"},
		{"release", "promote", "-C", project, "3"},
		{"release", "promote", "-C", project, "--env", "production", "x"},
		{"release", "promote", "-C", project, "--env", "moon", "3"},
		{"completion"},
		{"completion", "tcsh"},
		{"keys", "extra"},
	} {
		if code, _, _ := cli(t, config, args...); code != exitUsage {
			t.Errorf("%v: %d, want usage", args, code)
		}
	}
	for _, shell := range []string{"bash", "zsh", "fish", "powershell"} {
		if code, out, _ := cli(t, config, "completion", shell); code != exitOK || !strings.Contains(out, "publish") {
			t.Errorf("completion %s: %d", shell, code)
		}
	}
	if code, out, _ := cli(t, config, "doctor", "-C", project, "--json"); code != exitFailed || !strings.Contains(out, `"sign-in"`) {
		t.Errorf("doctor (the project does not compile): %d %s", code, out)
	}
	if code, _, _ := cli(t, config, "logout", "--server", url); code != exitOK {
		t.Errorf("logout: %d", code)
	}
	if code, _, _ := cli(t, config, "whoami", "--server", url); code != exitAuth {
		t.Errorf("whoami after logout: %d", code)
	}
	// PLUX_TOKEN needs no stored credential.
	t.Setenv(tokenEnv, f.token)
	if code, _, _ := cli(t, config, "whoami", "--server", url); code != exitOK {
		t.Errorf("whoami with PLUX_TOKEN: %d", code)
	}
	t.Setenv(tokenEnv, "wrong")
	if code, _, _ := cli(t, config, "whoami", "--server", url); code != exitAuth {
		t.Errorf("a refused token: %d", code)
	}
	if code, _, _ := cli(t, config, "whoami", "--server", "http://127.0.0.1:1"); code != exitUnavailable {
		t.Errorf("an unreachable server: %d", code)
	}
}

// Verifies: CLI-002.
// Without a reachable credential store, the token goes to a file only
// its owner can read, and logout removes it.
func TestCredentialFileFallback(t *testing.T) {
	t.Parallel()
	c := credentials{dir: filepath.Join(t.TempDir(), "plux")}
	if err := c.writeFile(map[string]string{"https://a": "t1"}); err != nil {
		t.Fatal(err)
	}
	st, err := os.Stat(c.file())
	if err != nil || st.Mode().Perm() != 0o600 {
		t.Fatalf("mode %v, %v", st.Mode(), err)
	}
	all, err := c.readFile()
	if err != nil || all["https://a"] != "t1" {
		t.Errorf("readFile: %v %v", all, err)
	}
	if err := c.forgetFile("https://a"); err != nil {
		t.Fatal(err)
	}
	if all, _ := c.readFile(); len(all) != 0 {
		t.Errorf("after forget: %v", all)
	}
	if err := os.WriteFile(c.file(), []byte("{"), 0o600); err != nil {
		t.Fatal(err)
	}
	if _, err := c.readFile(); err == nil {
		t.Error("a corrupt file was read")
	}
}
