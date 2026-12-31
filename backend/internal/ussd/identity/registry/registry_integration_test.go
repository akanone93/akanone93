// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry_test

import (
	"context"
	"crypto/ecdh"
	"crypto/rand"
	"crypto/x509"
	"encoding/json"
	"encoding/pem"
	"errors"
	"fmt"
	"slices"
	"strings"
	"testing"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// The project's documents that the tests name.
const (
	pageGuard   = "01a0c450-6c00-7000-8000-000000000001"
	graphGuard  = "01a0c450-6c00-7000-8000-000000000002"
	plainPage   = "01a0c450-6c00-7000-8000-000000000003"
	sourceGuard = "01a0c450-6c00-7000-8000-000000000004"
	function    = "01a0c450-6c00-7000-8000-000000000005"
	al0Page     = "01a0c450-6c00-7000-8000-000000000006"
)

// production is the environment most tests work in.
const production = "production"

// drafts is a project with guards of each kind and two functions.
type drafts struct{}

// DraftFiles returns the project.
func (drafts) DraftFiles(context.Context, pgx.Tx, string) (fstest.MapFS, error) {
	file := func(s string) *fstest.MapFile { return &fstest.MapFile{Data: []byte(s)} }
	return fstest.MapFS{
		"plugins/pay/pages/send.page.json": file(`{"kind": "page", "id": "` + pageGuard + `", "security": {"requiresAssurance": "AL2"},
			"routeOptions": {"guards": [{"$graph": "` + graphGuard + `"}]}}`),
		"plugins/pay/pages/home.page.json": file(`{"kind": "page", "id": "` + plainPage + `"}`),
		"plugins/pay/pages/open.page.json": file(`{"kind": "page", "id": "` + al0Page + `", "security": {"requiresAssurance": "AL0"}}`),
		"plugins/pay/plugin.json":          file(`{"dataSources": [{"id": "` + sourceGuard + `", "kind": "rest", "requiresAssurance": "AL1"}]}`),
		"plugins/pay/broken.json":          file(`{"id": `),
		"functions/verify/function.json":   file(`{"kind": "function", "id": "` + function + `", "name": "auth.verify", "placement": "server"}`),
		"functions/local/function.json":    file(`{"kind": "function", "id": "x", "name": "auth.local", "placement": "device"}`),
	}, nil
}

// fixture is a world with the registry, a reader and an institution.
type fixture struct {
	*governancetest.World
	ctx    context.Context
	svc    *registry.Service
	engine *approval.Service
	bank   *delegatetest.Server
	app    registry.AppTarget
	// function is what a delegate that is a Plux Function does.
	function func(ctx context.Context, f registry.DelegateFunction, op string, request []byte) ([]byte, error)
}

// newFixture builds the world with the data-residency region ET; perApp
// tightens the number of exceptions when it is not zero.
func newFixture(t *testing.T, perApp int64) *fixture {
	t.Helper()
	w := governancetest.New(t)
	f := &fixture{World: w, ctx: context.Background(), app: registry.AppTarget{App: w.App, Environment: production}}
	var err error
	if f.engine, err = approval.New(approval.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Now: w.Clock}); err != nil {
		t.Fatal(err)
	}
	if f.bank, err = delegatetest.New(delegatetest.Options{}); err != nil {
		t.Fatal(err)
	}
	t.Cleanup(f.bank.Close)
	f.svc, err = registry.New(registry.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Approvals: f.engine, Drafts: drafts{}, ResidencyRegion: "ET", Now: w.Clock,
		Policy: httpx.Policy{AllowLoopback: true},
		Functions: func(to registry.DelegateFunction) delegate.Transport {
			return delegate.TransportFunc(func(ctx context.Context, op string, request []byte) ([]byte, error) {
				return f.function(ctx, to, op, request)
			})
		},
		Limits: func(ctx context.Context, tx pgx.Tx, org, _ string) (limits.Set, error) {
			set, err := w.Limits(ctx, tx, org)
			if err == nil && perApp > 0 {
				set, err = set.Tighten(limits.UssdExceptionsPerApp, limits.ScopeApp, perApp)
			}
			return set, err //nolint:wrapcheck // a test
		},
	})
	if err != nil {
		t.Fatal(err)
	}
	return f
}

