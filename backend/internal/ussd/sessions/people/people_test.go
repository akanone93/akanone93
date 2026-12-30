// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package people_test

import (
	"bytes"
	"context"
	"crypto/sha256"
	"crypto/x509"
	"encoding/json"
	"encoding/pem"
	"errors"
	"log/slog"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
	"time"

	connectrpc "connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	storagedelegate "github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions/people"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

const (
	number   = "+251911223344"
	pinCode  = "73519"
	proofKey = "0ZcOCORZNYy-DWpqq30jZyJGHTN0d2HglBV3uiguA4I"
)

// bank is what Plux has registered of an institution, its keys and the log.
type bank struct {
	auth    *delegatetest.Server
	storage *storagedelegate.Server

	mu sync.Mutex
	// authIs and storageIs change what is registered; nil leaves it.
	authIs, storageIs func(*registry.ServiceDelegate)
	noAuth            bool
	registryErr       error
	secretErr         error
	clientKey         string
	fetched           int
	keyID             string
	keys              map[string][]byte
	keyErr            error
	log               bytes.Buffer
}

func newBank(t *testing.T) *bank {
	t.Helper()
	server, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	server.SetAccount(number, delegatetest.Account{PIN: pinCode, UserID: "cust-8841", Locale: "en"})
	storage, err := storagedelegate.New(storagedelegate.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(storage.Close)
	return &bank{auth: server, storage: storage, keyID: "k1", keys: map[string][]byte{"k1": bytes.Repeat([]byte{1}, 32)}}
}

func registered(id string, l *delegatetest.Listener) registry.ServiceDelegate {
	return registry.ServiceDelegate{
		ID: id, Transport: registry.TransportHTTPS, Endpoint: l.Endpoint(), ServerRoots: string(l.RootPEM()),
		ClientCertificate: string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: l.ClientCertificate().Certificate[0]})), Version: 1,
	}
}

func (b *bank) AuthDelegate(context.Context, string, string) (registry.ServiceDelegate, bool, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	d := registered("auth", b.auth.Listener)
	if b.authIs != nil {
		b.authIs(&d)
	}
	return d, !b.noAuth, b.registryErr
}

func (b *bank) StorageDelegate(context.Context, string, string) (registry.ServiceDelegate, bool, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	d := registered("storage", b.storage.Listener)
	if b.storageIs != nil {
		b.storageIs(&d)
	}
	return d, !b.noAuth, b.registryErr
}

func (b *bank) SealingKey(context.Context, string, string) (registry.SealingKey, error) {
	return registry.SealingKey{ID: delegatetest.PINKeyID, Key: b.auth.PINKey()}, nil
}

func (*bank) Exceptions(context.Context, string, string) ([]registry.ActiveException, error) {
	return nil, nil
}

func (b *bank) SessionKey(context.Context, string, string) ([]byte, string, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.keys[b.keyID], b.keyID, b.keyErr
}

func (b *bank) OpenKey(_ context.Context, _, _, id string) ([]byte, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	key, ok := b.keys[id]
	if !ok {
		return nil, errors.New("no such key")
	}
	return key, nil
}

func (b *bank) ConnectionSecrets(_ context.Context, kind runtimepb.ConnectionKind, _ string) (map[string]string, int64, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.fetched++
	if b.secretErr != nil {
		return nil, 0, b.secretErr
	}
	if b.clientKey != "" {
		return map[string]string{registry.SecretClientKey: b.clientKey}, 1, nil
	}
	l := b.auth.Listener
	if kind == runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE {
		l = b.storage.Listener
	}
	der, err := x509.MarshalPKCS8PrivateKey(l.ClientCertificate().PrivateKey)
	if err != nil {
		return nil, 0, err
	}
	return map[string]string{registry.SecretClientKey: string(pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: der}))}, 1, nil
}

func (*bank) Record(context.Context, session.Record) error { return nil }

// Write takes the log.
func (b *bank) Write(p []byte) (int, error) {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.log.Write(p)
}

func (b *bank) logged() string {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.log.String()
}

func (b *bank) set(f func()) {
	b.mu.Lock()
	defer b.mu.Unlock()
	f()
}

// apiRole answers as the role that runs functions.
type apiRole struct {
	runtimepbconnect.UnimplementedRuntimeGatewayServiceHandler

	bank *bank

	mu    sync.Mutex
	calls []*runtimepb.CallDelegateRequest
}

