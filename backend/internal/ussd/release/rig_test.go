// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"bytes"
	"context"
	"crypto/ed25519"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"errors"
	"fmt"
	"log/slog"
	"maps"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"testing/fstest"
	"time"

	"connectrpc.com/connect"
	"google.golang.org/genproto/googleapis/rpc/errdetails"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	apirelease "github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

const (
	testOrg     = "01f0c450-6c00-7000-8000-0000000000a1"
	testApp     = "01f0c450-6c00-7000-8000-0000000000a2"
	testEnv     = "01f0c450-6c00-7000-8000-0000000000a3"
	testRuntime = "01f0c450-6c00-7000-8000-0000000000a4"
	testKey     = "production"
	testChannel = "stable"
	// pageText is the start of what the page of the first plugin says.
	pageText = "Notes of "
)

var testRef = Ref{Organization: testOrg, App: testApp, Environment: testEnv, Channel: testChannel}

// clock is the time of the client and of the metadata.
type clock struct {
	mu sync.Mutex
	at time.Time
}

func newClock() *clock { return &clock{at: time.Date(2026, 12, 23, 9, 0, 0, 0, time.UTC)} }

func (c *clock) now() time.Time {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.at
}

func (c *clock) pass(d time.Duration) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.at = c.at.Add(d)
}

// signer is an Ed25519 key of a role.
type signer struct {
	public  ed25519.PublicKey
	private ed25519.PrivateKey
}

func newSigner(t testing.TB) signer {
	t.Helper()
	public, private, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	return signer{public, private}
}

func (s signer) listed() updatemeta.Key {
	return updatemeta.Key{Alg: updatemeta.AlgEd25519, Public: base64.StdEncoding.EncodeToString(s.public)}
}

func (s signer) sign(t testing.TB, part any) updatemeta.Signature {
	t.Helper()
	canonical, err := updatemeta.Canonical(part)
	if err != nil {
		t.Fatal(err)
	}
	return updatemeta.Signature{
		KeyID: updatemeta.KeyID(s.public), Alg: updatemeta.AlgEd25519, Sig: base64.StdEncoding.EncodeToString(ed25519.Sign(s.private, canonical)),
	}
}

func file(t testing.TB, part any, by ...signer) []byte {
	t.Helper()
	sigs := make([]updatemeta.Signature, len(by))
	for i, s := range by {
		sigs[i] = s.sign(t, part)
	}
	raw, err := updatemeta.Marshal(part, sigs)
	if err != nil {
		t.Fatal(err)
	}
	return raw
}

// built is a compiled release.
type built struct {
	app     []byte
	plugins map[string][]byte
	// features are what each bundle requires, the app under "".
	features map[string][]string
}

var (
	buildsMu sync.Mutex
	builds   = map[string]built{}
)

// plugin is a plugin of the test's project with one page.
func plugin(m fstest.MapFS, key string, n int, label string) {
	id := func(k int) string { return fmt.Sprintf("01f0c450-6c00-7000-8000-0000000001%d%d", n, k) }
	m["plugins/"+key+"/plugin.json"] = &fstest.MapFile{Data: fmt.Appendf(nil, `{"id":%q,"key":%q,"kind":"plugin","name":%q,"schemaVersion":"1.0.0","team":"t","icon":{"monogram":{"text":"T","background":"#101010"}},
		"entryPage":%q,"pages":[%q],"channels":{"ussd":{"enabled":true,"label":%q}}}`, id(0), key, key, id(1), id(1), label)}
	m["plugins/"+key+"/pages/home.page.json"] = &fstest.MapFile{Data: fmt.Appendf(nil, `{"id":%q,"key":"home","kind":"page","pageKind":"screen","route":%q,
		"schemaVersion":"1.0.0","title":%q,"root":{"id":%q,"type":"Text","props":{"data":%q}}}`, id(1), key, key, id(2), label)}
}

