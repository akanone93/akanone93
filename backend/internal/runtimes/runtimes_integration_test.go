// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes_test

import (
	"bytes"
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"crypto/x509"
	"crypto/x509/pkix"
	"encoding/hex"
	"errors"
	"log/slog"
	"math/big"
	"net/url"
	"reflect"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

const (
	workload  = "spiffe://bank.example/ussd"
	procedure = "/plux.internal.runtime.v1.RuntimeSyncService/GetManifest"
)

// buffer is a log that many calls may write to.
type buffer struct {
	mu sync.Mutex
	b  bytes.Buffer
}

// Write appends to the log.
func (b *buffer) Write(p []byte) (int, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.b.Write(p) //nolint:wrapcheck // a test
}

// String returns the log.
func (b *buffer) String() string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.b.String()
}

// fixture is a world with the registry of its runtimes.
type fixture struct {
	*governancetest.World
	ctx     context.Context
	svc     *runtimes.Service
	configs *seccfg.Service
	log     *buffer
	shared  cache.Cache
	limits  limits.Set
}

// newFixture builds the world; places tightens the number of runtimes when it
// is not zero.
func newFixture(t *testing.T, places int64) *fixture {
	t.Helper()
	w := governancetest.New(t)
	f := &fixture{World: w, ctx: context.Background(), log: &buffer{}, shared: cache.NewMemory(w.Clock), limits: limits.Defaults()}
	var err error
	if places > 0 {
		if f.limits, err = f.limits.Tighten(limits.UssdRuntimesPerInstallation, limits.ScopeInstallation, places); err != nil {
			t.Fatal(err)
		}
	}
	if f.configs, err = seccfg.New(seccfg.Options{DB: w.DB, Audit: w.Log, Now: w.Clock}); err != nil {
		t.Fatal(err)
	}
	f.svc = f.replica(t)
	return f
}

// replica returns another process's registry on the same database and cache.
func (f *fixture) replica(t *testing.T) *runtimes.Service {
	t.Helper()
	s, err := runtimes.New(runtimes.Options{
		DB: f.DB, Audit: f.Log, IDs: f.Gen, Limits: f.limits, Crypter: f.Signer, Settings: f.configs, Now: f.Clock,
		Replay: dpop.NewReplay(f.shared, dpop.FailClosed, 100, f.Clock, nil),
		Log:    slog.New(slog.NewTextHandler(f.log, nil)),
	})
	if err != nil {
		t.Fatal(err)
	}
	return s
}

// profile sets the security profile of an environment of the app.
func (f *fixture) profile(t *testing.T, env, profile string) {
	t.Helper()
	if _, err := f.configs.Set(f.ctx, f.Owner, seccfg.Change{AppID: f.App, EnvironmentID: f.Envs[env], Profile: profile}); err != nil {
		t.Fatal(err)
	}
}

// other creates a second organisation with an app and returns its owner.
func (f *fixture) other(t *testing.T) (auth.Principal, string) {
	t.Helper()
	o, err := f.Tenancy.CreateOrganization(f.ctx, f.Owner.Identity, "globex", "Globex")
	if err != nil {
		t.Fatal(err)
	}
	p, err := f.Auth.Resolve(f.ctx, f.Owner.Identity, o.ID)
	if err != nil {
		t.Fatal(err)
	}
	app, err := f.Tenancy.CreateApp(f.ctx, p, "loans", "Loans")
	if err != nil {
		t.Fatal(err)
	}
	return p, app.ID
}

// holder is a deployment of the ussd role: its keys and its certificate.
type holder struct {
	keys   *signing.File
	public signing.RuntimePublicKeys
	cert   *x509.Certificate
}