func (a *apiRole) CallDelegate(ctx context.Context, q *connectrpc.Request[runtimepb.CallDelegateRequest]) (*connectrpc.Response[runtimepb.CallDelegateResponse], error) {
	a.mu.Lock()
	a.calls = append(a.calls, q.Msg)
	a.mu.Unlock()
	l := a.bank.auth.Listener
	if q.Msg.GetPurpose() == "storage" {
		l = a.bank.storage.Listener
	}
	client, err := l.Client(time.Minute)
	if err != nil {
		return nil, err
	}
	to, err := delegate.NewHTTPS(l.Endpoint(), client, 1<<20)
	if err != nil {
		return nil, err
	}
	var told struct{ Op string }
	if err := json.Unmarshal(q.Msg.GetRequest(), &told); err != nil {
		return nil, err
	}
	reply, err := to.Do(ctx, told.Op, q.Msg.GetRequest())
	if err != nil {
		return nil, err
	}
	return connectrpc.NewResponse(&runtimepb.CallDelegateResponse{Reply: reply}), nil
}

type prover struct{}

func (prover) Proof(context.Context, string, string, [sha256.Size]byte) (string, error) {
	return "proof", nil
}

type challenges struct{}

func (challenges) Challenge(context.Context, textrt.Transaction) (string, error) { return "ch-1", nil }

// rig is the people of a deployment with their institution.
type rig struct {
	*bank
	role    *apiRole
	options people.Options
	people  *people.People
}

func newRig(t *testing.T) *rig {
	t.Helper()
	b := newBank(t)
	role := &apiRole{bank: b}
	mux := http.NewServeMux()
	mux.Handle(runtimepbconnect.NewRuntimeGatewayServiceHandler(role))
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	functions, err := upstream.NewClient(upstream.ClientOptions{
		HTTP: &http.Client{Transport: srv.Client().Transport}, GatewayURL: "http://127.0.0.1:1", APIURL: srv.URL, RuntimeID: "runtime-1", Prover: prover{},
	})
	if err != nil {
		t.Fatal(err)
	}
	r := &rig{bank: b, role: role, options: people.Options{
		Registry: b, Keys: b, Functions: functions, Cache: cache.NewMemory(nil), Auditor: b,
		SIM: func(context.Context, string, string) (adapter.SIMSwap, error) {
			return adapter.SIMSwap{Known: true}, nil
		},
		Policy: httpx.Policy{AllowLoopback: true}, ProofKey: proofKey, Limits: limits.Defaults(),
		Log: slog.New(slog.NewTextHandler(b, nil)),
	}}
	if r.people, err = people.New(r.options); err != nil {
		t.Fatal(err)
	}
	return r
}

func step(name string) sessions.Step {
	return sessions.Step{
		Scope:  textchan.Scope{Organization: "org", App: "bank", Environment: "env", Session: name, Person: strings.Repeat("a", 64)},
		Number: number, Adapter: "sim", Serving: &release.Serving{Environment: "production"},
	}
}

func (r *rig) open(t *testing.T, s sessions.Step) *session.Identity {
	t.Helper()
	i, err := r.people.Open(t.Context(), s, challenges{})
	if err != nil {
		t.Fatal(err)
	}
	return i
}

func code(err error) plxerr.Code {
	c, _ := plxerr.CodeOf(err)
	return c
}

// A deployment that lacks a part is refused at start, not at the first call.
func TestNewRefusesAMissingPart(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	for name, drop := range map[string]func(*people.Options){
		"registry":  func(o *people.Options) { o.Registry = nil },
		"keys":      func(o *people.Options) { o.Keys = nil },
		"functions": func(o *people.Options) { o.Functions = nil },
		"SIM":       func(o *people.Options) { o.SIM = nil },
		"cache":     func(o *people.Options) { o.Cache = nil },
		"auditor":   func(o *people.Options) { o.Auditor = nil },
		"proof key": func(o *people.Options) { o.ProofKey = "" },
		"limits":    func(o *people.Options) { o.Limits = limits.Set{} },
	} {
		o := r.options
		drop(&o)
		if _, err := people.New(o); err == nil {
			t.Errorf("without %s: taken", name)
		}
	}
	o := r.options
	o.Now, o.Log, o.InApp = nil, nil, nil
	if _, err := people.New(o); err != nil {
		t.Errorf("without a clock and a log: %v", err)
	}
}

