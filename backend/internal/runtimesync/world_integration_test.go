// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimesync_test

import (
	"context"
	"crypto/ecdsa"
	"crypto/ed25519"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/tls"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/base64"
	"encoding/pem"
	"fmt"
	"log/slog"
	"math/big"
	"net"
	"net/http"
	"net/http/httptest"
	"net/url"
	"os"
	"path/filepath"
	"sync"
	"testing"
	"time"

	"connectrpc.com/connect"
	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/api"
	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/runtimesync"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// workload is the identity the certificates of a deployment name. Each has its
// own: a certificate with the same one is that deployment's, renewed.
func workload(name string) *url.URL {
	return &url.URL{Scheme: "spiffe", Host: "plux.example", Path: "/" + name}
}

// queue keeps the jobs of the release service for the test to run.
type queue struct {
	mu   sync.Mutex
	jobs []release.Work
}

func (q *queue) Enqueue(_ context.Context, _ pgx.Tx, j release.Work) error {
	q.mu.Lock()
	defer q.mu.Unlock()
	q.jobs = append(q.jobs, j)
	return nil
}

func (q *queue) take() []release.Work {
	q.mu.Lock()
	defer q.mu.Unlock()
	out := q.jobs
	q.jobs = nil
	return out
}

// noAssets is the queue of a project without assets.
type noAssets struct{}

func (noAssets) Enqueue(context.Context, pgx.Tx, document.AssetJob) error { return nil }

// connection is a connection of an organisation, with its secrets.
type connection struct {
	organization, app string
	secrets           map[string]string
	version           int64
}

// connections are the connections of the installation.
type connections map[string]connection

func (c connections) ConnectionSecrets(_ context.Context, _ runtimepb.ConnectionKind, id string) (runtimesync.Connection, error) {
	got, ok := c[id]
	if !ok {
		return runtimesync.Connection{}, plxerr.New(plxerr.ResourceNotFound, "no such connection")
	}
	return runtimesync.Connection{Organization: got.organization, App: got.app, Version: got.version, Secrets: got.secrets}, nil
}

// world is an installation whose api role serves runtimes over mutual TLS.
type world struct {
	*governancetest.World
	docs        *document.Service
	configs     *seccfg.Service
	releases    *release.Service
	runtimes    *runtimes.Service
	queue       *queue
	connections connections
	identities  *registry.Service
	handler     *runtimesync.Handler
	authority   *authority
	url         string
}

func newWorld(t *testing.T) *world {
	t.Helper()
	w := &world{World: governancetest.New(t), queue: &queue{}, connections: connections{}, authority: newAuthority(t)}
	// TLS reads the real clock, so the services do as well.
	w.Now = time.Now()
	store, err := objects.NewFilesystem(t.TempDir(), "")
	if err != nil {
		t.Fatal(err)
	}
	if w.docs, err = document.NewService(document.Options{DB: w.DB, Audit: w.Log, Tenancy: w.Tenancy, IDs: w.Gen, Objects: store, Jobs: noAssets{}, Now: w.Clock}); err != nil {
		t.Fatal(err)
	}
	if w.configs, err = seccfg.New(seccfg.Options{DB: w.DB, Audit: w.Log, Now: w.Clock}); err != nil {
		t.Fatal(err)
	}
	if w.releases, err = release.NewService(release.Options{
		DB: w.DB, Audit: w.Log, Tenancy: w.Tenancy, Documents: w.docs, Objects: store, IDs: w.Gen, Jobs: w.queue, Signer: w.Signer, Crypter: w.Signer,
		ProductionSigning: true, Now: w.Clock, DevelopmentDays: 90, PublicBaseURL: "https://plux.example.com", SecurityConfig: w.configs,
		Metadata: release.MetadataOptions{Expiry: updatemeta.DefaultExpiry(), RootThreshold: 1},
	}); err != nil {
		t.Fatal(err)
	}
	w.configs.OnChange(w.releases.EnqueueEnvironmentManifests)
	if w.runtimes, err = runtimes.New(runtimes.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Limits: limits.Defaults(), Crypter: w.Signer, Settings: w.configs, Now: w.Clock,
		Replay: dpop.NewReplay(cache.NewMemory(w.Clock), dpop.FailClosed, 1000, w.Clock, nil), Log: slog.New(slog.DiscardHandler),
	}); err != nil {
		t.Fatal(err)
	}
	engine, err := approval.New(approval.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Now: w.Clock})
	if err != nil {
		t.Fatal(err)
	}
	if w.identities, err = registry.New(registry.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Approvals: engine, Drafts: w.docs, ResidencyRegion: "ET", Now: w.Clock,
		Policy: httpx.Policy{AllowLoopback: true},
		Limits: func(ctx context.Context, tx pgx.Tx, org, _ string) (limits.Set, error) {
			return w.World.Limits(ctx, tx, org)
		},
	}); err != nil {
		t.Fatal(err)
	}
	delegates := runtimesync.Delegates{Registry: w.identities}
	if w.handler, err = runtimesync.New(runtimesync.Options{
		Runtimes: w.runtimes, Releases: w.releases, Installation: limits.Defaults(),
		Limits: func(ctx context.Context, organization, app string) (set limits.Set, err error) {
			err = w.DB.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
				set, err = w.Tenancy.Effective(ctx, tx, organization, app, "")
				return err
			})
			return set, err
		},
		Secrets: map[runtimepb.ConnectionKind]runtimesync.Secrets{
			runtimepb.ConnectionKind_CONNECTION_KIND_ADAPTER:       w.connections,
			runtimepb.ConnectionKind_CONNECTION_KIND_AUTH_DELEGATE: delegates, runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE: delegates,
		},
		Connect: []connect.HandlerOption{connect.WithInterceptors(api.Interceptors(api.Deps{Log: slog.New(slog.DiscardHandler)})...)},
	}); err != nil {
		t.Fatal(err)
	}
	_, files := w.authority.issue(t, "api")
	config, err := httpx.InternalServerTLS(files)
	if err != nil {
		t.Fatal(err)
	}
	w.url = w.serve(t, config)
	return w
}

