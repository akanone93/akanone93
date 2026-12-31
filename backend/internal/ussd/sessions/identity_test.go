// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"context"
	"crypto/sha256"
	"crypto/x509"
	"encoding/json"
	"encoding/pem"
	"errors"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	storagedelegate "github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions/people"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

const (
	goodPIN  = "73519"
	wrongPIN = "90462"
	proofKey = "0ZcOCORZNYy-DWpqq30jZyJGHTN0d2HglBV3uiguA4I"
)

// institution is a bank with the reference delegate, the gateway in front of
// its systems, and what Plux has registered of it.
type institution struct {
	server *delegatetest.Server
	// storage keeps the records of its customers, where it does.
	storage *storagedelegate.Server

	mu         sync.Mutex
	none       bool
	exceptions []registry.ActiveException
	swap       adapter.SIMSwap
	records    []session.Record
	evidence   []upstream.Evidence
	calls      []textrt.Call
	// refuse is what the gateway says to the next call.
	refuse error

	// functions says that its delegates are Plux Functions, which the api role
	// runs.
	functions *functionRole

	// people is the identity part of the last instance.
	people *people.People
}

func (b *institution) AuthDelegate(context.Context, string, string) (registry.ServiceDelegate, bool, error) {
	return b.registered("auth", b.server.Listener), !b.none, nil
}

func (b *institution) StorageDelegate(context.Context, string, string) (registry.ServiceDelegate, bool, error) {
	if b.storage == nil {
		return registry.ServiceDelegate{}, false, nil
	}
	return b.registered("storage", b.storage.Listener), true, nil
}

// registered is a delegate as Plux has it.
func (b *institution) registered(id string, l *delegatetest.Listener) registry.ServiceDelegate {
	if b.functions.serve {
		return registry.ServiceDelegate{ID: id, Transport: registry.TransportFunction, Function: "bank." + id, Version: 1}
	}
	return registry.ServiceDelegate{
		ID: id, Transport: registry.TransportHTTPS, Endpoint: l.Endpoint(), ServerRoots: string(l.RootPEM()),
		ClientCertificate: string(pem.EncodeToMemory(&pem.Block{Type: "CERTIFICATE", Bytes: l.ClientCertificate().Certificate[0]})), Version: 1,
	}
}

func (b *institution) SealingKey(context.Context, string, string) (registry.SealingKey, error) {
	return registry.SealingKey{ID: delegatetest.PINKeyID, Key: b.server.PINKey()}, nil
}

func (b *institution) Exceptions(context.Context, string, string) ([]registry.ActiveException, error) {
	return b.exceptions, nil
}

func (b *institution) Record(_ context.Context, r session.Record) error {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.records = append(b.records, r)
	return nil
}

func (b *institution) events() []string {
	b.mu.Lock()
	defer b.mu.Unlock()
	var out []string
	for _, r := range b.records {
		out = append(out, strings.TrimPrefix(string(r.Event), "ussd."))
	}
	return out
}

// secrets are the keys of the apps with the secrets of the delegates.
type secrets struct {
	keys

	bank *institution
}

func (s secrets) ConnectionSecrets(_ context.Context, kind runtimepb.ConnectionKind, _ string) (map[string]string, int64, error) {
	l := s.bank.server.Listener
	if kind == runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE {
		l = s.bank.storage.Listener
	}
	der, err := x509.MarshalPKCS8PrivateKey(l.ClientCertificate().PrivateKey)
	if err != nil {
		return nil, 0, err
	}
	return map[string]string{registry.SecretClientKey: string(pem.EncodeToMemory(&pem.Block{Type: "PRIVATE KEY", Bytes: der}))}, 1, nil
}

// gateway answers the calls of a session.
type gateway struct {
	bank *institution
	s    upstream.Session
}