// build compiles an app with two plugins on USSD, whose bundles differ from
// those of a build with another name.
func build(t testing.TB, name string) built {
	t.Helper()
	buildsMu.Lock()
	defer buildsMu.Unlock()
	if b, ok := builds[name]; ok {
		return b
	}
	theme, err := os.ReadFile(filepath.Join("..", "..", "..", "..", "schema", "testdata", "documents", "state", "theme.json"))
	if err != nil {
		t.Fatal(err)
	}
	project := fstest.MapFS{
		"theme.json": {Data: theme},
		"app.json": {Data: []byte(`{"id":"` + testApp + `","key":"test","kind":"app","name":"Test","schemaVersion":"1.0.0","defaultLocale":"en","supportedLocales":["en"],
			"minRuntimeVersion":"0.5.0","entryRoute":"notes","plugins":["notes","pay"],"channels":{"ussd":{}},
			"icon":{"monogram":{"background":"#0B6E4F","text":"ST"}},"securityProfile":"standard","sync":{"activation":"atSafePoint","startup":{"mode":"useCacheThenSync"}},"theme":"01f0c450-6c00-7000-8000-000000000502",
			"environments":[{"key":"production","name":"Production"}]}`)},
	}
	plugin(project, "notes", 1, pageText+name)
	plugin(project, "pay", 2, "Pay")
	res := compiler.Compile(project, compiler.DefaultOptions())
	if res.App == nil {
		t.Fatalf("the project does not compile: %.600v", res.Diagnostics)
	}
	out := built{app: res.App.Data, plugins: map[string][]byte{}, features: map[string][]string{"": res.App.Features}}
	for _, p := range res.Plugins {
		out.plugins[p.Key], out.features[p.Key] = p.Data, p.Features
	}
	builds[name] = out
	return out
}

// served is a manifest the fake api role gives.
type served struct {
	etag string
	msg  *runtimepb.GetManifestResponse
}

// published says what a channel serves.
type published struct {
	sequence int64
	build    built
	// sealed publishes it as a confidential release.
	sealed bool
	// features are added to what the app's bundle requires.
	features []string
	kills    []string
	appKill  bool
}

// fakeAPI is the api role: it signs what the worker signs and answers as the
// sync service does. alter changes an answer on its way.
type fakeAPI struct {
	t      testing.TB
	clock  *clock
	agree  *signing.RuntimePublicKeys
	url    string
	client *http.Client

	root                                  []signer
	targets, snapshot, timestamp, control signer

	mu      sync.Mutex
	calls   map[string]int
	down    bool
	refuse  bool
	alter   func(procedure string, answer any)
	roots   [][]byte
	version int64
	files   map[string][]byte
	channel *published
	config  []byte
	stable  served
	trial   *served
	inTrial map[string]bool
	// marked are the keys that are not production keys, by their
	// identifiers, with what they are marked as; "" is not at all.
	marked map[string]string
	// development says that the environment is not for production.
	development bool
	// lowered are the limits the app has of its own.
	lowered  map[string]int64
	callers  []*runtimepb.Caller
	document []byte
	bundles  map[[sha256.Size]byte][]byte
	keys     []*runtimepb.ChannelKey
	secrets  *runtimepb.GetConnectionSecretsResponse
	// content are the keys that sealed something, which no log may hold.
	content [][]byte
	// gate, when set, holds back every bundle until it is closed.
	gate chan struct{}
}

func newAPI(t testing.TB, c *clock, public signing.RuntimePublicKeys) *fakeAPI {
	t.Helper()
	a := &fakeAPI{
		t: t, clock: c, agree: &public, root: []signer{newSigner(t), newSigner(t), newSigner(t)},
		targets: newSigner(t), snapshot: newSigner(t), timestamp: newSigner(t), control: newSigner(t),
		calls: map[string]int{}, files: map[string][]byte{}, inTrial: map[string]bool{}, bundles: map[[sha256.Size]byte][]byte{},
	}
	a.roots = [][]byte{a.rootFile(1, a.root, a.root[:2]...)}
	mux := http.NewServeMux()
	mux.Handle(runtimepbconnect.NewRuntimeSyncServiceHandler(a))
	srv := httptest.NewUnstartedServer(mux)
	srv.EnableHTTP2 = true
	srv.StartTLS()
	t.Cleanup(srv.Close)
	a.url, a.client = srv.URL, srv.Client()
	return a
}