// A step that cannot be served opens nobody.
func TestOpenRefuses(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		step func(*sessions.Step)
		bank func(*bank)
	}{
		"no release":          {step: func(s *sessions.Step) { s.Serving = nil }},
		"no session key":      {bank: func(b *bank) { b.keyErr = errors.New("away") }},
		"an unnamed key":      {bank: func(b *bank) { b.keyID = "" }},
		"a name too long":     {bank: func(b *bank) { b.keyID = strings.Repeat("k", 256) }},
		"no registry":         {bank: func(b *bank) { b.registryErr = errors.New("away") }},
		"no number":           {step: func(s *sessions.Step) { s.Number = "" }},
		"no number's hash":    {step: func(s *sessions.Step) { s.Person = "" }},
		"a session unnamed":   {step: func(s *sessions.Step) { s.Session = "" }},
		"no key of the place": {step: func(s *sessions.Step) { s.Serving = &release.Serving{} }},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := newRig(t)
			s := step("s-1")
			if c.step != nil {
				c.step(&s)
			}
			if c.bank != nil {
				r.set(func() { c.bank(r.bank) })
			}
			if _, err := r.people.Open(t.Context(), s, challenges{}); err == nil {
				t.Error("opened")
			}
		})
	}
}

// Verifies: USSD-020.
//
// An institution with an endpoint, or whose delegate is a Plux Function, says
// who calls and takes their PIN.
func TestDelegateOfEitherKind_USSD_020(t *testing.T) {
	t.Parallel()
	for name, change := range map[string]func(*registry.ServiceDelegate){
		"https":    nil,
		"function": func(d *registry.ServiceDelegate) { d.Transport, d.Function = registry.TransportFunction, "bank.auth" },
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := newRig(t)
			r.authIs = change
			i := r.open(t, step("s-1"))
			if p := i.Identify(t.Context()); !p.Known || p.UserID != "cust-8841" {
				t.Fatalf("the person is known %t", p.Known)
			}
			if got, err := i.VerifyPIN(t.Context(), pinCode); err != nil || !got.Authenticated {
				t.Fatalf("the PIN: %v", err)
			}
			r.role.mu.Lock()
			defer r.role.mu.Unlock()
			if (change != nil) != (len(r.role.calls) == 2) {
				t.Errorf("the api role was called %d times", len(r.role.calls))
			}
			for _, q := range r.role.calls {
				if s := q.GetSession(); q.GetPurpose() != "auth" || s.GetAppId() != "bank" || s.GetEnvironmentId() != "env" || s.GetChannel() != "ussd" {
					t.Error("the function was not asked for this app and environment")
				}
			}
			if strings.Contains(r.logged(), pinCode) || strings.Contains(r.logged(), number[1:]) {
				t.Error("the log holds the number or the PIN")
			}
		})
	}
}

// Verifies: USSD-020, SEC-092.
//
// An app without a delegate, or with one that cannot be called, knows nobody:
// the menu opens, a PIN is refused and no log holds a secret.
func TestNoDelegateToCall_USSD_020(t *testing.T) {
	t.Parallel()
	const secret = "SECRET-CLIENT-KEY"
	for name, c := range map[string]struct {
		bank   func(*bank)
		logged bool
	}{
		"none":                 {bank: func(b *bank) { b.noAuth = true }},
		"an unknown kind":      {bank: func(b *bank) { b.authIs = func(d *registry.ServiceDelegate) { d.Transport = "carrier pigeon" } }, logged: true},
		"no secret":            {bank: func(b *bank) { b.secretErr = errors.New("away") }, logged: true},
		"a key that is no key": {bank: func(b *bank) { b.clientKey = secret }, logged: true},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := newRig(t)
			r.set(func() { c.bank(r.bank) })
			i := r.open(t, step("s-1"))
			if p := i.Identify(t.Context()); p.Known || p.UserID != "" {
				t.Error("somebody is known")
			}
			if got, err := i.VerifyPIN(t.Context(), pinCode); code(err) != plxerr.AuthDelegateFailed || got.Authenticated {
				t.Errorf("the PIN: %v", err)
			}
			if err := i.SetConsent(t.Context(), true); code(err) != plxerr.AuthDelegateFailed {
				t.Errorf("the consent: %v", err)
			}
			if c.logged != strings.Contains(r.logged(), "an auth delegate cannot be called") {
				t.Errorf("the operator is told: %t", !c.logged)
			}
			if strings.Contains(r.logged(), secret) || len(r.auth.Requests("identify")) != 0 {
				t.Error("the key is logged or the institution was called")
			}
		})
	}
}