// reader returns a reader with an empty memory.
func (f *fixture) reader(t *testing.T) *registry.Reader {
	t.Helper()
	r, err := registry.NewReader(f.DB, f.Clock)
	if err != nil {
		t.Fatal(err)
	}
	return r
}

// env is the identifier of the production environment.
func (f *fixture) env() string { return f.Envs[production] }

// settings are a delegate at the institution, switched off.
func (f *fixture) settings(t *testing.T) registry.DelegateSettings {
	t.Helper()
	pair := f.bank.ClientCertificate()
	key, err := x509.MarshalPKCS8PrivateKey(pair.PrivateKey)
	if err != nil {
		t.Fatal(err)
	}
	return registry.DelegateSettings{
		Transport: registry.TransportHTTPS, Endpoint: f.bank.Endpoint(), ServerRoots: string(f.bank.RootPEM()),
		ClientCertificate: string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: pair.Certificate[0]})),
		ClientKey:         string(pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: key})), Region: "ET",
	}
}

// put configures the auth delegate.
func (f *fixture) put(t *testing.T, in registry.DelegateSettings, version int64) registry.Delegate {
	t.Helper()
	d, err := f.svc.PutDelegate(f.ctx, f.Owner, f.app, registry.PurposeAuth, in, version)
	if err != nil {
		t.Fatal(err)
	}
	return d
}

// inService configures the institution's delegate and enables it.
func (f *fixture) inService(t *testing.T) registry.Delegate {
	t.Helper()
	in := f.settings(t)
	f.put(t, in, 0)
	d := f.addKey(t, registry.NewKey{Use: registry.UsePIN, KeyID: delegatetest.PINKeyID, PublicKey: f.bank.PINKey().Bytes()})
	in.Enabled, in.ClientKey = true, ""
	return f.put(t, in, d.Version)
}

// addKey registers a key.
func (f *fixture) addKey(t *testing.T, k registry.NewKey) registry.Delegate {
	t.Helper()
	d, err := f.svc.AddKey(f.ctx, f.Owner, f.app, k)
	if err != nil {
		t.Fatal(err)
	}
	return d
}

// point is the public half of a new key.
func point(t *testing.T) []byte {
	t.Helper()
	k, err := ecdh.P256().GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	return k.PublicKey().Bytes()
}

// other creates a second organisation and returns its owner.
func (f *fixture) other(t *testing.T) auth.Principal {
	t.Helper()
	o, err := f.Tenancy.CreateOrganization(f.ctx, f.Owner.Identity, "globex", "Globex")
	if err != nil {
		t.Fatal(err)
	}
	p, err := f.Auth.Resolve(f.ctx, f.Owner.Identity, o.ID)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

// stale is the owner without a recent confirmation of presence.
func (f *fixture) stale(t *testing.T) auth.Principal {
	t.Helper()
	o := f.Owner
	p, err := f.Auth.Resolve(f.ctx, auth.Identity{Kind: o.Kind, ID: o.ID, UserID: o.UserID, Display: o.Display, SecondFactor: true}, f.Org)
	if err != nil {
		t.Fatal(err)
	}
	return p
}

// texts reads a query of one text column for a tenant.
func (f *fixture) texts(t *testing.T, tenant storage.Tenant, sql string, args ...any) (out []string) {
	t.Helper()
	if err := f.DB.InTx(f.ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := tx.Query(ctx, sql, args...)
		if err != nil {
			return err //nolint:wrapcheck // a test
		}
		out, err = pgx.CollectRows(rows, pgx.RowTo[string])
		return err //nolint:wrapcheck // a test
	}); err != nil {
		t.Fatal(err)
	}
	return out
}

// database is every row the organisation sees, as text.
func (f *fixture) database(t *testing.T) string {
	t.Helper()
	tenant := storage.Tenant{OrganizationID: f.Org}
	var all strings.Builder
	tables := f.texts(t, tenant, `SELECT relname::text FROM pg_class WHERE relnamespace = current_schema()::regnamespace AND relkind = 'r'`)
	if !slices.Contains(tables, "audit_log") || !slices.Contains(tables, "ussd_delegate_secrets") {
		t.Fatal("the search would prove nothing")
	}
	for _, table := range tables {
		for _, row := range f.texts(t, tenant, `SELECT x::text FROM `+pgx.Identifier{table}.Sanitize()+` x`) { //nolint:misspell // pgx's own spelling
			all.WriteString(row)
		}
	}
	return all.String()
}