func (a *fakeAPI) rootFile(version int64, holders []signer, by ...signer) []byte {
	a.t.Helper()
	role := func(threshold int, of ...signer) updatemeta.RoleSpec {
		r := updatemeta.RoleSpec{Threshold: threshold}
		for _, s := range of {
			r.Keys = append(r.Keys, s.listed())
		}
		return r
	}
	control := role(1, a.control)
	root, err := updatemeta.NewRoot(updatemeta.RootSpec{
		Version: version, Expires: a.clock.now().Add(300 * 24 * time.Hour), Root: role(2, holders...),
		Targets: role(1, a.targets), Snapshot: role(1, a.snapshot), Timestamp: role(1, a.timestamp), Control: &control,
	})
	if err != nil {
		a.t.Fatal(err)
	}
	return file(a.t, root, by...)
}

// manifest signs the manifest of a release under the current version.
func (a *fakeAPI) manifest(p published) served {
	a.t.Helper()
	key := make([]byte, bundle.ContentKeySize)
	if _, err := rand.Read(key); err != nil {
		a.t.Fatal(err)
	}
	var nonces bundle.Nonces
	put := func(data []byte, features []string) apirelease.SignedBundle {
		if p.sealed {
			sealed, err := bundle.Encrypt(data, key, &nonces)
			if err != nil {
				a.t.Fatal(err)
			}
			data, features = sealed, append(slices.Clone(features), bundle.FeatureConfidential)
		}
		hash, err := bundle.HashOf(data)
		if err != nil {
			a.t.Fatal(err)
		}
		a.bundles[hash] = data
		return apirelease.SignedBundle{Hash: "sha256:" + hex.EncodeToString(hash[:]), Size: int64(len(data)), RequiredFeatures: append([]string{}, features...)}
	}
	doc := apirelease.SignedManifest{
		Type: "manifest", SpecVersion: 1, Role: "targets", Version: a.version, App: testApp, Environment: testKey, Channel: testChannel,
		ReleaseSequence: p.sequence, IssuedAt: updatemeta.FormatTime(a.clock.now()), Expires: updatemeta.FormatTime(a.clock.now().Add(30 * 24 * time.Hour)),
		AppBundle: put(p.build.app, append(slices.Clone(p.build.features[""]), p.features...)), Plugins: []apirelease.SignedPlugin{},
		Control:     apirelease.SignedControl{KillSwitches: append([]string{}, p.kills...), AppKillSwitch: p.appKill},
		Experiments: []apirelease.SignedVariant{},
	}
	for _, name := range slices.Sorted(maps.Keys(p.build.plugins)) {
		doc.Plugins = append(doc.Plugins, apirelease.SignedPlugin{Key: name, Version: p.sequence, SignedBundle: put(p.build.plugins[name], p.build.features[name])})
	}
	if a.config != nil {
		sum := sha256.Sum256(a.config)
		doc.Config = &apirelease.SignedConfig{Version: 4, SHA256: "sha256:" + hex.EncodeToString(sum[:])}
	}
	signed, err := apirelease.CanonicalManifest(doc)
	if err != nil {
		a.t.Fatal(err)
	}
	msg := &runtimepb.GetManifestResponse{Manifest: &runtimepb.Manifest{Signed: signed, Signatures: []*runtimepb.Signature{{
		KeyId: updatemeta.KeyID(a.targets.public), Alg: "ed25519", Signature: ed25519.Sign(a.targets.private, signed),
	}}}, Config: a.config}
	if p.sealed {
		a.content = append(a.content, key)
		msg.ContentKey = a.wrap(key, bundle.RuntimeKeyInfo(testRuntime, testApp, testKey, p.sequence))
	}
	msg.Etag = fmt.Sprintf("%q", fmt.Sprintf("%d-%d-%x", a.version, p.sequence, sha256.Sum256(signed))[:24])
	return served{etag: msg.Etag, msg: msg}
}

func (a *fakeAPI) wrap(key, info []byte) *runtimepb.WrappedKey {
	a.t.Helper()
	w, err := bundle.WrapContentKey(key, a.agree.Agreement, info, nil)
	if err != nil {
		a.t.Fatal(err)
	}
	return &runtimepb.WrappedKey{EphemeralPublicKey: w.EphemeralPublicKey, Wrapped: w.Wrapped}
}

// publish signs a release for the channel, and a candidate when trial is
// given, as one publication.
func (a *fakeAPI) publish(p published, trial *published) {
	a.t.Helper()
	a.mu.Lock()
	defer a.mu.Unlock()
	a.version++
	a.channel, a.stable, a.trial = &p, a.manifest(p), nil
	if trial != nil {
		s := a.manifest(*trial)
		a.trial = &s
	}
	a.metadata(a.version)
}

