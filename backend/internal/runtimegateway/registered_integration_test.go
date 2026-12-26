// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway_test

import (
	"context"
	"crypto/ecdsa"
	"crypto/x509"
	"encoding/pem"
	"net/http"
	"sync/atomic"
	"testing"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/governancetest"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimegateway"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	identities "github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// guardedPage is a page of the app that needs more than a session has.
const guardedPage = "01a0c450-6c00-7000-8000-000000000001"

// drafts is a project with one guarded page.
type drafts struct{}

func (drafts) DraftFiles(context.Context, pgx.Tx, string) (fstest.MapFS, error) {
	return fstest.MapFS{"plugins/pay/pages/send.page.json": {
		Data: []byte(`{"kind": "page", "id": "` + guardedPage + `", "security": {"requiresAssurance": "AL2"}}`),
	}}, nil
}

// registered is a rig whose gateway reads what an app of a database has
// registered.
type registered struct {
	*rig
	world  *governancetest.World
	svc    *identities.Service
	engine *approval.Service
	target identities.AppTarget
	// ahead is how far the reader's clock is before the real one, which tokens
	// and proofs are bound to.
	ahead atomic.Int64
}

func newRegistered(t *testing.T, only bool) *registered {
	t.Helper()
	r := &registered{world: governancetest.New(t)}
	w := r.world
	w.Now = time.Now()
	r.target = identities.AppTarget{App: w.App, Environment: "production"}
	var err error
	if r.engine, err = approval.New(approval.Options{DB: w.DB, Audit: w.Log, IDs: w.Gen, Now: w.Clock}); err != nil {
		t.Fatal(err)
	}
	if r.svc, err = identities.New(identities.Options{
		DB: w.DB, Audit: w.Log, IDs: w.Gen, Crypter: w.Signer, Approvals: r.engine, Drafts: drafts{}, ResidencyRegion: "ET", Now: w.Clock,
		Policy: httpx.Policy{AllowLoopback: true},
		Limits: func(ctx context.Context, tx pgx.Tx, org, _ string) (limits.Set, error) { return w.Limits(ctx, tx, org) },
	}); err != nil {
		t.Fatal(err)
	}
	reader, err := identities.NewReader(w.DB, func() time.Time { return time.Now().Add(time.Duration(r.ahead.Load())) })
	if err != nil {
		t.Fatal(err)
	}
	r.rig = newRig(t, func(g *rig, _ *runtimegateway.Options) {
		g.policy.ExceptionOnly = only
		g.registry.org, g.registry.app, g.registry.env = w.Org, w.App, w.Envs["production"]
		g.exceptions, g.approvals = runtimegateway.Registered{Reader: reader}, runtimegateway.Registered{Reader: reader}
	})
	return r
}

// forget lets the time pass that the reader serves what it has read.
func (r *registered) forget() { r.ahead.Add(int64(time.Minute)) }

// institution registers the auth delegate of the app, in service.
func (r *registered) institution() {
	r.t.Helper()
	bank, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		r.t.Fatal(err)
	}
	r.t.Cleanup(bank.Close)
	pair := bank.ClientCertificate()
	key, err := x509.MarshalPKCS8PrivateKey(pair.PrivateKey)
	if err != nil {
		r.t.Fatal(err)
	}
	in := identities.DelegateSettings{
		Transport: identities.TransportHTTPS, Endpoint: bank.Endpoint(), ServerRoots: string(bank.RootPEM()), Region: "ET",
		ClientCertificate: string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: pair.Certificate[0]})),
		ClientKey:         string(pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: key})),
	}
	if _, err := r.svc.PutDelegate(r.t.Context(), r.world.Owner, r.target, identities.PurposeAuth, in, 0); err != nil {
		r.t.Fatal(err)
	}
	d := r.addKey(identities.UsePIN, delegatetest.PINKeyID, bank.PINKey().Bytes())
	in.Enabled, in.ClientKey = true, ""
	if _, err := r.svc.PutDelegate(r.t.Context(), r.world.Owner, r.target, identities.PurposeAuth, in, d.Version); err != nil {
		r.t.Fatal(err)
	}
}