// newHolder returns a deployment whose certificate names a workload.
func newHolder(t *testing.T, now time.Time, uri string) holder {
	t.Helper()
	keys, err := signing.NewFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	public, err := keys.PublicKeys(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	return holder{keys: keys, public: public, cert: newCertificate(t, now, uri)}
}

// newCertificate returns a client certificate that is valid for a week.
func newCertificate(t *testing.T, now time.Time, uri string) *x509.Certificate {
	t.Helper()
	key, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	template := &x509.Certificate{
		SerialNumber: big.NewInt(1), Subject: pkix.Name{CommonName: "ussd"}, NotBefore: now.Add(-time.Hour), NotAfter: now.Add(7 * 24 * time.Hour),
	}
	if uri != "" {
		parsed, err := url.Parse(uri)
		if err != nil {
			t.Fatal(err)
		}
		template.URIs = []*url.URL{parsed}
	}
	der, err := x509.CreateCertificate(rand.Reader, template, template, &key.PublicKey, key)
	if err != nil {
		t.Fatal(err)
	}
	cert, err := x509.ParseCertificate(der)
	if err != nil {
		t.Fatal(err)
	}
	return cert
}

// request is the holder's enrolment request.
func (h holder) request(t *testing.T, backend string, now time.Time) string {
	t.Helper()
	out, err := runtimeproof.NewEnrolment(context.Background(), h.keys, h.cert, backend, now)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// proof is the holder's proof of one call.
func (h holder) proof(t *testing.T, id string, now time.Time) string {
	t.Helper()
	out, err := runtimeproof.NewProof(context.Background(), h.keys, runtimeproof.Claims{RuntimeID: id, Procedure: procedure, Session: "s-1"}, now)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// thumbprint names the holder's proof key.
func (h holder) thumbprint(t *testing.T) string {
	t.Helper()
	out, err := dpop.Thumbprint(h.public.Proof)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// app is the scope of the world's app.
func (f *fixture) app() runtimes.Scope {
	return runtimes.Scope{OrganizationID: f.Org, AppID: f.App}
}

// everyApp is the scope of the world's organisation.
func (f *fixture) everyApp() runtimes.Scope { return runtimes.Scope{OrganizationID: f.Org} }

// enrol enrols a new holder for the world's app.
func (f *fixture) enrol(t *testing.T, name, backend string, scopes ...runtimes.Scope) (holder, runtimes.Enrolled) {
	t.Helper()
	h := newHolder(t, f.Now, workload)
	if len(scopes) == 0 {
		scopes = []runtimes.Scope{f.app()}
	}
	e, err := f.svc.Enrol(f.ctx, f.Owner, runtimes.EnrolParams{Request: h.request(t, backend, f.Now), Name: name, WorkloadIdentity: workload, Scopes: scopes})
	if err != nil {
		t.Fatal(err)
	}
	return h, e
}

// call makes a call as a holder with a fresh proof.
func (f *fixture) call(t *testing.T, s *runtimes.Service, h holder, id string) (runtimes.Runtime, error) {
	t.Helper()
	return s.Authenticate(f.ctx, id, h.cert, h.proof(t, id, f.Now), procedure) //nolint:wrapcheck // a test
}

// authenticated returns the runtime a call is made by.
func (f *fixture) authenticated(t *testing.T, h holder, id string) runtimes.Runtime {
	t.Helper()
	rt, err := f.call(t, f.svc, h, id)
	if err != nil {
		t.Fatal(err)
	}
	return rt
}

// wantCode checks the code of a refusal.
func wantCode(t *testing.T, err error, want plxerr.Code, what string) {
	t.Helper()
	if code, ok := plxerr.CodeOf(err); !ok || code != want {
		t.Fatalf("%s: %v, want %s", what, err, want)
	}
}

// refusal is the one text a refused runtime reads.
const refusal = "the server runtime is not enrolled for this call"

// wantRefused checks that a runtime learns nothing but that it was refused.
func wantRefused(t *testing.T, err error, what string) {
	t.Helper()
	wantCode(t, err, plxerr.ServerRuntimeRefused, what)
	if !strings.HasSuffix(err.Error(), refusal) {
		t.Errorf("%s: the refusal reads %q", what, err)
	}
}

// entries reads the installation's audit entries of an action.
func (f *fixture) entries(t *testing.T, action audit.Action) []governancetest.AuditRow {
	t.Helper()
	var out []governancetest.AuditRow
	err := f.DB.InTx(f.ctx, storage.Tenant{Scope: storage.ScopeInstallation}, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := tx.Query(ctx, `SELECT target_id, detail FROM audit_log WHERE action = $1 AND organization_id IS NULL ORDER BY sequence`, string(action))
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		out, err = pgx.CollectRows(rows, pgx.RowToStructByPos[governancetest.AuditRow])
		return err //nolint:wrapcheck // a test
	})
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// Verifies: USSD-031, SEC-140.
// An installation administrator enrols a runtime, and finds it again with what
// it was enrolled with. The audit log says who may be served, and holds no key
// or fingerprint.
func TestEnrol_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault, f.app(), f.app())
	if e.Status != runtimes.StatusActive || e.Name != "nairobi" || e.WorkloadIdentity != workload || !e.CreatedAt.Equal(f.Now) || !e.LastSeenAt.IsZero() {
		t.Errorf("the runtime = %+v", e)
	}
	if want := []runtimes.Scope{f.app()}; !reflect.DeepEqual(e.Scopes, want) {
		t.Errorf("the scopes = %v, want %v", e.Scopes, want)
	}
	if len(e.Keys) != 1 || e.Keys[0].Number != 1 || e.Keys[0].Backend != "vault" || e.Keys[0].Thumbprint != h.thumbprint(t) ||
		e.Keys[0].Certificate != runtimeproof.Fingerprint(h.cert) || !e.Keys[0].FirstUsedAt.IsZero() || !e.Keys[0].RetiredAt.IsZero() {
		t.Error("the runtime does not have the keys of its request")
	}
	_, second := f.enrol(t, "mombasa", runtimeproof.BackendFile, f.everyApp(), f.app())
	if want := []runtimes.Scope{f.everyApp()}; !reflect.DeepEqual(second.Scopes, want) {
		t.Errorf("the scopes of every app and one app = %v, want %v", second.Scopes, want)
	}
	got, err := f.svc.Get(f.ctx, f.Owner, e.ID)
	if err != nil || !reflect.DeepEqual(got, e) {
		t.Errorf("reading the runtime = %+v, %v", got, err)
	}
	first, err := f.svc.List(f.ctx, f.Owner, storage.Cursor{}, 1)
	if err != nil || len(first) != 1 || first[0].ID != e.ID {
		t.Fatalf("the first page = %+v, %v", first, err)
	}
	if rest, err := f.svc.List(f.ctx, f.Owner, storage.Cursor{ID: first[0].ID}, 10); err != nil || len(rest) != 1 || rest[0].ID != second.ID {
		t.Errorf("the second page = %+v, %v", rest, err)
	}
	rows := f.entries(t, audit.RuntimeEnrolled)
	if len(rows) != 2 || rows[0].TargetID != e.ID || rows[0].Detail != "nairobi, keys in vault, for app "+f.App {
		t.Errorf("the audit entries = %+v", rows)
	}
	fingerprint := runtimeproof.Fingerprint(h.cert)
	for _, secret := range []string{h.thumbprint(t), hex.EncodeToString(fingerprint[:])} {
		for _, row := range rows {
			if strings.Contains(row.Detail, secret) {
				t.Error("the audit entry holds a key or a fingerprint")
			}
		}
	}
	_, err = f.svc.Get(f.ctx, f.Owner, f.NewID(t))
	wantCode(t, err, plxerr.ResourceNotFound, "reading an unknown runtime")
	_, err = f.svc.Get(f.ctx, f.Owner, "nairobi")
	wantCode(t, err, plxerr.InvalidFormat, "reading a runtime by its name")
}

// Verifies: USSD-031, SEC-103.
// Only an installation administrator with the permission, a second factor and a
// recent step-up manages runtimes; belonging to an organisation is not enough.
func TestAdministrator_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	_, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	fresh := newHolder(t, f.Now, workload).request(t, runtimeproof.BackendVault, f.Now)
	with := func(change func(*auth.Principal)) auth.Principal {
		p := f.Owner
		change(&p)
		return p
	}
	callers := map[string]struct {
		p    auth.Principal
		want plxerr.Code
	}{
		"a release manager":           {f.Manager, plxerr.PermissionDenied},
		"a viewer":                    {f.Viewer, plxerr.PermissionDenied},
		"an owner of an organisation": {with(func(p *auth.Principal) { p.InstallationAdmin = false }), plxerr.PermissionDenied},
		"a token of an administrator": {with(func(p *auth.Principal) { p.Kind = auth.KindToken }), plxerr.PermissionDenied},
		"no second factor":            {with(func(p *auth.Principal) { p.SecondFactor = false }), plxerr.MultiFactorRequired},
		"no step-up": {with(func(p *auth.Principal) {
			p.Identity = auth.Identity{Kind: p.Kind, ID: p.ID, UserID: p.UserID, Display: p.Display, SecondFactor: true, InstallationAdmin: true}
		}), plxerr.StepUpRequired},
		"an old step-up": {with(func(p *auth.Principal) { p.Identity = p.WithStepUp(auth.StepUpWindow + time.Second) }), plxerr.StepUpExpired},
	}
	for name, c := range callers {
		for what, call := range map[string]func() error{
			"enrol": func() error {
				_, err := f.svc.Enrol(f.ctx, c.p, runtimes.EnrolParams{Request: fresh, Name: "other", Scopes: []runtimes.Scope{f.app()}})
				return err
			},
			"list":   func() error { _, err := f.svc.List(f.ctx, c.p, storage.Cursor{}, 10); return err },
			"get":    func() error { _, err := f.svc.Get(f.ctx, c.p, e.ID); return err },
			"scope":  func() error { _, err := f.svc.SetScopes(f.ctx, c.p, e.ID, []runtimes.Scope{f.everyApp()}); return err },
			"rotate": func() error { _, err := f.svc.Rotate(f.ctx, c.p, e.ID, fresh); return err },
			"revoke": func() error { _, err := f.svc.Revoke(f.ctx, c.p, e.ID, "lost"); return err },
		} {
			wantCode(t, call(), c.want, name+": "+what)
		}
	}
	if got, err := f.svc.Get(f.ctx, f.Owner, e.ID); err != nil || !reflect.DeepEqual(got, e) {
		t.Errorf("the runtime after refused changes = %+v, %v", got, err)
	}
}

// Verifies: USSD-031.
// A request is refused when it does not hold together with what the
// administrator says, and nothing is stored then.
func TestEnrol_Refuses_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	_, theirs := f.other(t)
	h := newHolder(t, f.Now, workload)
	good := runtimes.EnrolParams{Request: h.request(t, runtimeproof.BackendVault, f.Now), Name: "nairobi", WorkloadIdentity: workload, Scopes: []runtimes.Scope{f.app()}}
	with := func(change func(*runtimes.EnrolParams)) runtimes.EnrolParams {
		in := good
		change(&in)
		return in
	}
	for name, c := range map[string]struct {
		in   runtimes.EnrolParams
		want plxerr.Code
	}{
		"a call's proof as the request":   {with(func(p *runtimes.EnrolParams) { p.Request = h.proof(t, f.NewID(t), f.Now) }), plxerr.InvalidFormat},
		"another workload identity":       {with(func(p *runtimes.EnrolParams) { p.WorkloadIdentity = "spiffe://bank.example/api" }), plxerr.InvalidFormat},
		"no name":                         {with(func(p *runtimes.EnrolParams) { p.Name = "" }), plxerr.InvalidFormat},
		"a name with a space":             {with(func(p *runtimes.EnrolParams) { p.Name = "nairobi 1" }), plxerr.InvalidFormat},
		"no scope":                        {with(func(p *runtimes.EnrolParams) { p.Scopes = nil }), plxerr.InvalidStructure},
		"a scope without an organisation": {with(func(p *runtimes.EnrolParams) { p.Scopes = []runtimes.Scope{{AppID: f.App}} }), plxerr.InvalidFormat},
		"a scope with a key for an app":   {with(func(p *runtimes.EnrolParams) { p.Scopes = []runtimes.Scope{{OrganizationID: f.Org, AppID: "demo"}} }), plxerr.InvalidFormat},
		"an unknown organisation":         {with(func(p *runtimes.EnrolParams) { p.Scopes = []runtimes.Scope{{OrganizationID: f.NewID(t)}} }), plxerr.ResourceNotFound},
		"an unknown app":                  {with(func(p *runtimes.EnrolParams) { p.Scopes = []runtimes.Scope{{OrganizationID: f.Org, AppID: f.NewID(t)}} }), plxerr.ResourceNotFound},
		"an app of another organisation": {with(func(p *runtimes.EnrolParams) {
			p.Scopes = []runtimes.Scope{f.app(), {OrganizationID: f.Org, AppID: theirs}}
		}), plxerr.ResourceNotFound},
	} {
		_, err := f.svc.Enrol(f.ctx, f.Owner, c.in)
		wantCode(t, err, c.want, name)
	}
	if all, err := f.svc.List(f.ctx, f.Owner, storage.Cursor{}, 10); err != nil || len(all) != 0 {
		t.Errorf("after refused enrolments the installation has %+v, %v", all, err)
	}
	if _, err := f.svc.Enrol(f.ctx, f.Owner, good); err != nil {
		t.Errorf("the request the cases start from: %v", err)
	}
}