// wantCode checks the code of a refusal.
func wantCode(t *testing.T, err error, want plxerr.Code, what string) {
	t.Helper()
	if code, ok := plxerr.CodeOf(err); !ok || code != want {
		t.Fatalf("%s: %v, want %s", what, err, want)
	}
}

// Verifies: USSD-020, SEC-106.
// A delegate is configured, changed and removed by those who may, in their
// own organisation. It comes into service with a key and a certificate only,
// and the private key is in no row, answer or audit entry.
func TestDelegates_USSD_020(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	in := f.settings(t)
	secret := strings.Split(in.ClientKey, "\n")[1]
	put := func(p auth.Principal, in registry.DelegateSettings, version int64) error {
		_, err := f.svc.PutDelegate(f.ctx, p, f.app, registry.PurposeAuth, in, version)
		return err //nolint:wrapcheck // a test
	}
	on := in
	on.Enabled = true
	wantCode(t, put(f.Viewer, in, 0), plxerr.PermissionDenied, "a delegate by a viewer")
	wantCode(t, put(f.stale(t), in, 0), plxerr.StepUpRequired, "a delegate without a step-up")
	wantCode(t, put(f.Owner, on, 0), plxerr.PreconditionFailed, "a delegate in service without a key")
	wantCode(t, put(f.Owner, in, 1), plxerr.ResourceNotFound, "a change of no delegate")
	_, err := f.svc.GetDelegate(f.ctx, f.Viewer, f.app, registry.PurposeAuth)
	wantCode(t, err, plxerr.ResourceNotFound, "no delegate")

	d := f.put(t, in, 0)
	if d.Version != 1 || d.Enabled || !d.ClientKeySet || d.OutsideResidencyRegion || !d.CreatedAt.Equal(f.Now) {
		t.Errorf("the new delegate is version %d, enabled %v", d.Version, d.Enabled)
	}
	wantCode(t, put(f.Owner, in, 0), plxerr.RevisionConflict, "a second delegate of a purpose")
	f.addKey(t, registry.NewKey{Use: registry.UsePIN, KeyID: "pin-1", PublicKey: point(t)})
	bare := on
	bare.ClientCertificate, bare.ClientKey = "", ""
	wantCode(t, put(f.Owner, bare, 2), plxerr.PreconditionFailed, "a delegate in service without a certificate")
	wantCode(t, put(f.Owner, on, 1), plxerr.RevisionConflict, "a change of an old version")

	on.ClientKey, on.Region = "", "KE"
	if d = f.put(t, on, 2); !d.Enabled || !d.OutsideResidencyRegion || d.Version != 3 {
		t.Errorf("the delegate in service is version %d, enabled %v, outside %v", d.Version, d.Enabled, d.OutsideResidencyRegion)
	}
	m, err := f.svc.DelegateMaterial(f.ctx, d.ID)
	if err != nil || m.Organization != f.Org || m.App != f.App || m.Version != 3 || m.Secrets[registry.SecretClientKey] != in.ClientKey {
		t.Fatalf("the material does not hold the stored key: %v", err)
	}
	if said := fmt.Sprintf("%v %+v %#v %v", m, m, m, in); strings.Contains(said, secret) {
		t.Error("the material or the settings print the key")
	}
	next := on
	next.ClientCertificate += "\n"
	wantCode(t, put(f.Owner, next, 3), plxerr.InvalidFormat, "another certificate without its key")

	if entries := f.Audit(t, audit.USSDDelegateSet); len(entries) != 2 || entries[0].TargetID != d.ID ||
		entries[1].Detail != "auth in production: in service; changed region" {
		t.Errorf("the audit log has %+v", entries)
	}
	if strings.Contains(f.database(t), secret) || strings.Contains(fmt.Sprintf("%+v", d), secret) {
		t.Error("the private key is readable in the database or in an answer")
	}

	other := f.other(t)
	wantCode(t, put(other, in, 3), plxerr.ResourceNotFound, "a change by another organisation")
	_, err = f.svc.GetDelegate(f.ctx, other, f.app, registry.PurposeAuth)
	wantCode(t, err, plxerr.ResourceNotFound, "a look by another organisation")
	wantCode(t, f.svc.DeleteDelegate(f.ctx, f.Viewer, f.app, registry.PurposeAuth, 3), plxerr.PermissionDenied, "a deletion by a viewer")

	off := on
	off.Enabled = false
	f.put(t, off, 3)
	_, err = f.svc.DelegateMaterial(f.ctx, d.ID)
	wantCode(t, err, plxerr.PreconditionFailed, "the material of a delegate that is switched off")
	wantCode(t, f.svc.DeleteDelegate(f.ctx, f.Owner, f.app, registry.PurposeAuth, 3), plxerr.RevisionConflict, "a deletion of an old version")
	if err := f.svc.DeleteDelegate(f.ctx, f.Owner, f.app, registry.PurposeAuth, 4); err != nil {
		t.Fatal(err)
	}
	_, err = f.svc.DelegateMaterial(f.ctx, d.ID)
	wantCode(t, err, plxerr.ResourceNotFound, "the material of no delegate")
}