// serve serves the handler and returns its address.
func (w *world) serve(t *testing.T, config *tls.Config) string {
	t.Helper()
	mux := http.NewServeMux()
	mux.Handle(w.handler.Mutual())
	server := httptest.NewUnstartedServer(mux)
	server.TLS, server.EnableHTTP2 = config, true
	server.Config.ErrorLog = slog.NewLogLogger(slog.DiscardHandler, slog.LevelError)
	server.StartTLS()
	t.Cleanup(server.Close)
	return server.URL
}

// run runs every queued job as the worker does.
func (w *world) run(t *testing.T) {
	t.Helper()
	ctx := context.Background()
	for jobs := w.queue.take(); len(jobs) > 0; jobs = w.queue.take() {
		for _, job := range jobs {
			var err error
			switch j := job.(type) {
			case release.Job:
				err = w.releases.RunPublish(ctx, j)
			case release.ManifestJob:
				err = w.releases.SignManifest(ctx, j)
			case release.ControlJob:
				err = w.releases.SignControl(ctx, j)
			case release.DeltaJob:
				err = w.releases.PrecomputeDeltas(ctx, j)
			}
			if err != nil {
				t.Fatalf("%T: %v", job, err)
			}
		}
	}
}

// released imports an app with a plugin for phones without a screen of their
// own, publishes it and promotes the release to production.
func (w *world) released(t *testing.T) release.Release {
	t.Helper()
	ctx := context.Background()
	theme, err := os.ReadFile(filepath.Join("..", "..", "..", "schema", "testdata", "documents", "state", "theme.json"))
	if err != nil {
		t.Fatal(err)
	}
	const plugin, page, root = "01f0c450-6c00-7000-8000-000000000110", "01f0c450-6c00-7000-8000-000000000111", "01f0c450-6c00-7000-8000-000000000112"
	files := []document.File{
		{Path: "theme.json", Content: theme},
		{Path: "app.json", Content: fmt.Appendf(nil, `{"id":%q,"key":"demo","kind":"app","name":"Demo","schemaVersion":"1.0.0","defaultLocale":"en","supportedLocales":["en"],
			"minRuntimeVersion":"0.5.0","entryRoute":"notes","plugins":["notes"],"channels":{"ussd":{}},
			"icon":{"monogram":{"background":"#0B6E4F","text":"ST"}},"securityProfile":"standard","sync":{"activation":"atSafePoint","startup":{"mode":"useCacheThenSync"}},"theme":"01f0c450-6c00-7000-8000-000000000502",
			"environments":[{"key":"development","name":"Development"},{"key":"production","name":"Production"}]}`, w.App)},
		{Path: "plugins/notes/plugin.json", Content: fmt.Appendf(nil, `{"id":%q,"key":"notes","kind":"plugin","name":"Notes","schemaVersion":"1.0.0","team":"t","icon":{"monogram":{"text":"T","background":"#101010"}},
			"entryPage":%q,"pages":[%q],"channels":{"ussd":{"enabled":true,"label":"Notes"}}}`, plugin, page, page)},
		{Path: "plugins/notes/pages/home.page.json", Content: fmt.Appendf(nil, `{"id":%q,"key":"home","kind":"page","pageKind":"screen","route":"notes",
			"schemaVersion":"1.0.0","title":"Notes","root":{"id":%q,"type":"Text","props":{"data":"Hello"}}}`, page, root)},
	}
	if _, err := w.docs.Import(ctx, w.Owner, w.App, "", "s", files); err != nil {
		t.Fatalf("Import: %v", err)
	}
	plugins, err := w.docs.ListPlugins(ctx, w.Owner, w.App, storage.Cursor{}, 10)
	if err != nil || len(plugins) != 1 {
		t.Fatalf("plugins: %v, %v", plugins, err)
	}
	for _, id := range []string{"", plugins[0].ID} {
		job, err := w.releases.Publish(ctx, w.Owner, release.PublishRequest{AppID: w.App, PluginID: id, EnvironmentID: w.Envs["development"], AcknowledgeWarnings: true, Label: "l"})
		if err != nil {
			t.Fatalf("Publish: %v", err)
		}
		w.run(t)
		if job, err = w.releases.GetPublishJob(ctx, w.Owner, job.ID); err != nil || job.State != release.StateSucceeded {
			t.Fatalf("the job: %+v, %v", job, err)
		}
	}
	rel, _, err := w.releases.CreateRelease(ctx, w.Owner, w.App, w.Envs["development"], nil, "")
	if err != nil {
		t.Fatal(err)
	}
	if _, err := w.releases.PromoteRelease(ctx, w.Owner, w.App, rel.Sequence, w.Envs["production"], ""); err != nil {
		t.Fatal(err)
	}
	w.run(t)
	return rel
}