// Verifies: USSD-031, LIM-001.
// The installation has a bounded number of runtimes; a revoked one makes room,
// but its name and its keys are never enrolled again.
func TestEnrol_LimitAndDuplicates_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 1)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	next := newHolder(t, f.Now, "")
	in := runtimes.EnrolParams{Request: next.request(t, runtimeproof.BackendVault, f.Now), Name: "mombasa", Scopes: []runtimes.Scope{f.app()}}
	_, err := f.svc.Enrol(f.ctx, f.Owner, in)
	wantCode(t, err, plxerr.LimitExceeded, "a second runtime where one is allowed")
	if _, err := f.svc.Revoke(f.ctx, f.Owner, e.ID, "moved"); err != nil {
		t.Fatal(err)
	}
	again := in
	again.Request = h.request(t, runtimeproof.BackendVault, f.Now)
	_, err = f.svc.Enrol(f.ctx, f.Owner, again)
	wantCode(t, err, plxerr.ResourceExists, "the key of a revoked runtime")
	again = in
	again.Name = "nairobi"
	_, err = f.svc.Enrol(f.ctx, f.Owner, again)
	wantCode(t, err, plxerr.ResourceExists, "the name of a revoked runtime")
	second, err := f.svc.Enrol(f.ctx, f.Owner, in)
	if err != nil {
		t.Fatal(err)
	}
	_, err = f.svc.Rotate(f.ctx, f.Owner, second.ID, in.Request)
	wantCode(t, err, plxerr.ResourceExists, "a rotation to the key it has")
}