// Verifies: USSD-020, USSD-037.
// What could not work or would not be safe is refused before it is stored.
func TestDelegateSettings_USSD_020(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	// This one has the policy of an installation: public addresses only.
	strict, err := registry.New(registry.Options{
		DB: f.DB, Audit: f.Log, IDs: f.Gen, Crypter: f.Signer, Approvals: f.engine, Drafts: drafts{}, Now: f.Clock,
		Limits: func(ctx context.Context, tx pgx.Tx, org, _ string) (limits.Set, error) { return f.Limits(ctx, tx, org) },
	})
	if err != nil {
		t.Fatal(err)
	}
	bank := registry.DelegateSettings{Transport: registry.TransportHTTPS, Endpoint: "https://ussd.bank.example/plux"}
	for name, tc := range map[string]struct {
		change  func(*registry.DelegateSettings)
		purpose registry.Purpose
		want    plxerr.Code
	}{
		"an http endpoint":     {change: func(s *registry.DelegateSettings) { s.Endpoint = "http://ussd.bank.example/" }, want: plxerr.InvalidFormat},
		"no endpoint":          {change: func(s *registry.DelegateSettings) { s.Endpoint = "" }, want: plxerr.InvalidFormat},
		"a private endpoint":   {change: func(s *registry.DelegateSettings) { s.Endpoint = "https://10.0.0.7/plux" }, want: plxerr.InvalidFormat},
		"this machine":         {change: func(s *registry.DelegateSettings) { s.Endpoint = "https://localhost/plux" }, want: plxerr.InvalidFormat},
		"the cloud's metadata": {change: func(s *registry.DelegateSettings) { s.Endpoint = "https://169.254.169.254/plux" }, want: plxerr.InvalidFormat},
		"the metadata beside private addresses": {change: func(s *registry.DelegateSettings) {
			s.Endpoint, s.AllowPrivate = "https://100.100.100.200/plux", true
		}, want: plxerr.InvalidFormat},
		"a link-local address": {change: func(s *registry.DelegateSettings) {
			s.Endpoint, s.AllowPrivate = "https://169.254.169.254/plux", true
		}, want: plxerr.InvalidFormat},
		"a function at a private address": {change: func(s *registry.DelegateSettings) {
			*s = registry.DelegateSettings{Transport: registry.TransportFunction, Function: "auth.verify", AllowPrivate: true}
		}, want: plxerr.InvalidFormat},
		"credentials in the endpoint": {change: func(s *registry.DelegateSettings) { s.Endpoint = "https://a:b@ussd.bank.example/" }, want: plxerr.InvalidFormat},
		"a region that is none":       {change: func(s *registry.DelegateSettings) { s.Region = "Ethiopia" }, want: plxerr.InvalidFormat},
		"roots that are none":         {change: func(s *registry.DelegateSettings) { s.ServerRoots = "x" }, want: plxerr.InvalidFormat},
		"a key without a certificate": {change: func(s *registry.DelegateSettings) { s.ClientKey = "x" }, want: plxerr.InvalidFormat},
		"a certificate without a key": {change: func(s *registry.DelegateSettings) { s.ClientCertificate = "x" }, want: plxerr.InvalidFormat},
		"no transport":                {change: func(s *registry.DelegateSettings) { s.Transport = "" }, want: plxerr.InvalidEnumValue},
		"no purpose":                  {change: func(*registry.DelegateSettings) {}, purpose: "x", want: plxerr.InvalidEnumValue},
		"an endpoint and a function":  {change: func(s *registry.DelegateSettings) { s.Function = "auth.verify" }, want: plxerr.InvalidFormat},
		"an unknown function": {change: func(s *registry.DelegateSettings) {
			*s = registry.DelegateSettings{Transport: registry.TransportFunction, Function: "auth.none"}
		}, want: plxerr.ResourceNotFound},
		"a function on the device": {change: func(s *registry.DelegateSettings) {
			*s = registry.DelegateSettings{Transport: registry.TransportFunction, Function: "auth.local"}
		}, want: plxerr.PreconditionFailed},
	} {
		in, purpose := bank, registry.PurposeAuth
		tc.change(&in)
		if tc.purpose != "" {
			purpose = tc.purpose
		}
		_, err := strict.PutDelegate(f.ctx, f.Owner, f.app, purpose, in, 0)
		wantCode(t, err, tc.want, name)
	}
	d, err := strict.PutDelegate(f.ctx, f.Owner, f.app, registry.PurposeStorage, bank, 0)
	if err != nil || d.OutsideResidencyRegion {
		t.Errorf("an installation without a region warns, or: %v", err)
	}
	if d.AllowPrivate {
		t.Error("private addresses are allowed though nobody asked for them")
	}
	inside := bank
	inside.Endpoint, inside.AllowPrivate = "https://10.0.0.7/plux", true
	if d, err = strict.PutDelegate(f.ctx, f.Owner, f.app, registry.PurposeStorage, inside, d.Version); err != nil || !d.AllowPrivate {
		t.Errorf("a delegate on a private network: %v", err)
	}
	if got, err := strict.GetDelegate(f.ctx, f.Owner, f.app, registry.PurposeStorage); err != nil || !got.AllowPrivate {
		t.Errorf("the choice was not kept: %v", err)
	}
	inside.AllowPrivate = false
	_, err = strict.PutDelegate(f.ctx, f.Owner, f.app, registry.PurposeStorage, inside, d.Version)
	wantCode(t, err, plxerr.InvalidFormat, "a private endpoint whose permission is taken back")
	fn := registry.DelegateSettings{Transport: registry.TransportFunction, Function: "auth.verify"}
	if d := f.put(t, fn, 0); d.OutsideResidencyRegion {
		t.Error("a function of the installation is outside its region")
	}
	_, err = strict.TestDelegate(f.ctx, f.Owner, f.app, "+251911000001")
	wantCode(t, err, plxerr.PreconditionFailed, "a test call to a function without a runner")
}