// A function delegate needs a session to call for; without one nobody is known.
func TestFunctionDelegateWithoutASession(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.authIs = func(d *registry.ServiceDelegate) { d.Transport = registry.TransportFunction }
	s := step("s-1")
	s.App = ""
	if _, err := r.people.Storage(t.Context(), s); err != nil {
		t.Errorf("storage over https: %v", err)
	}
	r.storageIs = r.authIs
	if _, err := r.people.Storage(t.Context(), s); code(err) != plxerr.UserDataDelegateFailed {
		t.Errorf("a function without an app: %v", err)
	}
}

// A connection is kept until the delegate or a limit it was made with changes,
// so that a changed secret is read again.
func TestAConnectionIsKeptUntilItChanges(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	fetched := func(want int, s sessions.Step) {
		t.Helper()
		r.open(t, s)
		r.mu.Lock()
		defer r.mu.Unlock()
		if r.fetched != want {
			t.Errorf("the secret was read %d times, want %d", r.fetched, want)
		}
	}
	fetched(1, step("s-1"))
	fetched(1, step("s-2"))
	r.set(func() { r.authIs = func(d *registry.ServiceDelegate) { d.Version = 2 } })
	fetched(2, step("s-3"))
	s := step("s-4")
	var err error
	if s.Limits, err = limits.Defaults().Tighten(limits.UssdAPIBudget, limits.ScopeApp, 500); err != nil {
		t.Fatal(err)
	}
	fetched(3, s)
	fetched(3, s)
	if s.Limits, err = s.Limits.Tighten(limits.UssdDelegateResponseBytes, limits.ScopeInstallation, 2048); err != nil {
		t.Fatal(err)
	}
	fetched(4, s)
}

// Verifies: CHN-017, LIM-002.
//
// A limit an app tightens holds for the storage delegate that is already
// connected; one of the auth delegate changes nothing there.
func TestATightenedLimitReachesTheStorageDelegate_CHN_017(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	set := limits.Defaults()
	for i, c := range []struct {
		key   limits.Key
		value int64
		want  int
	}{
		{limits.UssdAPIBudget, 500, 1},
		{limits.UserDataDelegateTimeout, 1000, 2},
		{limits.UserDataDelegateResponseBytes, 1024, 3},
	} {
		s := step("s-1")
		if i == 0 {
			s.Limits = set
			if _, err := r.people.Storage(t.Context(), s); err != nil {
				t.Fatal(err)
			}
		}
		var err error
		if set, err = set.Tighten(c.key, limits.ScopeApp, c.value); err != nil {
			t.Fatal(err)
		}
		s.Limits = set
		if _, err := r.people.Storage(t.Context(), s); err != nil {
			t.Fatal(err)
		}
		r.mu.Lock()
		if r.fetched != c.want {
			t.Errorf("after %s the secret was read %d times, want %d", c.key, r.fetched, c.want)
		}
		r.mu.Unlock()
	}
}

// Verifies: CHN-017.
//
// The storage delegate of either kind keeps a record, for the app and
// environment of the step.
func TestStorageDelegate_CHN_017(t *testing.T) {
	t.Parallel()
	for name, change := range map[string]func(*registry.ServiceDelegate){
		"https": nil,
		"function": func(d *registry.ServiceDelegate) {
			d.Transport, d.Function = registry.TransportFunction, "bank.storage"
		},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := newRig(t)
			r.storageIs = change
			d, err := r.people.Storage(t.Context(), step("s-1"))
			if err != nil {
				t.Fatal(err)
			}
			if d.App != "bank" || d.EnvironmentID != "env" || d.Environment != "production" {
				t.Errorf("the delegate is for %s %s %s", d.App, d.EnvironmentID, d.Environment)
			}
			stores, err := userdata.NewDelegated(userdata.DelegatedOptions{
				Delegates: func(context.Context, string, string) ([]userdata.Delegate, error) { return []userdata.Delegate{d}, nil },
				Limits:    func(context.Context, string, string) (limits.Set, error) { return limits.Defaults(), nil },
			})
			if err != nil {
				t.Fatal(err)
			}
			store, err := stores.For(userdata.Scope{Organization: "org", App: "bank", Environment: "env", User: "cust-8841"})
			if err != nil {
				t.Fatal(err)
			}
			if _, err := store.Put(t.Context(), "notes", textrt.Record{Key: "a", Value: json.RawMessage(`"kept"`)}); err != nil {
				t.Fatal(err)
			}
			if got, err := store.Get(t.Context(), "notes", "a"); err != nil || string(got.Value) != `"kept"` {
				t.Errorf("the record is %s, %v", got.Value, err)
			}
		})
	}
}