// manifest is what a device of an environment gets.
func (w *world) manifest(t *testing.T, env string) release.SignedManifest {
	t.Helper()
	m, err := w.releases.GetManifest(context.Background(), release.ManifestRequest{OrganizationID: w.Org, AppID: w.App, EnvironmentID: w.Envs[env], DeviceID: w.NewID(t)})
	if err != nil {
		t.Fatal(err)
	}
	return m.Document
}

// ceremony gives an environment its first root, signed by one offline key,
// and signs its update metadata.
func (w *world) ceremony(t *testing.T, env string) {
	t.Helper()
	ctx := context.Background()
	online, err := w.releases.OnlineKeys(ctx, w.Org, w.Envs[env])
	if err != nil {
		t.Fatal(err)
	}
	public, private, err := ed25519.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	id := updatemeta.KeyID(public)
	r := updatemeta.Root{
		Type: updatemeta.RoleRoot, Version: 1, Expires: updatemeta.FormatTime(w.Now.Add(365 * 24 * time.Hour)), SpecVersion: updatemeta.SpecVersion,
		Keys: map[string]updatemeta.Key{id: {Alg: updatemeta.AlgEd25519, Public: base64.StdEncoding.EncodeToString(public)}},
	}
	r.Roles.Root = updatemeta.RoleKeys{KeyIDs: []string{id}, Threshold: 1}
	for _, k := range online {
		r.Keys[k.KeyID] = updatemeta.Key{Alg: k.Algorithm, Public: base64.StdEncoding.EncodeToString(k.PublicKey)}
		keys := updatemeta.RoleKeys{KeyIDs: []string{k.KeyID}, Threshold: 1}
		switch k.Role {
		case updatemeta.RoleTargets:
			r.Roles.Targets = keys
		case updatemeta.RoleSnapshot:
			r.Roles.Snapshot = keys
		case updatemeta.RoleTimestamp:
			r.Roles.Timestamp = keys
		case updatemeta.RoleControl:
			r.Roles.Control = &keys
		}
	}
	canonical, err := updatemeta.Canonical(r)
	if err != nil {
		t.Fatal(err)
	}
	file, err := updatemeta.Marshal(r, []updatemeta.Signature{{KeyID: id, Alg: updatemeta.AlgEd25519, Sig: base64.StdEncoding.EncodeToString(ed25519.Sign(private, canonical))}})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := w.releases.UploadRoot(ctx, w.Org, w.Envs[env], file); err != nil {
		t.Fatal(err)
	}
	if _, err := w.releases.RefreshMetadata(ctx, w.Org); err != nil {
		t.Fatal(err)
	}
}