// Verifies: USSD-020.
// Keys rotate with an overlap: a new one seals as soon as it is in use, the
// one before it stays valid to its end, and a delegate in service never loses
// the last key of a use.
func TestKeyRotation_USSD_020(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	first := f.inService(t).Keys[0]
	seals := func(want string) {
		t.Helper()
		k, err := f.reader(t).SealingKey(f.ctx, f.App, f.env())
		if err != nil || k.ID != want {
			t.Fatalf("PINs are sealed to %q, %v, want %s", k.ID, err, want)
		}
	}
	seals(delegatetest.PINKeyID)
	retire := func(id string, end time.Time) error {
		_, err := f.svc.RetireKey(f.ctx, f.Owner, f.app, id, end)
		return err //nolint:wrapcheck // a test
	}
	wantCode(t, retire(first.ID, time.Time{}), plxerr.PreconditionFailed, "the retirement of the last key")

	next := registry.NewKey{Use: registry.UsePIN, KeyID: "pin-2", PublicKey: point(t), NotBefore: f.Now.Add(time.Hour)}
	d := f.addKey(t, next)
	second := d.Keys[0]
	if second.KeyID != "pin-2" || len(d.Keys) != 2 {
		t.Fatalf("the newest key is %s of %d", second.KeyID, len(d.Keys))
	}
	seals(delegatetest.PINKeyID)
	wantCode(t, retire(first.ID, f.Now.Add(30*time.Minute)), plxerr.PreconditionFailed, "an end before the next key is in use")
	if err := retire(first.ID, f.Now.Add(2*time.Hour)); err != nil {
		t.Fatal(err)
	}
	wantCode(t, retire(first.ID, f.Now.Add(3*time.Hour)), plxerr.PreconditionFailed, "an end that is put off")
	wantCode(t, retire(second.ID, f.Now.Add(3*time.Hour)), plxerr.PreconditionFailed, "the retirement of the key that is left")
	f.Now = f.Now.Add(time.Hour)
	seals("pin-2")

	for name, k := range map[string]registry.NewKey{
		"the same key again": {Use: registry.UsePIN, KeyID: "pin-3", PublicKey: next.PublicKey}, "one key for both uses": {Use: registry.UseApproval, KeyID: "a", PublicKey: next.PublicKey},
		"the same name": {Use: registry.UsePIN, KeyID: "pin-2", PublicKey: point(t)},
	} {
		_, err := f.svc.AddKey(f.ctx, f.Owner, f.app, k)
		wantCode(t, err, plxerr.ResourceExists, name)
	}
	for name, k := range map[string]registry.NewKey{
		"no point": {Use: registry.UsePIN, KeyID: "x", PublicKey: make([]byte, 65)}, "no name": {Use: registry.UsePIN, PublicKey: point(t)},
	} {
		_, err := f.svc.AddKey(f.ctx, f.Owner, f.app, k)
		wantCode(t, err, plxerr.InvalidFormat, name)
	}
	_, err := f.svc.AddKey(f.ctx, f.Owner, f.app, registry.NewKey{Use: "x", KeyID: "x", PublicKey: point(t)})
	wantCode(t, err, plxerr.InvalidEnumValue, "a use that is none")
	_, err = f.svc.AddKey(f.ctx, f.Viewer, f.app, next)
	wantCode(t, err, plxerr.PermissionDenied, "a key by a viewer")
	_, err = f.svc.RetireKey(f.ctx, f.Viewer, f.app, first.ID, time.Time{})
	wantCode(t, err, plxerr.PermissionDenied, "a retirement by a viewer")

	f.addKey(t, registry.NewKey{Use: registry.UseApproval, KeyID: "approval-1", PublicKey: point(t)})
	f.addKey(t, registry.NewKey{Use: registry.UseApproval, KeyID: "approval-2", PublicKey: point(t)})
	keys, err := f.reader(t).ApprovalKeys(f.ctx, f.App, f.env())
	if err != nil || len(keys) != 2 || keys["approval-1"] == nil || keys["approval-2"] == nil {
		t.Errorf("%d keys verify approvals, %v", len(keys), err)
	}
	if a, r := f.Audit(t, audit.USSDInstitutionKeyAdded), f.Audit(t, audit.USSDInstitutionKeyRetired); len(a) != 4 || len(r) != 1 ||
		r[0].Detail != "pin key pin-1 in production at 2026-10-21T14:00:00Z" {
		t.Errorf("the audit log has %+v and %+v", a, r)
	}
}