func (r *registered) addKey(use identities.KeyUse, name string, point []byte) identities.Delegate {
	r.t.Helper()
	d, err := r.svc.AddKey(r.t.Context(), r.world.Owner, r.target, identities.NewKey{Use: use, KeyID: name, PublicKey: point})
	if err != nil {
		r.t.Fatal(err)
	}
	return d
}

// addApprover registers the public half of a key the institution approves with.
func (r *registered) addApprover(name string, key *ecdsa.PrivateKey) {
	r.t.Helper()
	point, err := key.PublicKey.Bytes()
	if err != nil {
		r.t.Fatal(err)
	}
	r.addKey(identities.UseApproval, name, point)
}

// The institution's approval of a transaction counts when it is signed with a
// key the app has registered: not with one it never registered, whatever name
// that goes by, nor with one that was retired.
//
// Verifies: USSD-020, USSD-027.
func TestRegisteredApprovalKeys_USSD_020(t *testing.T) {
	t.Parallel()
	r := newRegistered(t, false)
	h := r.host(r.signedIn(), nil)
	summary := []byte(`{"amount":"50.00","currency":"GHS","payee":"P-1"}`)
	open := func() (string, error) {
		return h.Challenge(t.Context(), textrt.Transaction{DataSource: "bank", Operation: "transfer", Summary: summary})
	}
	pay := func(key *ecdsa.PrivateKey, name string) error {
		t.Helper()
		id, err := open()
		if err != nil {
			t.Fatal(err)
		}
		_, err = h.Call(t.Context(), textrt.Call{
			DataSource: "bank", Operation: "transfer", Method: http.MethodPost, Path: "/transfers", Approval: r.approveWith(key, name, id, summary),
			Header: map[string]string{"Content-Type": "application/json"}, Body: []byte(`{"amount":"50.00","currency":"GHS","to":"P-1"}`),
		})
		return err
	}
	if _, err := open(); code(err) != plxerr.PreconditionFailed {
		t.Errorf("a challenge that no key could answer: %v", err)
	}
	r.institution()
	first, second := newKey(t), newKey(t)
	r.addApprover("first", first)
	r.forget()
	if err := pay(first, "first"); err != nil {
		t.Errorf("a registered key: %v", err)
	}
	for name, signed := range map[string]string{"a foreign key": "foreign", "a foreign key under a registered name": "first"} {
		if err := pay(newKey(t), signed); code(err) != plxerr.USSDApprovalInvalid {
			t.Errorf("%s: %v", name, err)
		}
	}

	r.addApprover("second", second)
	d, err := r.svc.GetDelegate(t.Context(), r.world.Owner, r.target, identities.PurposeAuth)
	if err != nil {
		t.Fatal(err)
	}
	for _, k := range d.Keys {
		if k.KeyID == "first" {
			if _, err := r.svc.RetireKey(t.Context(), r.world.Owner, r.target, k.ID, time.Time{}); err != nil {
				t.Fatal(err)
			}
		}
	}
	r.forget()
	if err := pay(first, "first"); code(err) != plxerr.USSDApprovalInvalid {
		t.Errorf("a retired key: %v", err)
	}
	if err := pay(second, "second"); err != nil {
		t.Errorf("the next key: %v", err)
	}
	if n := len(r.received()); n != 2 {
		t.Errorf("the upstream received %d transactions, want the two that were approved", n)
	}
}

// except has an exception for an environment approved and returns its ID.
func (r *registered) except(environment string, guards []string, end time.Duration) string {
	r.t.Helper()
	e, err := r.svc.RequestException(r.t.Context(), r.world.Owner, identities.ExceptionRequest{
		App: identities.AppTarget{App: r.world.App, Environment: environment}, Channel: identities.ChannelUSSD, Guards: guards,
		Factors: []identities.Factor{identities.FactorSIM, identities.FactorPIN}, Reason: "customers without a phone", ExpiresAt: r.world.Now.Add(end),
	})
	if err != nil {
		r.t.Fatal(err)
	}
	return e.ID
}