// authority is the certificate authority of the internal traffic.
type authority struct {
	cert *x509.Certificate
	key  *ecdsa.PrivateKey
	file string
}

func newAuthority(t *testing.T) *authority {
	t.Helper()
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	template := &x509.Certificate{
		SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "internal"}, NotBefore: time.Now().Add(-time.Hour), NotAfter: time.Now().Add(24 * time.Hour),
		IsCA: true, BasicConstraintsValid: true, KeyUsage: x509.KeyUsageCertSign,
	}
	der, err := x509.CreateCertificate(rand.Reader, template, template, &key.PublicKey, key)
	if err != nil {
		t.Fatal(err)
	}
	a := &authority{key: key, file: filepath.Join(t.TempDir(), "ca.crt")}
	if a.cert, err = x509.ParseCertificate(der); err != nil {
		t.Fatal(err)
	}
	writePEM(t, a.file, "CERTIFICATE", der)
	return a
}

// issue returns the certificate of a workload and the files it is given.
func (a *authority) issue(t *testing.T, name string) (*x509.Certificate, httpx.InternalTLSOptions) {
	t.Helper()
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	serial, err := rand.Int(rand.Reader, big.NewInt(1<<62))
	if err != nil {
		t.Fatal(err)
	}
	template := &x509.Certificate{
		SerialNumber: serial, Subject: pkix.Name{CommonName: "role"}, NotBefore: time.Now().Add(-time.Hour), NotAfter: time.Now().Add(12 * time.Hour),
		KeyUsage: x509.KeyUsageDigitalSignature, ExtKeyUsage: []x509.ExtKeyUsage{x509.ExtKeyUsageServerAuth, x509.ExtKeyUsageClientAuth},
		IPAddresses: []net.IP{net.IPv4(127, 0, 0, 1)}, URIs: []*url.URL{workload(name)},
	}
	der, err := x509.CreateCertificate(rand.Reader, template, a.cert, &key.PublicKey, a.key)
	if err != nil {
		t.Fatal(err)
	}
	cert, err := x509.ParseCertificate(der)
	if err != nil {
		t.Fatal(err)
	}
	private, err := x509.MarshalPKCS8PrivateKey(key)
	if err != nil {
		t.Fatal(err)
	}
	dir := t.TempDir()
	files := httpx.InternalTLSOptions{CAFile: a.file, CertFile: filepath.Join(dir, "role.crt"), KeyFile: filepath.Join(dir, "role.key")}
	writePEM(t, files.CertFile, "CERTIFICATE", der)
	writePEM(t, files.KeyFile, "PRIVATE KEY", private)
	return cert, files
}