// Verifies: USSD-020, STU-147.
// A test call says which step failed and nothing of what the institution
// replied. It carries no PIN anyone could read, and its number is kept
// nowhere.
func TestDelegateTestCall_USSD_020(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	const number, told = "+251911234567", "canary-reply"
	in := f.settings(t)
	f.put(t, in, 0) // it is switched off: a test comes before service
	call := func() registry.TestResult {
		t.Helper()
		r, err := f.svc.TestDelegate(f.ctx, f.Owner, f.app, number)
		if err != nil {
			t.Fatal(err)
		}
		return r
	}
	if r := call(); !r.OK || len(r.Steps) != 2 || !r.Steps[0].OK || !r.Steps[1].OK {
		t.Errorf("the test of a sound delegate says %+v", r)
	}
	f.bank.Script(delegate.OpIdentify, delegatetest.Status(500, told))
	if r := call(); r.OK || len(r.Steps) != 1 || r.Steps[0].Name != "identify" || !strings.Contains(r.Steps[0].Problem, "500") {
		t.Errorf("the test of a failing identify says %+v", r)
	}
	for name, body := range map[string]string{
		"no contract":  `{"v": 1, "outcome": "` + told + `"}`,
		"accepts it":   `{"v": 1, "outcome": "ok", "userId": "u", "token": "` + told + `", "expiresIn": 60}`,
		"no JSON":      told,
		"other people": `{"v": 2, "note": "` + told + `"}`,
	} {
		f.bank.Script(delegate.OpVerify, delegatetest.Body(body))
		r := call()
		if r.OK || len(r.Steps) != 2 || !r.Steps[0].OK || r.Steps[1].OK || r.Steps[1].Problem == "" {
			t.Errorf("%s: the test says %+v", name, r)
		}
		if strings.Contains(fmt.Sprintf("%+v", r), told) {
			t.Errorf("%s: the result repeats the reply", name)
		}
	}
	in.ServerRoots, in.ClientKey = "", ""
	f.put(t, in, 1)
	if r := call(); r.OK || len(r.Steps) != 1 {
		t.Errorf("the test of a server nobody trusts says %+v", r)
	}

	if strings.Contains(f.database(t), strings.TrimPrefix(number, "+")) {
		t.Error("the number of the test is in the database")
	}
	if entries := f.Audit(t, audit.USSDDelegateTested); len(entries) != 7 || entries[0].Detail != "production: every step succeeded" ||
		entries[1].Detail != "production: identify failed" {
		t.Errorf("the audit log has %+v", entries)
	}
	_, err := f.svc.TestDelegate(f.ctx, f.Viewer, f.app, number)
	wantCode(t, err, plxerr.PermissionDenied, "a test by a viewer")
	_, err = f.svc.TestDelegate(f.ctx, f.Owner, f.app, "0911234567")
	wantCode(t, err, plxerr.InvalidFormat, "a number without its country")
}