// metadata signs the snapshot and the timestamp that name a targets version.
func (a *fakeAPI) metadata(targets int64) {
	a.t.Helper()
	at := a.clock.now()
	snap := file(a.t, updatemeta.NewSnapshot(a.version, targets, at.Add(7*24*time.Hour)), a.snapshot)
	a.files[strconv.FormatInt(a.version, 10)+".snapshot.json"] = snap
	a.files["timestamp.json"] = file(a.t, updatemeta.NewTimestamp(a.version, a.version, snap, at.Add(24*time.Hour)), a.timestamp)
}

// direct signs a control document.
func (a *fakeAPI) direct(version uint64, change func(*controldoc.Document)) {
	a.t.Helper()
	doc := controldoc.Document{
		Version: version, AppID: testApp, Environment: testKey, Channel: testChannel,
		IssuedAt: a.clock.now(), ExpiresAt: a.clock.now().Add(24 * time.Hour),
	}
	if change != nil {
		change(&doc)
	}
	encoded, err := controldoc.Encode(doc)
	if err != nil {
		a.t.Fatal(err)
	}
	a.mu.Lock()
	defer a.mu.Unlock()
	a.document = file(a.t, updatemeta.NewControl(doc, encoded), a.control)
}

func (a *fakeAPI) set(change func()) {
	a.mu.Lock()
	defer a.mu.Unlock()
	change()
}

// count returns how often a procedure was called.
func (a *fakeAPI) count(procedure string) int {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.calls[procedure]
}

// begin is what every call goes through. It is left with the lock held.
func (a *fakeAPI) begin(procedure string, h http.Header) error {
	a.mu.Lock()
	name := procedure[strings.LastIndex(procedure, "/")+1:]
	a.calls[name]++
	switch {
	case a.down:
		return connect.NewError(connect.CodeUnavailable, errors.New("away"))
	case a.refuse || h.Get(runtimeproof.HeaderRuntimeID) != testRuntime || h.Get(runtimeproof.Header) != "proof of "+procedure:
		return refusal(plxerr.ServerRuntimeRefused, connect.CodePermissionDenied)
	}
	return nil
}

// refusal is an error as the roles write one.
func refusal(code plxerr.Code, as connect.Code) error {
	out := connect.NewError(as, fmt.Errorf("%s: refused", code))
	detail, err := connect.NewErrorDetail(&errdetails.ErrorInfo{Metadata: map[string]string{"code": code.String()}})
	if err == nil {
		out.AddDetail(detail)
	}
	return out
}

func answered[T any](a *fakeAPI, procedure string, msg *T) *connect.Response[T] {
	if a.alter != nil {
		a.alter(procedure[strings.LastIndex(procedure, "/")+1:], msg)
	}
	return connect.NewResponse(msg)
}

func (a *fakeAPI) ListEnvironments(_ context.Context, r *connect.Request[runtimepb.ListEnvironmentsRequest]) (*connect.Response[runtimepb.ListEnvironmentsResponse], error) {
	defer a.mu.Unlock()
	if err := a.begin(r.Spec().Procedure, r.Header()); err != nil {
		return nil, err
	}
	return answered(a, r.Spec().Procedure, &runtimepb.ListEnvironmentsResponse{Environments: []*runtimepb.Environment{
		{OrganizationId: testOrg, AppId: testApp, EnvironmentId: testEnv, Key: testKey, Production: !a.development, Limits: a.lowered},
	}}), nil
}

func (a *fakeAPI) GetManifest(_ context.Context, r *connect.Request[runtimepb.GetManifestRequest]) (*connect.Response[runtimepb.GetManifestResponse], error) {
	defer a.mu.Unlock()
	if err := a.begin(r.Spec().Procedure, r.Header()); err != nil {
		return nil, err
	}
	a.callers = append(a.callers, r.Msg.GetCaller())
	if a.channel == nil {
		return answered(a, r.Spec().Procedure, &runtimepb.GetManifestResponse{NoRelease: true}), nil
	}
	which := a.stable
	if a.trial != nil && a.inTrial[r.Msg.GetCaller().GetUserHash()] {
		which = *a.trial
	}
	msg := &runtimepb.GetManifestResponse{Etag: which.etag, Varies: a.trial != nil}
	if !slices.Contains(r.Msg.GetHeld(), which.etag) {
		msg.Manifest, msg.ContentKey, msg.Config = which.msg.GetManifest(), which.msg.GetContentKey(), which.msg.GetConfig()
	}
	return answered(a, r.Spec().Procedure, msg), nil
}