func writePEM(t *testing.T, path, kind string, der []byte) {
	t.Helper()
	if err := os.WriteFile(path, pem.EncodeToMemory(&pem.Block{Type: kind, Bytes: der}), 0o600); err != nil {
		t.Fatal(err)
	}
}

// deployment is a deployment of the ussd role that is enrolled.
type deployment struct {
	id   string
	keys *signing.File
	cert *x509.Certificate
	http *http.Client
	now  func() time.Time
}

// Proof signs the proof of a call.
func (d *deployment) Proof(ctx context.Context, procedure string) (string, error) {
	return runtimeproof.NewProof(ctx, d.keys, runtimeproof.Claims{RuntimeID: d.id, Procedure: procedure}, d.now()) //nolint:wrapcheck // a test
}

// enrol enrols a new deployment, for the world's app when no scope is named.
func (w *world) enrol(t *testing.T, name string, scopes ...runtimes.Scope) *deployment {
	t.Helper()
	ctx := context.Background()
	d := &deployment{now: w.Clock}
	var err error
	if d.keys, err = signing.NewFile(t.TempDir()); err != nil {
		t.Fatal(err)
	}
	var files httpx.InternalTLSOptions
	d.cert, files = w.authority.issue(t, name)
	if d.http, err = httpx.NewInternalClient(files, 30*time.Second); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(d.http.CloseIdleConnections)
	request, err := runtimeproof.NewEnrolment(ctx, d.keys, d.cert, runtimeproof.BackendFile, w.Now)
	if err != nil {
		t.Fatal(err)
	}
	if len(scopes) == 0 {
		scopes = []runtimes.Scope{{OrganizationID: w.Org, AppID: w.App}}
	}
	e, err := w.runtimes.Enrol(ctx, w.Owner, runtimes.EnrolParams{Request: request, Name: name, WorkloadIdentity: workload(name).String(), Scopes: scopes})
	if err != nil {
		t.Fatal(err)
	}
	d.id = e.ID
	return d
}

// credentials changes the headers of a call after they were set.
type credentials func(http.Header)

// client returns a client of the service that says it is the deployment. Its
// connection may be that of another one.
func (d *deployment) client(t *testing.T, over *http.Client, address string, change credentials) runtimepbconnect.RuntimeSyncServiceClient {
	t.Helper()
	return runtimepbconnect.NewRuntimeSyncServiceClient(over, address, connect.WithInterceptors(&prover{t: t, d: d, change: change}))
}

// prover sets the headers of calls.
type prover struct {
	t      *testing.T
	d      *deployment
	change credentials
}

func (p *prover) set(ctx context.Context, h http.Header, procedure string) {
	proof, err := p.d.Proof(ctx, procedure)
	if err != nil {
		p.t.Error(err)
	}
	h.Set(runtimeproof.HeaderRuntimeID, p.d.id)
	h.Set(runtimeproof.Header, proof)
	if p.change != nil {
		p.change(h)
	}
}

func (p *prover) WrapUnary(next connect.UnaryFunc) connect.UnaryFunc {
	return func(ctx context.Context, r connect.AnyRequest) (connect.AnyResponse, error) {
		p.set(ctx, r.Header(), r.Spec().Procedure)
		return next(ctx, r)
	}
}

func (p *prover) WrapStreamingClient(next connect.StreamingClientFunc) connect.StreamingClientFunc {
	return func(ctx context.Context, s connect.Spec) connect.StreamingClientConn {
		c := next(ctx, s)
		p.set(ctx, c.RequestHeader(), s.Procedure)
		return c
	}
}

func (*prover) WrapStreamingHandler(next connect.StreamingHandlerFunc) connect.StreamingHandlerFunc {
	return next
}