// Verifies: USSD-020, STU-147.
// The test call of a delegate that is a Plux Function takes the same steps. The
// function runs for the app and the environment by their identifiers and is
// told the environment by its key, as in a session, within the time a session
// gives it.
func TestDelegateTestCallToAFunction_STU_147(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	const number, told = "+251911234567", "canary-reply"
	f.put(t, registry.DelegateSettings{Transport: registry.TransportFunction, Function: "auth.verify"}, 0)
	client, err := f.bank.Client(time.Minute)
	if err != nil {
		t.Fatal(err)
	}
	bank, err := delegate.NewHTTPS(f.bank.Endpoint(), client, 1<<16)
	if err != nil {
		t.Fatal(err)
	}
	answer := func(ctx context.Context, to registry.DelegateFunction, op string, request []byte) ([]byte, error) {
		var r delegate.WireRequest
		if err := json.Unmarshal(request, &r); err != nil {
			t.Error("the function got no request of the contract")
		}
		if want := (registry.DelegateFunction{Organization: f.Org, App: f.App, Environment: f.env(), Name: "auth.verify"}); to != want {
			t.Errorf("the call is for %+v, want %+v", to, want)
		}
		if r.Op != op || r.App != f.App || r.Environment != production {
			t.Errorf("the function is told the operation %q in the environment %q", r.Op, r.Environment)
		}
		if at, ok := ctx.Deadline(); !ok || time.Until(at) > time.Duration(limits.Defaults().Get(limits.UssdAPIBudget))*time.Millisecond {
			t.Error("the function has more time than in a session")
		}
		return bank.Do(ctx, op, request)
	}
	call := func() registry.TestResult {
		t.Helper()
		r, err := f.svc.TestDelegate(f.ctx, f.Owner, f.app, number)
		if err != nil {
			t.Fatal(err)
		}
		return r
	}
	f.function = answer
	if r := call(); !r.OK || len(r.Steps) != 2 || !r.Steps[0].OK || !r.Steps[1].OK {
		t.Errorf("the test of a sound function says %+v", r)
	}
	f.function = func(ctx context.Context, to registry.DelegateFunction, op string, request []byte) ([]byte, error) {
		if op == delegate.OpVerify {
			return []byte(`{"v": 1, "outcome": "` + told + `"}`), nil
		}
		return answer(ctx, to, op, request)
	}
	if r := call(); r.OK || len(r.Steps) != 2 || r.Steps[1].OK || r.Steps[1].Problem == "" || strings.Contains(fmt.Sprintf("%+v", r), told) {
		t.Error("the test of a function that breaks the contract passed, or repeats the reply")
	}
	f.function = func(context.Context, registry.DelegateFunction, string, []byte) ([]byte, error) {
		return nil, errors.New("the function could not be run (PLX-7001)")
	}
	if r := call(); r.OK || len(r.Steps) != 1 || !strings.Contains(r.Steps[0].Problem, "PLX-7001") {
		t.Errorf("the test of a function that fails says %+v", r)
	}
	if strings.Contains(f.database(t), strings.TrimPrefix(number, "+")) {
		t.Error("the number of the test is in the database")
	}
	if entries := f.Audit(t, audit.USSDDelegateTested); len(entries) != 3 {
		t.Errorf("the audit log has %d tests, want 3", len(entries))
	}
}