// Verifies: USSD-032.
// Where a runtime's keys may be is each environment's setting: under strict
// not in a file, under maximum only behind PKCS#11. It is checked when a
// runtime is enrolled, gets more apps or gets new keys.
func TestKeyBackend_USSD_032(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		profile  string
		accepted map[string]bool
	}{
		{"standard", map[string]bool{"file": true, "vault": true, "pkcs11": true}},
		{"strict", map[string]bool{"vault": true, "pkcs11": true}},
		{"maximum", map[string]bool{"pkcs11": true}},
	} {
		t.Run(tc.profile, func(t *testing.T) {
			t.Parallel()
			f := newFixture(t, 0)
			_, theirs := f.other(t)
			f.profile(t, "production", tc.profile)
			rotated := func() (runtimes.Enrolled, string) {
				_, e := f.enrol(t, "r"+f.NewID(t), runtimeproof.BackendPKCS11)
				return e, "a rotation"
			}
			for _, backend := range []string{"file", "vault", "pkcs11"} {
				check := func(err error, what string) {
					t.Helper()
					if tc.accepted[backend] {
						if err != nil {
							t.Errorf("%s with keys in %s: %v", what, backend, err)
						}
						return
					}
					wantCode(t, err, plxerr.ServerRuntimeRefused, what+" with keys in "+backend)
				}
				for what, scope := range map[string]runtimes.Scope{"an app": f.app(), "every app": f.everyApp()} {
					_, err := f.svc.Enrol(f.ctx, f.Owner, runtimes.EnrolParams{
						Request: newHolder(t, f.Now, "").request(t, backend, f.Now), Name: "r" + f.NewID(t), Scopes: []runtimes.Scope{scope},
					})
					check(err, "an enrolment for "+what)
				}
				_, elsewhere := f.enrol(t, "r"+f.NewID(t), backend, runtimes.Scope{OrganizationID: f.otherOrg(t, theirs), AppID: theirs})
				_, err := f.svc.SetScopes(f.ctx, f.Owner, elsewhere.ID, append(elsewhere.Scopes, f.app()))
				check(err, "a wider scope")
				e, what := rotated()
				_, err = f.svc.Rotate(f.ctx, f.Owner, e.ID, newHolder(t, f.Now, workload).request(t, backend, f.Now))
				check(err, what)
			}
		})
	}
}

// otherOrg returns the organisation of an app.
func (f *fixture) otherOrg(t *testing.T, app string) string {
	t.Helper()
	var org string
	err := f.DB.InTx(f.ctx, storage.Tenant{Scope: storage.ScopeUSSD}, func(ctx context.Context, tx pgx.Tx) error {
		return tx.QueryRow(ctx, `SELECT organization_id::text FROM apps WHERE id = $1`, app).Scan(&org) //nolint:wrapcheck // a test
	})
	if err != nil {
		t.Fatal(err)
	}
	return org
}