func (a *fakeAPI) GetControl(_ context.Context, r *connect.Request[runtimepb.GetControlRequest]) (*connect.Response[runtimepb.GetControlResponse], error) {
	defer a.mu.Unlock()
	if err := a.begin(r.Spec().Procedure, r.Header()); err != nil {
		return nil, err
	}
	if a.document == nil {
		return nil, refusal(plxerr.ResourceNotFound, connect.CodeNotFound)
	}
	etag := fmt.Sprintf("%x", sha256.Sum256(a.document))
	if r.Msg.GetIfNoneMatch() == etag {
		return answered(a, r.Spec().Procedure, &runtimepb.GetControlResponse{NotModified: true, Etag: etag}), nil
	}
	return answered(a, r.Spec().Procedure, &runtimepb.GetControlResponse{Etag: etag, Signed: bytes.Clone(a.document)}), nil
}

func (a *fakeAPI) GetMetadata(_ context.Context, r *connect.Request[runtimepb.GetMetadataRequest]) (*connect.Response[runtimepb.GetMetadataResponse], error) {
	defer a.mu.Unlock()
	if err := a.begin(r.Spec().Procedure, r.Header()); err != nil {
		return nil, err
	}
	raw, ok := a.files[r.Msg.GetName()]
	var kinds map[string]string
	if n, isRoot := strings.CutSuffix(r.Msg.GetName(), ".root.json"); isRoot {
		version, _ := strconv.Atoi(n)
		if ok = version >= 1 && version <= len(a.roots); ok {
			raw = a.roots[version-1]
		}
		kinds = a.kinds()
	}
	return answered(a, r.Spec().Procedure, &runtimepb.GetMetadataResponse{Missing: !ok, Document: bytes.Clone(raw), KeyEnvironments: kinds}), nil
}

// kinds says of every key which kind it is, as the api role keeps it.
func (a *fakeAPI) kinds() map[string]string {
	out := map[string]string{}
	for _, s := range append(slices.Clone(a.root), a.targets, a.snapshot, a.timestamp, a.control) {
		id := updatemeta.KeyID(s.public)
		switch mark, ok := a.marked[id]; {
		case !ok:
			out[id] = updatemeta.EnvProduction
		case mark != "":
			out[id] = mark
		}
	}
	return out
}

func (a *fakeAPI) GetBundle(_ context.Context, r *connect.Request[runtimepb.GetBundleRequest], s *connect.ServerStream[runtimepb.GetBundleResponse]) error {
	err := a.begin(r.Spec().Procedure, r.Header())
	data, gate := bytes.Clone(a.bundles[[sha256.Size]byte(r.Msg.GetSha256())]), a.gate
	if a.alter != nil {
		answer := &runtimepb.GetBundleResponse{Chunk: data}
		a.alter("GetBundle", answer)
		data = answer.GetChunk()
	}
	a.mu.Unlock()
	if err != nil {
		return err
	}
	if gate != nil {
		<-gate
	}
	for chunk := range slices.Chunk(data, 4096) {
		if err := s.Send(&runtimepb.GetBundleResponse{Chunk: chunk}); err != nil {
			return err
		}
	}
	return nil
}

func (a *fakeAPI) GetChannelKeys(_ context.Context, r *connect.Request[runtimepb.GetChannelKeysRequest]) (*connect.Response[runtimepb.GetChannelKeysResponse], error) {
	defer a.mu.Unlock()
	if err := a.begin(r.Spec().Procedure, r.Header()); err != nil {
		return nil, err
	}
	return answered(a, r.Spec().Procedure, &runtimepb.GetChannelKeysResponse{Keys: a.keys}), nil
}

func (a *fakeAPI) GetConnectionSecrets(_ context.Context, r *connect.Request[runtimepb.GetConnectionSecretsRequest]) (*connect.Response[runtimepb.GetConnectionSecretsResponse], error) {
	defer a.mu.Unlock()
	if err := a.begin(r.Spec().Procedure, r.Header()); err != nil {
		return nil, err
	}
	return answered(a, r.Spec().Procedure, a.secrets), nil
}