func (g gateway) Call(ctx context.Context, c textrt.Call) (textrt.Response, error) {
	e, err := g.s.Evidence(ctx)
	if err != nil {
		return textrt.Response{}, err
	}
	g.bank.mu.Lock()
	defer g.bank.mu.Unlock()
	g.bank.evidence, g.bank.calls = append(g.bank.evidence, e), append(g.bank.calls, c)
	if err := g.bank.refuse; err != nil && c.Approval != nil {
		return textrt.Response{}, err
	}
	return textrt.Response{Status: 200, Body: []byte(`{"ref": "r-1"}`)}, nil
}

func (gateway) Invoke(context.Context, textrt.Invocation) (json.RawMessage, error) {
	return nil, errors.New("no function")
}

func (g gateway) Challenge(context.Context, textrt.Transaction) (string, error) {
	g.bank.mu.Lock()
	defer g.bank.mu.Unlock()
	return "ch-" + strconv.Itoa(len(g.bank.records)), nil
}

func (g gateway) ContentChallenge(ctx context.Context, t textrt.Transaction) (string, []byte, error) {
	id, err := g.Challenge(ctx, t)
	sum := sha256.Sum256(append([]byte(id), t.Summary...))
	return id, sum[:], err
}

// withInstitution gives the rig a bank with one customer, the caller.
func withInstitution(t *testing.T) (*institution, func(*sessions.Options)) {
	t.Helper()
	server, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	server.SetAccount(number, delegatetest.Account{PIN: goodPIN, UserID: "cust-8841", Locale: "en", User: map[string]any{"tier": 2}})
	b := &institution{server: server, swap: adapter.SIMSwap{Known: true}}
	b.functions = &functionRole{t: t, bank: b}
	functions := b.functions.client(t)
	shared := cache.NewMemory(nil)
	return b, func(o *sessions.Options) {
		who, err := people.New(people.Options{
			Registry: b, Keys: secrets{bank: b}, Functions: functions, Cache: shared, Auditor: b, Policy: httpx.Policy{AllowLoopback: true}, ProofKey: proofKey,
			SIM:    func(context.Context, string, string) (adapter.SIMSwap, error) { return b.swap, nil },
			Limits: o.Limits, Log: o.Log,
		})
		if err != nil {
			t.Fatal(err)
		}
		o.Parts.People, b.people = who, who
		o.Parts.Upstream = func(s upstream.Session) (sessions.Calls, error) { return gateway{bank: b, s: s}, nil }
	}
}

// Verifies: USSD-020, USSD-022, CHN-012, CHN-021.
//
// The institution says who calls, the person signs in with their PIN, and a
// call carries the token and the factors, whichever instance has the step.
// The PIN is nowhere afterwards.
func TestSignIn_USSD_020(t *testing.T) {
	t.Parallel()
	bank, option := withInstitution(t)
	r := newRig(t, option)
	r.dial("*847#").choose("Vault").sees("Tier 2", "nothing")
	r.choose("Sign in").sees("To open the vault")
	r.types(wrongPIN).sees("Attempts left")
	r.types(goodPIN).sees("signed in", "!not signed in")
	r.choose("Pay").sees("5.00 ETB", "Plux")
	r.types(goodPIN).sees("paid r-1")
	last := bank.evidence[len(bank.evidence)-1]
	if last.Token.Reveal() == "" || !slices.Equal(last.Factors, []string{"sim", "pin"}) || last.SIMUnknown {
		t.Errorf("the gateway got the factors %v, SIM unknown %t", last.Factors, last.SIMUnknown)
	}
	if a := bank.calls[len(bank.calls)-1].Approval; a == nil || a.ChallengeID == "" {
		t.Error("the payment was not approved")
	}
	if got, want := bank.events(), []string{"pin_failed", "pin_verified", "pin_verified", "sensitive_action_approved"}; !slices.Equal(got, want) {
		t.Errorf("the log has %v, want %v", got, want)
	}
	r.silent(number, goodPIN, wrongPIN, last.Token.Reveal(), "cust-8841")
}