// Verifies: USSD-032.
// A setting that is tightened after the enrolment stops the runtime for that
// environment, and its channel keys, which every environment shares. Its
// scopes can still be narrowed.
func TestCheckBackend_USSD_032(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	_, theirs := f.other(t)
	elsewhere := runtimes.Scope{OrganizationID: f.otherOrg(t, theirs), AppID: theirs}
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendFile, f.app(), elsewhere)
	rt := f.authenticated(t, h, e.ID)
	production, development := f.Envs["production"], f.Envs["development"]
	if err := f.svc.CheckBackend(f.ctx, rt, f.Org, f.App, production); err != nil {
		t.Fatalf("an environment that accepts any backend: %v", err)
	}
	if _, err := f.svc.ChannelKeys(f.ctx, rt, f.App); err != nil {
		t.Fatal(err)
	}
	f.profile(t, "production", "strict")
	wantRefused(t, f.svc.CheckBackend(f.ctx, rt, f.Org, f.App, production), "an environment that was tightened")
	if err := f.svc.CheckBackend(f.ctx, rt, f.Org, f.App, development); err != nil {
		t.Errorf("another environment: %v", err)
	}
	_, err := f.svc.ChannelKeys(f.ctx, rt, f.App)
	wantRefused(t, err, "the channel keys of an app with a tightened environment")
	if _, err := f.svc.SetScopes(f.ctx, f.Owner, e.ID, []runtimes.Scope{f.app()}); err != nil {
		t.Errorf("narrowing the scopes: %v", err)
	}
	rows := f.entries(t, audit.RuntimeScopesSet)
	if len(rows) != 1 || rows[0].TargetID != e.ID || rows[0].Detail != "nairobi serves app "+f.App {
		t.Errorf("the audit entries = %+v", rows)
	}

	wantRefused(t, f.svc.CheckBackend(f.ctx, rt, f.Org, theirs, development), "an app of another organisation")
	wantRefused(t, f.svc.CheckBackend(f.ctx, rt, elsewhere.OrganizationID, theirs, development), "an environment of another app")
	wantRefused(t, f.svc.CheckBackend(f.ctx, rt, f.Org, f.App, f.NewID(t)), "an unknown environment")
	wantRefused(t, f.svc.CheckBackend(f.ctx, rt, f.Org, f.App, "production"), "an environment by its key")
}

// Verifies: USSD-031.
// A call of an enrolled runtime is known by its proof and its certificate.
func TestAuthenticate_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	rt := f.authenticated(t, h, e.ID)
	if rt.ID != e.ID || rt.Name != "nairobi" || rt.Backend != "vault" || rt.Session != "s-1" || !rt.Agreement.Equal(h.public.Agreement) || !reflect.DeepEqual(rt.Scopes, e.Scopes) {
		t.Errorf("the caller = %+v", rt)
	}
	renewed := h
	renewed.cert = newCertificate(t, f.Now, workload)
	if _, err := f.call(t, f.svc, renewed, e.ID); err != nil {
		t.Errorf("a renewed certificate of the workload: %v", err)
	}
	if got, err := f.svc.Get(f.ctx, f.Owner, e.ID); err != nil || !got.LastSeenAt.Equal(f.Now) || !got.Keys[0].FirstUsedAt.Equal(f.Now) {
		t.Errorf("after a call the runtime = %+v, %v", got, err)
	}
	seen := f.Now
	f.Now = f.Now.Add(59 * time.Second)
	f.authenticated(t, h, e.ID)
	if got, err := f.svc.Get(f.ctx, f.Owner, e.ID); err != nil || !got.LastSeenAt.Equal(seen) {
		t.Errorf("a call within the minute moved the time to %s, %v", got.LastSeenAt, err)
	}
	f.Now = f.Now.Add(time.Second)
	f.authenticated(t, h, e.ID)
	if got, err := f.svc.Get(f.ctx, f.Owner, e.ID); err != nil || !got.LastSeenAt.Equal(f.Now) {
		t.Errorf("a call after a minute left the time at %s, %v", got.LastSeenAt, err)
	}
}

// Verifies: USSD-031, SEC-092.
// Every other call is refused with one text. The log says why, and holds no
// proof, key or fingerprint.
func TestAuthenticate_Refuses_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	other, otherRuntime := f.enrol(t, "mombasa", runtimeproof.BackendVault)
	pinned := newHolder(t, f.Now, workload)
	p, err := f.svc.Enrol(f.ctx, f.Owner, runtimes.EnrolParams{Request: pinned.request(t, "vault", f.Now), Name: "kisumu", Scopes: []runtimes.Scope{f.app()}})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.call(t, f.svc, pinned, p.ID); err != nil {
		t.Fatalf("the certificate a runtime was enrolled with: %v", err)
	}
	used := h.proof(t, e.ID, f.Now)
	if _, err := f.svc.Authenticate(f.ctx, e.ID, h.cert, used, procedure); err != nil {
		t.Fatal(err)
	}
	stranger := newHolder(t, f.Now, workload)
	unknown := f.NewID(t)
	expired := newCertificate(t, f.Now.Add(-30*24*time.Hour), workload)
	future := newCertificate(t, f.Now.Add(30*24*time.Hour), workload)
	var secrets []string
	for _, tc := range []struct {
		name, id string
		cert     *x509.Certificate
		proof    string
		proc     string
		cause    string
	}{
		{"an unknown runtime", unknown, h.cert, h.proof(t, unknown, f.Now), procedure, "it is unknown"},
		{"a malformed identifier", "nairobi", h.cert, h.proof(t, "nairobi", f.Now), procedure, "its identifier is malformed"},
		{"no certificate", e.ID, nil, h.proof(t, e.ID, f.Now), procedure, "its certificate is not the enrolled one"},
		{"a certificate of another workload", e.ID, newCertificate(t, f.Now, "spiffe://bank.example/api"), h.proof(t, e.ID, f.Now), procedure, "its certificate is not the enrolled one"},
		{"an expired certificate", e.ID, expired, h.proof(t, e.ID, f.Now), procedure, "its certificate is not the enrolled one"},
		{"a certificate of the future", e.ID, future, h.proof(t, e.ID, f.Now), procedure, "its certificate is not the enrolled one"},
		{"a renewed certificate without a workload identity", p.ID, newCertificate(t, f.Now, workload), pinned.proof(t, p.ID, f.Now), procedure, "its certificate is not the enrolled one"},
		{"no proof", e.ID, h.cert, "", procedure, "its proof failed the check of the format"},
		{"an enrolment request as the proof", e.ID, h.cert, h.request(t, "vault", f.Now), procedure, "its proof failed the check of the header"},
		{"a key nobody enrolled", e.ID, h.cert, stranger.proof(t, e.ID, f.Now), procedure, "its proof is of a key it was not enrolled with"},
		{"a key of another runtime", e.ID, h.cert, other.proof(t, e.ID, f.Now), procedure, "its proof is of a key it was not enrolled with"},
		{"a proof for another runtime", e.ID, h.cert, h.proof(t, otherRuntime.ID, f.Now), procedure, "its proof failed the check of the runtime"},
		{"a proof for another procedure", e.ID, h.cert, h.proof(t, e.ID, f.Now), procedure + "s", "its proof failed the check of the procedure"},
		{"an old proof", e.ID, h.cert, h.proof(t, e.ID, f.Now.Add(-61*time.Second)), procedure, "its proof failed the check of the time"},
		{"a proof that was used", e.ID, h.cert, used, procedure, "its proof was used before"},
	} {
		before := len(f.log.String())
		_, err := f.svc.Authenticate(f.ctx, tc.id, tc.cert, tc.proof, tc.proc)
		wantRefused(t, err, tc.name)
		if line := f.log.String()[before:]; !strings.Contains(line, tc.cause) || strings.Count(line, "\n") != 1 {
			t.Errorf("%s: the log says %q, want %q", tc.name, line, tc.cause)
		}
		if tc.proof != "" {
			secrets = append(secrets, tc.proof, tc.proof[strings.LastIndex(tc.proof, ".")+1:])
		}
	}
	for _, holder := range []holder{h, other, pinned, stranger} {
		sum := runtimeproof.Fingerprint(holder.cert)
		secrets = append(secrets, holder.thumbprint(t), hex.EncodeToString(sum[:]))
	}
	for _, secret := range secrets {
		if strings.Contains(f.log.String(), secret) {
			t.Fatal("the log holds a proof, a key or a fingerprint")
		}
	}
}