// Verifies: CHN-017, SEC-092.
//
// Without a storage delegate that can be called the answer is PLX-5600, which
// repeats no secret.
func TestNoStorageDelegateToCall_CHN_017(t *testing.T) {
	t.Parallel()
	const secret = "SECRET-CLIENT-KEY"
	for name, c := range map[string]struct {
		bank func(*bank)
		step func(*sessions.Step)
		want plxerr.Code
	}{
		"none":                 {bank: func(b *bank) { b.noAuth = true }, want: plxerr.UserDataDelegateFailed},
		"no release":           {step: func(s *sessions.Step) { s.Serving = nil }, want: plxerr.UserDataDelegateFailed},
		"a key that is no key": {bank: func(b *bank) { b.clientKey = secret }, want: plxerr.UserDataDelegateFailed},
		"no registry":          {bank: func(b *bank) { b.registryErr = errors.New("away") }},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := newRig(t)
			s := step("s-1")
			if c.step != nil {
				c.step(&s)
			}
			if c.bank != nil {
				r.set(func() { c.bank(r.bank) })
			}
			d, err := r.people.Storage(t.Context(), s)
			if err == nil || code(err) != c.want || d.Transport != nil || strings.Contains(err.Error(), secret) {
				t.Errorf("got %v, want %v", err, c.want)
			}
		})
	}
}

// Verifies: CHN-012, SEC-092.
//
// What is kept of a person opens only for the same session of the same app and
// environment, also after the key was rotated, and shows nothing of them.
func TestSealedIdentity_CHN_012(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	first := r.open(t, step("s-1"))
	first.Identify(t.Context())
	kept, err := first.State()
	if err != nil {
		t.Fatal(err)
	}
	if bytes.Contains(kept, []byte("cust-8841")) || bytes.Contains(kept, []byte(number)) {
		t.Error("the state shows the person")
	}
	for name, change := range map[string]func(*sessions.Step){
		"another session":     func(s *sessions.Step) { s.Session = "s-2" },
		"another app":         func(s *sessions.Step) { s.App = "other" },
		"another environment": func(s *sessions.Step) { s.Environment = "other" },
	} {
		s := step("s-1")
		change(&s)
		if err := r.open(t, s).Restore(kept); code(err) != plxerr.TextSessionStateUnavailable {
			t.Errorf("%s: %v", name, err)
		}
	}
	changed := bytes.Clone(kept)
	changed[len(changed)-1] ^= 1
	unknown := bytes.Clone(kept)
	unknown[1] = 'x'
	for name, sealed := range map[string][]byte{
		"nothing": nil, "a length alone": {9}, "no nonce": kept[:5], "a changed text": changed, "an unknown key": unknown,
	} {
		if err := r.open(t, step("s-1")).Restore(sealed); code(err) != plxerr.TextSessionStateUnavailable {
			t.Errorf("%s: %v", name, err)
		}
	}
	r.set(func() { r.keyID, r.keys["k2"] = "k2", bytes.Repeat([]byte{2}, 32) })
	later := r.open(t, step("s-1"))
	if err := later.Restore(kept); err != nil || later.UserID() != "cust-8841" {
		t.Errorf("after a rotation: %v", err)
	}
	again, err := later.State()
	if err != nil || !bytes.HasPrefix(again, []byte("\x02k2")) {
		t.Errorf("the new state is not under the new key: %v", err)
	}
	// Each sealing draws its own nonce.
	if other, err := later.State(); err != nil || bytes.Equal(again, other) {
		t.Errorf("two sealings are the same: %v", err)
	}
}