// Verifies: USSD-025.
//
// A transaction the gateway refused did not happen and does not count for the
// day; one that nobody answered for does.
func TestARefusedPaymentDoesNotCount_USSD_025(t *testing.T) {
	t.Parallel()
	bank, option := withInstitution(t)
	r := newRig(t, option)
	pay := func(want string) {
		t.Helper()
		r.dial("*847#").choose("Vault").choose("Sign in").types(goodPIN)
		r.choose("Pay").types(goodPIN).sees(want)
	}
	bank.refuse = plxerr.New(plxerr.USSDApprovalInvalid, "no")
	for range 3 {
		pay("not paid")
	}
	if n := slices.Index(bank.events(), "sensitive_action_withdrawn"); n < 0 {
		t.Error("the log does not say that the payment did not happen")
	}
	bank.refuse = nil
	pay("paid r-1")
	bank.refuse = plxerr.New(plxerr.GatewayUpstreamFailed, "no answer")
	pay("not paid")
	bank.refuse = nil
	pay("not paid") // The app allows two a day.
}

// Verifies: CHN-014, USSD-025.
//
// A gateway may give the next session the identifier of the last one, such as
// the caller's number. The same payment in both is two payments: they do not
// share an idempotency key.
func TestTheNextSessionPaysAgain_CHN_014(t *testing.T) {
	t.Parallel()
	bank, option := withInstitution(t)
	r := newRig(t, option)
	for range 2 {
		event := func(kind adapter.EventKind, text string) {
			t.Helper()
			var err error
			if r.now, err = r.HandleUSSD(t.Context(), adapter.Event{Kind: kind, Adapter: "gateway", Session: "same", MSISDN: number, ShortCode: "847", Text: text}); err != nil {
				t.Fatal(err)
			}
		}
		event(adapter.EventBegin, "")
		for _, x := range []string{"Vault", "Sign in", goodPIN, "Pay", goodPIN} {
			if m := regexp.MustCompile(`(?m)^(\d+)\W+` + x + `$`).FindStringSubmatch(r.now.Text); m != nil {
				x = m[1]
			}
			event(adapter.EventContinue, x)
		}
		r.sees("paid r-1")
		event(adapter.EventEnd, "")
	}
	seen := map[string]int{}
	for _, c := range bank.calls {
		if c.Approval != nil {
			seen[c.IdempotencyKey]++
		}
	}
	if len(seen) != 2 || seen[""] != 0 {
		t.Errorf("two payments were made under %d idempotency keys", len(seen))
	}
}

// Verifies: USSD-020, USSD-026.
//
// An app without an auth delegate, or with one that does not answer, shows
// its pages to a stranger, who cannot sign in.
func TestNobodyIsKnown_USSD_020(t *testing.T) {
	t.Parallel()
	bank, option := withInstitution(t)
	r := newRig(t, option)
	bank.none = true
	r.dial("*847#").choose("Vault").sees("Tier 0")
	r.choose("Sign in").types(goodPIN).sees("not signed in")
	bank.none = false
	bank.server.Script(delegate.OpIdentify, delegatetest.Status(500, "SECRET"))
	r.dial("*847#").choose("Vault").sees("Tier 0", "!SECRET")
	r.silent(number, goodPIN, "SECRET")
}

// Verifies: USSD-026.
//
// The exception a call relies on goes with it, and the operator is asked for
// the SIM it wants verified.
func TestTheExceptionGoesAlong_USSD_026(t *testing.T) {
	t.Parallel()
	bank, option := withInstitution(t)
	bank.swap = adapter.SIMSwap{}
	bank.exceptions = []registry.ActiveException{{
		ID: "ex-1", Channel: registry.ChannelUSSD, Factors: []registry.Factor{registry.FactorSIM}, AcceptUnknownSIMSwap: true, ExpiresAt: time.Now().Add(time.Hour),
	}}
	r := newRig(t, option)
	r.dial("*847#").choose("Vault").choose("Sign in").types(goodPIN)
	r.choose("Pay").types(goodPIN).sees("paid r-1")
	if last := bank.evidence[len(bank.evidence)-1]; last.ExceptionID != "ex-1" || !last.SIMUnknown || slices.Contains(last.Factors, "sim") {
		t.Errorf("the gateway got the exception %q, the factors %v, SIM unknown %t", last.ExceptionID, last.Factors, last.SIMUnknown)
	}
}