// A call that acts for a person is accepted for the message its proof covers
// only, and says which key and session it was proven with.
//
// Verifies: USSD-022.
func TestAuthenticateBody_USSD_022(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	body := sha256.Sum256([]byte("a message"))
	prove := func() string {
		proof, err := runtimeproof.NewProof(f.ctx, h.keys, runtimeproof.Claims{RuntimeID: e.ID, Procedure: procedure, Session: "session-1", BodyHash: body[:]}, f.Now)
		if err != nil {
			t.Fatal(err)
		}
		return proof
	}
	rt, err := f.svc.AuthenticateBody(f.ctx, e.ID, h.cert, prove(), procedure, body)
	if err != nil || rt.Session != "session-1" || rt.ProofKey != h.thumbprint(t) {
		t.Fatalf("the call: session %q, %v", rt.Session, err)
	}
	_, err = f.svc.AuthenticateBody(f.ctx, e.ID, h.cert, prove(), procedure, sha256.Sum256([]byte("another message")))
	wantRefused(t, err, "another message")
	_, err = f.svc.AuthenticateBody(f.ctx, e.ID, h.cert, h.proof(t, e.ID, f.Now), procedure, body)
	wantRefused(t, err, "a proof without a body")
	_, err = f.svc.Authenticate(f.ctx, e.ID, h.cert, prove(), procedure)
	wantRefused(t, err, "a proof of a body nobody looks at")
}

// Verifies: USSD-031.
// A proof is refused for as long as its time could still be accepted.
func TestAuthenticate_ReplayWindow_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	early := h.proof(t, e.ID, f.Now.Add(runtimeproof.Window))
	if _, err := f.svc.Authenticate(f.ctx, e.ID, h.cert, early, procedure); err != nil {
		t.Fatal(err)
	}
	f.Now = f.Now.Add(2 * runtimeproof.Window)
	_, err := f.svc.Authenticate(f.ctx, e.ID, h.cert, early, procedure)
	wantRefused(t, err, "a proof used two minutes ago")
	if !strings.Contains(f.log.String(), "its proof was used before") {
		t.Error("the proof was refused for its time and not because it was used")
	}
}

// broken is a cache that does not answer.
type broken struct{ cache.Cache }

// SetNX fails.
func (broken) SetNX(context.Context, string, []byte, time.Duration) (bool, error) {
	return false, errors.New("no answer")
}

// Verifies: USSD-031, SEC-023.
// Without the replay cache no call is accepted, and the failure does not read
// as a refusal of the runtime.
func TestAuthenticate_NoReplayCache_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	f.shared = broken{}
	_, err := f.call(t, f.replica(t), h, e.ID)
	wantCode(t, err, plxerr.ReplayCacheUnavailable, "a call without the replay cache")
	s, err := runtimes.New(runtimes.Options{DB: f.DB, Audit: f.Log, IDs: f.Gen, Crypter: f.Signer, Settings: f.configs})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.call(t, s, h, e.ID); err == nil {
		t.Error("a process without a replay check authenticated a runtime")
	}
	if got, err := f.svc.Get(f.ctx, f.Owner, e.ID); err != nil || !got.LastSeenAt.IsZero() || !got.Keys[0].FirstUsedAt.IsZero() {
		t.Errorf("a call that was not accepted left a trace: %+v, %v", got, err)
	}
}