// prover signs nothing: the proof is another package's.
type prover struct{}

func (prover) Proof(_ context.Context, procedure string) (string, error) {
	return "proof of " + procedure, nil
}

// rig is a runtime and the api role it syncs with.
type rig struct {
	t        testing.TB
	clock    *clock
	api      *fakeAPI
	keys     *signing.File
	client   *Client
	releases *Releases
	revoked  int
	log      *lockedBuffer
}

type lockedBuffer struct {
	mu sync.Mutex
	b  bytes.Buffer
}

func (l *lockedBuffer) Write(p []byte) (int, error) {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.b.Write(p)
}

func (l *lockedBuffer) String() string {
	l.mu.Lock()
	defer l.mu.Unlock()
	return l.b.String()
}

// newRig returns a runtime whose api role has published release 1 and signed
// a control document.
func newRig(t testing.TB, change ...func(*Options)) *rig {
	t.Helper()
	keys, err := signing.NewFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	public, err := keys.PublicKeys(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	g := &rig{t: t, clock: newClock(), keys: keys, log: &lockedBuffer{}}
	g.api = newAPI(t, g.clock, public)
	g.api.publish(published{sequence: 1, build: build(t, "one")}, nil)
	g.api.direct(1, nil)
	g.start(change...)
	t.Cleanup(g.checkLog)
	return g
}

// start gives the rig a new process with nothing in memory.
func (g *rig) start(change ...func(*Options)) {
	g.t.Helper()
	var err error
	g.client, err = NewClient(ClientOptions{HTTP: g.api.client, BaseURL: g.api.url, RuntimeID: testRuntime, Prover: prover{}, Now: g.clock.now})
	if err != nil {
		g.t.Fatal(err)
	}
	o := Options{
		Client: g.client, Keys: signing.RuntimeOnly(g.keys), Now: g.clock.now, Features: allFeatures(g.t),
		Log: slog.New(slog.NewTextHandler(g.log, &slog.HandlerOptions{Level: slog.LevelDebug})), OnRevoked: func() { g.revoked++ },
	}
	for _, f := range change {
		f(&o)
	}
	if g.releases, err = New(o); err != nil {
		g.t.Fatal(err)
	}
}

// allFeatures are the features the test's releases require.
func allFeatures(t testing.TB) []string {
	t.Helper()
	var out []string
	for _, f := range build(t, "one").features {
		out = append(out, f...)
	}
	return out
}

// checkLog fails the test when a content key, in any form, or the text of a
// page reached the log.
func (g *rig) checkLog() {
	log := g.log.String()
	if strings.Contains(log, pageText) {
		g.t.Error("the content of a bundle is in the log")
	}
	for _, key := range g.api.content {
		for _, form := range []string{hex.EncodeToString(key), base64.StdEncoding.EncodeToString(key), base64.RawURLEncoding.EncodeToString(key), string(key)} {
			if strings.Contains(log, form) {
				g.t.Error("a content key is in the log")
			}
		}
	}
}

func (g *rig) get(c Caller) (*Serving, error) {
	return g.releases.For(context.Background(), testRef, c)
}

// want checks which release a caller gets.
func (g *rig) want(c Caller, sequence int64) *Serving {
	g.t.Helper()
	s, err := g.get(c)
	if err != nil {
		g.t.Fatalf("release %d: %v", sequence, err)
	}
	if s.Sequence != sequence || s.Release.Sequence() != sequence {
		g.t.Fatalf("release %d (%d), want %d", s.Sequence, s.Release.Sequence(), sequence)
	}
	if s.Environment != testKey {
		g.t.Fatalf("the release is of the environment %q, want its key %q", s.Environment, testKey)
	}
	return s
}

func (g *rig) wantCode(err error, code plxerr.Code) {
	g.t.Helper()
	if got, _ := plxerr.CodeOf(err); got != code {
		g.t.Fatalf("error %v, want %s", err, code)
	}
}

func smallCache(n int64) func(*Options) {
	return func(o *Options) {
		set, err := limits.Defaults().Tighten(limits.UssdReleasesCached, limits.ScopeInstallation, n)
		if err != nil {
			panic(err)
		}
		o.Limits = set
	}
}