// approveAll has somebody else approve what was requested.
func (r *registered) approveAll() {
	r.t.Helper()
	for _, environment := range []string{"development", "production"} {
		all, err := r.svc.ListExceptions(r.t.Context(), r.world.Owner, identities.AppTarget{App: r.world.App, Environment: environment}, storage.Cursor{}, 100)
		if err != nil {
			r.t.Fatal(err)
		}
		for _, e := range all {
			if _, err := r.engine.Decide(r.t.Context(), r.world.Reviewer, r.world.App, e.ApprovalRequest, approval.DecisionApprove, "seen"); err != nil {
				r.t.Fatal(err)
			}
		}
	}
	if _, err := r.svc.Settle(r.t.Context(), r.world.Org); err != nil {
		r.t.Fatal(err)
	}
}

// Under a policy that shuts the channel, an exception lets a session in only
// when it is approved, for the session's app, environment and whole app, with
// every factor it names verified, and until it ends or is revoked.
//
// Verifies: USSD-026.
func TestRegisteredExceptions_USSD_026(t *testing.T) {
	t.Parallel()
	r := newRegistered(t, true)
	const day = 24 * time.Hour
	whole, short := r.except("production", nil, 30*day), r.except("production", nil, time.Hour)
	elsewhere, page := r.except("development", nil, 30*day), r.except("production", []string{guardedPage}, 30*day)
	r.approveAll()
	pending := r.except("production", nil, 30*day)

	call := func(exception string, factors ...string) error {
		evidence := r.signedIn()
		evidence.ExceptionID, evidence.Factors = exception, factors
		_, err := r.host(evidence, nil).Call(t.Context(), balance())
		return err
	}
	all := []string{gateway.FactorSIM, gateway.FactorPIN}
	for _, tc := range []struct {
		name, exception string
		factors         []string
		want            plxerr.Code
	}{
		{"in force", whole, all, 0},
		{"another one in force", short, all, 0},
		{"none", "", all, plxerr.ChannelNotAllowed},
		{"of another environment", elsewhere, all, plxerr.ChannelNotAllowed},
		{"for one page", page, all, plxerr.ChannelNotAllowed},
		{"not approved", pending, all, plxerr.ChannelNotAllowed},
		{"without the PIN", whole, all[:1], plxerr.ExceptionFactorsMissing},
		{"without the SIM", whole, all[1:], plxerr.ExceptionFactorsMissing},
	} {
		if err := call(tc.exception, tc.factors...); code(err) != tc.want || (tc.want == 0 && err != nil) {
			t.Errorf("%s: %v, want %v", tc.name, err, tc.want)
		}
	}
	second, err := r.world.Tenancy.CreateApp(t.Context(), r.world.Owner, "second", "Second")
	if err != nil {
		t.Fatal(err)
	}
	r.registry.app = second.ID
	if err := call(whole, all...); code(err) != plxerr.ChannelNotAllowed {
		t.Errorf("of another app: %v", err)
	}
	r.registry.app = r.world.App
	if n := len(r.received()); n != 2 {
		t.Errorf("the upstream received %d calls, want two", n)
	}

	// Its end counts at that moment, also while the reader remembers it.
	r.ahead.Store(int64(time.Hour + time.Minute))
	if err := call(short, all...); code(err) != plxerr.ChannelNotAllowed {
		t.Errorf("after its end: %v", err)
	}
	if err := call(whole, all...); err != nil {
		t.Errorf("one that lasts longer: %v", err)
	}
	if _, err := r.svc.RevokeException(t.Context(), r.world.Owner, r.target, whole, "no longer needed"); err != nil {
		t.Fatal(err)
	}
	r.forget()
	if err := call(whole, all...); code(err) != plxerr.ChannelNotAllowed {
		t.Errorf("after it was revoked: %v", err)
	}
}