// Verifies: USSD-031, SEC-140.
// After a rotation both generations work until the new one is used once; from
// then on the old one is retired, on every replica within five seconds.
func TestRotate_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	replica := f.replica(t)
	old, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	f.authenticated(t, old, e.ID)
	next := newHolder(t, f.Now, workload)
	_, err := f.svc.Rotate(f.ctx, f.Owner, e.ID, newHolder(t, f.Now, "").request(t, "vault", f.Now))
	wantCode(t, err, plxerr.InvalidFormat, "a rotation to a certificate of another workload")
	rotated, err := f.svc.Rotate(f.ctx, f.Owner, e.ID, next.request(t, runtimeproof.BackendPKCS11, f.Now))
	if err != nil {
		t.Fatal(err)
	}
	if len(rotated.Keys) != 2 || rotated.Keys[0].Number != 2 || !rotated.Keys[0].RetiredAt.IsZero() || !rotated.Keys[1].RetiredAt.Equal(f.Now.Add(24*time.Hour)) {
		t.Fatalf("the generations after a rotation = %+v", rotated.Keys)
	}
	if _, err := f.call(t, replica, old, e.ID); err != nil {
		t.Errorf("the old keys before the new ones are used: %v", err)
	}
	if rt := f.authenticated(t, next, e.ID); rt.Backend != "pkcs11" || !rt.Agreement.Equal(next.public.Agreement) {
		t.Errorf("the caller with the new keys = %+v", rt)
	}
	_, err = f.call(t, f.svc, old, e.ID)
	wantRefused(t, err, "the old keys after the new ones were used")
	f.Now = f.Now.Add(5 * time.Second)
	_, err = f.call(t, replica, old, e.ID)
	wantRefused(t, err, "the old keys on another replica after five seconds")
	if !strings.Contains(f.log.String(), "its proof is of a retired key") {
		t.Error("the log does not say that the key is retired")
	}
	rows := f.entries(t, audit.RuntimeRotated)
	if len(rows) != 1 || rows[0].TargetID != e.ID || rows[0].Detail != "nairobi, keys in pkcs11, generation 2" {
		t.Errorf("the audit entries = %+v", rows)
	}
}

// Verifies: USSD-031.
// The old keys end a day after the rotation when the new ones are never used,
// and a second rotation gives them no more time.
func TestRotate_Overlap_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	old, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	lost, next := newHolder(t, f.Now, workload), newHolder(t, f.Now, workload)
	if _, err := f.svc.Rotate(f.ctx, f.Owner, e.ID, lost.request(t, "vault", f.Now)); err != nil {
		t.Fatal(err)
	}
	f.Now = f.Now.Add(23 * time.Hour)
	if _, err := f.svc.Rotate(f.ctx, f.Owner, e.ID, next.request(t, "vault", f.Now)); err != nil {
		t.Fatal(err)
	}
	f.Now = f.Now.Add(time.Hour - time.Nanosecond)
	if _, err := f.call(t, f.svc, old, e.ID); err != nil {
		t.Errorf("the old keys before the day is over: %v", err)
	}
	f.Now = f.Now.Add(time.Nanosecond)
	_, err := f.call(t, f.svc, old, e.ID)
	wantRefused(t, err, "the old keys after a day")
	f.authenticated(t, lost, e.ID)
	f.authenticated(t, next, e.ID)
	_, err = f.call(t, f.svc, lost, e.ID)
	wantRefused(t, err, "the keys between, after the newest were used")
}

// Verifies: USSD-031, SEC-140.
// A revocation holds at once on its replica and within five seconds on the
// others, and is final.
func TestRevoke_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	replica := f.replica(t)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	for range 2 {
		if _, err := f.call(t, replica, h, e.ID); err != nil {
			t.Fatal(err)
		}
	}
	_, err := f.svc.Revoke(f.ctx, f.Owner, e.ID, "")
	wantCode(t, err, plxerr.InvalidFormat, "a revocation without a reason")
	_, err = f.svc.Revoke(f.ctx, f.Owner, e.ID, strings.Repeat("x", 501))
	wantCode(t, err, plxerr.LimitExceeded, "a long reason")
	got, err := f.svc.Revoke(f.ctx, f.Owner, e.ID, "the machine was stolen")
	if err != nil || got.Status != runtimes.StatusRevoked || !got.RevokedAt.Equal(f.Now) || got.RevokedReason != "the machine was stolen" || got.RevokedBy != "Admin" {
		t.Fatalf("a revoked runtime = %+v, %v", got, err)
	}
	_, err = f.call(t, f.svc, h, e.ID)
	wantRefused(t, err, "a call after the revocation")
	f.Now = f.Now.Add(5 * time.Second)
	_, err = f.call(t, replica, h, e.ID)
	wantRefused(t, err, "a call to another replica after five seconds")

	_, err = f.svc.Revoke(f.ctx, f.Owner, e.ID, "again")
	wantCode(t, err, plxerr.RevisionConflict, "a second revocation")
	_, err = f.svc.SetScopes(f.ctx, f.Owner, e.ID, []runtimes.Scope{f.everyApp()})
	wantCode(t, err, plxerr.RevisionConflict, "scopes of a revoked runtime")
	_, err = f.svc.Rotate(f.ctx, f.Owner, e.ID, newHolder(t, f.Now, workload).request(t, "vault", f.Now))
	wantCode(t, err, plxerr.RevisionConflict, "a rotation of a revoked runtime")
	rows := f.entries(t, audit.RuntimeRevoked)
	if len(rows) != 1 || rows[0].TargetID != e.ID || rows[0].Detail != "nairobi" {
		t.Errorf("the audit entries = %+v", rows)
	}
}

// Verifies: USSD-031.
// A runtime revoked while a replica still remembers it cannot bring new keys
// into use.
func TestRevoke_DuringRotation_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	replica := f.replica(t)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	next := newHolder(t, f.Now, workload)
	if _, err := f.svc.Rotate(f.ctx, f.Owner, e.ID, next.request(t, "vault", f.Now)); err != nil {
		t.Fatal(err)
	}
	for range 2 {
		if _, err := f.call(t, replica, h, e.ID); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := f.svc.Revoke(f.ctx, f.Owner, e.ID, "lost"); err != nil {
		t.Fatal(err)
	}
	_, err := f.call(t, replica, next, e.ID)
	wantRefused(t, err, "the first use of new keys after the revocation")
}

// Verifies: USSD-031.
// A runtime serves the apps in its scopes: one app, or every app of an
// organisation with those created later, and never one in the trash.
func TestScopes_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	owner, theirs := f.other(t)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	rt := f.authenticated(t, h, e.ID)
	if org, err := f.svc.Organization(f.ctx, rt, f.App); err != nil || org != f.Org {
		t.Errorf("the organisation of the app = %q, %v", org, err)
	}
	for name, app := range map[string]string{"another organisation's app": theirs, "an unknown app": f.NewID(t), "a key": "demo", "nothing": ""} {
		_, err := f.svc.Organization(f.ctx, rt, app)
		wantRefused(t, err, name)
	}
	if !rt.Serves(f.Org, f.App) || rt.Serves(f.Org, theirs) || rt.Serves(owner.OrganizationID, f.App) || rt.Serves(f.Org, "") || rt.Serves("", "") {
		t.Error("the runtime serves another app than its own")
	}

	if _, err := f.svc.SetScopes(f.ctx, f.Owner, e.ID, []runtimes.Scope{{OrganizationID: owner.OrganizationID}}); err != nil {
		t.Fatal(err)
	}
	rt = f.authenticated(t, h, e.ID)
	_, err := f.svc.Organization(f.ctx, rt, f.App)
	wantRefused(t, err, "an app after it was taken from the scopes")
	later, err := f.Tenancy.CreateApp(f.ctx, owner, "cards", "Cards")
	if err != nil {
		t.Fatal(err)
	}
	if org, err := f.svc.Organization(f.ctx, rt, later.ID); err != nil || org != owner.OrganizationID {
		t.Errorf("an app created later is of %q, %v", org, err)
	}
	if err := f.DB.InTx(f.ctx, storage.Tenant{OrganizationID: owner.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `UPDATE apps SET deleted_at = now() WHERE id = $1`, later.ID)
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	_, err = f.svc.Organization(f.ctx, rt, later.ID)
	wantRefused(t, err, "an app in the trash")
}

// Verifies: USSD-031.
// An app that is deleted for good leaves the scopes; it never widens them to
// its organisation.
func TestScopes_DeletedApp_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	owner, theirs := f.other(t)
	h, e := f.enrol(t, "nairobi", runtimeproof.BackendVault, f.app(), runtimes.Scope{OrganizationID: owner.OrganizationID, AppID: theirs})
	if err := f.DB.InTx(f.ctx, storage.Tenant{OrganizationID: owner.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		_, err := tx.Exec(ctx, `DELETE FROM apps WHERE id = $1`, theirs)
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	if rt := f.authenticated(t, h, e.ID); !reflect.DeepEqual(rt.Scopes, []runtimes.Scope{f.app()}) {
		t.Errorf("the scopes after the app was deleted = %v", rt.Scopes)
	}
}

// Verifies: USSD-031, SRV-022.
// The database shows the runtimes to the installation's transactions only: no
// organisation reads or writes them, not even one that a runtime serves.
func TestRowLevelSecurity_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	_, e := f.enrol(t, "nairobi", runtimeproof.BackendVault)
	tables := []string{"server_runtimes", "server_runtime_keys", "server_runtime_scopes"}
	for name, tenant := range map[string]storage.Tenant{
		"no tenant": {}, "the organisation": {OrganizationID: f.Org, UserID: f.Owner.UserID}, "the ussd scope": {OrganizationID: f.Org, Scope: storage.ScopeUSSD},
	} {
		for _, table := range tables {
			var n int
			var changed int64
			err := f.DB.InTx(f.ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
				if err := tx.QueryRow(ctx, `SELECT count(*) FROM `+table).Scan(&n); err != nil {
					return err //nolint:wrapcheck // a test
				}
				tag, err := tx.Exec(ctx, `DELETE FROM `+table)
				changed = tag.RowsAffected()
				return err //nolint:wrapcheck // a test
			})
			if err != nil || n != 0 || changed != 0 {
				t.Errorf("%s sees %d rows of %s and deletes %d, %v", name, n, table, changed, err)
			}
		}
		err := f.DB.InTx(f.ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
			_, err := tx.Exec(ctx, `INSERT INTO server_runtime_scopes (runtime_id, organization_id) VALUES ($1, $2)`, e.ID, f.Org)
			return err //nolint:wrapcheck // a test
		})
		if err == nil {
			t.Errorf("%s gave a runtime a scope", name)
		}
	}
	if got, err := f.svc.Get(f.ctx, f.Owner, e.ID); err != nil || !reflect.DeepEqual(got, e) {
		t.Errorf("the runtime afterwards = %+v, %v", got, err)
	}
}

// Verifies: USSD-031, USSD-033.
// The database role of the ussd role has no right on any of the tables.
func TestNoGrantToTheRole_USSD_031(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	err := f.DB.InTx(f.ctx, storage.Tenant{}, func(ctx context.Context, tx pgx.Tx) error {
		var exists bool
		if err := tx.QueryRow(ctx, `SELECT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'plux_ussd')`).Scan(&exists); err != nil || !exists {
			return err //nolint:wrapcheck // a test; without the role there is nothing to grant to
		}
		for _, table := range []string{"server_runtimes", "server_runtime_keys", "server_runtime_scopes", "text_channel_keys", "text_channel_key_deliveries", "server_runtime_content_keys"} {
			var may bool
			if err := tx.QueryRow(ctx, `SELECT has_any_column_privilege('plux_ussd', $1, 'SELECT, INSERT, UPDATE') OR has_table_privilege('plux_ussd', $1, 'DELETE')`, table).Scan(&may); err != nil {
				return err //nolint:wrapcheck // a test
			}
			if may {
				t.Errorf("plux_ussd may use %s", table)
			}
		}
		return nil
	})
	if err != nil {
		t.Fatal(err)
	}
}
