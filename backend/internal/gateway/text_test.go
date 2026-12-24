// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gateway

import (
	"context"
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"fmt"
	"net/http"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/go-jose/go-jose/v4"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

const (
	proofKey  = "proof-key-thumbprint"
	sessionID = "session-1"
)

// textFixture is the gateway of fixture with text channels: an exception for
// the whole app that asks for the SIM, a policy, an identity provider and the
// institution's approval key.
type textFixture struct {
	*fixture
	idp        *idp
	exceptions []Exception
	policy     TextPolicy
	keys       []ApprovalKey
	approver   *ecdsa.PrivateKey
}

func (f *textFixture) Exceptions(context.Context, string, string, string) ([]Exception, error) {
	return f.exceptions, nil
}

func (f *textFixture) ApprovalKeys(context.Context, string, string, string) ([]ApprovalKey, error) {
	return f.keys, nil
}

func newTextFixture(t *testing.T) *textFixture {
	t.Helper()
	f := &textFixture{fixture: newFixture(t), idp: newIdP(t), policy: TextPolicy{TokenLifetime: 3 * time.Minute}}
	f.exceptions = []Exception{{
		ID: "exc-1", AppID: "app-1", EnvironmentID: "env-1", Channel: ChannelUSSD, Factors: []string{FactorSIM},
		Active: true, ExpiresAt: f.clock.Now().Add(time.Hour),
	}}
	var err error
	if f.approver, err = ecdsa.GenerateKey(elliptic.P256(), rand.Reader); err != nil {
		t.Fatal(err)
	}
	f.keys = []ApprovalKey{{ID: "bank-1", Public: &f.approver.PublicKey}}
	f.rebuild()
	return f
}

// rebuild makes the gateway serve text channels as well.
func (f *textFixture) rebuild() {
	f.t.Helper()
	o := f.gw.o
	f.sca.Approvals = f
	o.SCA = f.sca
	o.Text = &TextAccess{
		Exceptions: f, Users: f.exchanger(f.idp), Now: f.clock.Now,
		Policy: func(context.Context, string, string, string) (TextPolicy, error) { return f.policy, nil },
	}
	gw, err := New(o)
	if err != nil {
		f.t.Fatal(err)
	}
	f.gw = gw
}

// session is the session most tests call for, which edit may change.
func (f *textFixture) session(edit func(*TextSession)) Caller {
	f.t.Helper()
	s := TextSession{
		RuntimeID: "runtime-1", ProofThumbprint: proofKey, OrganizationID: "org-1", AppID: "app-1", EnvironmentID: "env-1",
		Channel: ChannelUSSD, SessionID: sessionID, Factors: []string{FactorSIM}, ExceptionID: "exc-1",
	}
	if edit != nil {
		edit(&s)
	}
	c, err := TextCaller(s)
	if err != nil {
		f.t.Fatal(err)
	}
	return c
}

// token is a token of the institution for the session, which edit may change.
func (f *textFixture) token(edit func(map[string]any)) string {
	f.t.Helper()
	return f.idp.token("ec1", jose.ES256, f.clock.Now(), func(c map[string]any) {
		c["exp"] = f.clock.Now().Add(2 * time.Minute).Unix()
		c["cnf"], c["sid"] = map[string]any{"jkt": proofKey}, sessionID
		if edit != nil {
			edit(c)
		}
	})
}

// callAs makes a call for a caller.
func (f *textFixture) callAs(c Caller, r Request, body []byte) error {
	f.t.Helper()
	p, err := f.gw.BeginFor(f.t.Context(), c, r)
	if err != nil {
		return err
	}
	plan, err := p.Finish(f.t.Context(), body)
	if err != nil {
		return err
	}
	_, err = f.gw.Do(f.t.Context(), plan)
	return err
}

// asserted reads the assertion of a request the upstream received.
func (f *textFixture) asserted(s seen) map[string]any {
	f.t.Helper()
	return f.claims(s.Header.Get(AssertionHeader), AssertionType)
}

func balance() Request {
	return Request{Upstream: "bank", Operation: "balance", Method: "GET", Target: "/accounts/42"}
}

// Every check of a call refuses a device and a session of a text channel
// alike, and lets the same call of both through.
//
// Verifies: CHN-019, SEC-032.
func TestChecksRunForBothCallers_CHN_019(t *testing.T) {
	t.Parallel()
	with := func(edit func(*Request)) Request {
		r := balance()
		edit(&r)
		return r
	}
	for _, tc := range []struct {
		name  string
		setUp func(f *textFixture)
		req   Request
		body  []byte
		want  plxerr.Code
	}{
		{name: "an allowed call", req: balance()},
		{name: "an unknown upstream", req: with(func(r *Request) { r.Upstream = "nowhere" }), want: plxerr.GatewayUpstreamUnknown},
		{name: "a method the upstream does not allow", req: with(func(r *Request) { r.Method = "DELETE" }), want: plxerr.GatewayDestinationRefused},
		{name: "a path that climbs", req: with(func(r *Request) { r.Target = "/accounts/../admin" }), want: plxerr.GatewayDestinationRefused},
		{name: "a host in the path", req: with(func(r *Request) { r.Target = "//evil.example/" }), want: plxerr.GatewayDestinationRefused},
		{name: "an unknown operation", req: with(func(r *Request) { r.Operation = "close" }), want: plxerr.GatewayDestinationRefused},
		{name: "a path outside the operation", req: with(func(r *Request) { r.Target = "/admin" }), want: plxerr.GatewayDestinationRefused},
		{name: "a plugin without the capability", req: with(func(r *Request) { r.Operation, r.Plugin = "plugin-only", "other" }), want: plxerr.GatewayDestinationRefused},
		{name: "a forged header", req: with(func(r *Request) { r.Header = http.Header{"Plux-Assertion": {"x"}} }), want: plxerr.GatewayDestinationRefused},
		{name: "a signature in a header", req: with(func(r *Request) { r.Header = http.Header{"Plux-Transaction-Signature": {"x"}} }), want: plxerr.TransactionRequiresGateway},
		{name: "a transaction without a challenge", req: with(func(r *Request) { r.Operation, r.Method, r.Target = "transfer", "POST", "/transfers" }), want: plxerr.SCAChallengeInvalid},
		{name: "a transaction by its path only", req: with(func(r *Request) { r.Operation, r.Method, r.Target = "", "POST", "/transfers" }), want: plxerr.SCAChallengeInvalid},
		{name: "a challenge for what is no transaction", req: with(func(r *Request) { r.ChallengeID = "c" }), want: plxerr.PreconditionFailed},
		{
			name: "too many calls", req: balance(), want: plxerr.GatewayRateLimited,
			setUp: func(f *textFixture) {
				f.limits = mustTighten(f.t, f.limits, limits.GatewayRequestsPerMinutePerDevice, 1)
				for _, c := range []Caller{DeviceCaller(f.dev), f.session(nil)} {
					if err := f.callAs(c, balance(), nil); err != nil {
						f.t.Fatal(err)
					}
					f.next()
				}
			},
		},
		{
			name: "a body that is too large", req: balance(), body: make([]byte, 2048), want: plxerr.LimitExceeded,
			setUp: func(f *textFixture) { f.limits = mustTighten(f.t, f.limits, limits.GatewayRequestBytes, 1024) },
		},
		{
			name: "a private address", req: balance(), want: plxerr.GatewayDestinationRefused,
			setUp: func(f *textFixture) {
				u := f.ups["bank"]
				u.AllowPrivate, u.Version = false, 2
				f.ups["bank"] = u
			},
		},
		{
			name: "a bound value without a configuration", req: balance(), want: plxerr.ConfigStoreUnavailable,
			setUp: func(f *textFixture) {
				u := f.ups["bank"]
				u.Operations = slices.Clone(u.Operations)
				u.Operations[0].Bindings = []Binding{{Key: "partner", Location: BindHeader, Name: "X-Partner"}}
				f.ups["bank"] = u
			},
		},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newTextFixture(t)
			if tc.setUp != nil {
				tc.setUp(f)
			}
			for kind, c := range map[string]Caller{"device": DeviceCaller(f.dev), "text session": f.session(nil)} {
				err := f.callAs(c, tc.req, tc.body)
				if code(err) != tc.want {
					t.Errorf("%s: %v, want %v", kind, err, tc.want)
				}
				if tc.want == 0 {
					f.next()
				}
				f.none()
			}
		})
	}
}

// The assertion of a text session states its channel, its assurance and the
// factors that were verified, and its person; nothing of the runtime's own
// credentials reaches the upstream.
//
// Verifies: CHN-019, SEC-032.
func TestAssertionOfATextSession_SEC_032(t *testing.T) {
	t.Parallel()
	f := newTextFixture(t)
	for _, tc := range []struct {
		name    string
		edit    func(*TextSession)
		factors []any
		user    bool
	}{
		{"before the person has signed in", nil, []any{"sim"}, false},
		{"a PIN without the institution's token does not count", func(s *TextSession) { s.Factors = []string{FactorSIM, FactorPIN} }, []any{"sim"}, false},
		{"after the PIN", func(s *TextSession) { s.Factors, s.UserToken = []string{FactorPIN, FactorSIM}, f.token(nil) }, []any{"sim", "pin"}, true},
		{"an approval in the app nobody can check", func(s *TextSession) { s.Factors = []string{FactorInApp, FactorSIM} }, []any{"sim"}, false},
	} {
		r := balance()
		r.Header = http.Header{"Idempotency-Key": {"step-4"}}
		if err := f.callAs(f.session(tc.edit), r, nil); err != nil {
			t.Fatalf("%s: %v", tc.name, err)
		}
		got := f.next()
		c := f.asserted(got)
		if c["channel"] != ChannelUSSD || c["al"] != "AL0" || c["sub"] != sessionID || !slices.Equal(c["factors"].([]any), tc.factors) {
			t.Errorf("%s: channel %v, al %v, sub %v, factors %v", tc.name, c["channel"], c["al"], c["sub"], c["factors"])
		}
		user, _ := c["usr"].(map[string]any)
		if (user != nil) != tc.user || (tc.user && user["sub"] != "user-7") {
			t.Errorf("%s: user %v", tc.name, user)
		}
		if got.Header.Get("Idempotency-Key") != "step-4" {
			t.Errorf("%s: the idempotency key was lost", tc.name)
		}
	}
}

// zeros is a source of randomness for a golden value.
type zeros struct{}

func (zeros) Read(p []byte) (int, error) { clear(p); return len(p), nil }

// The assertion of a device is, byte for byte, what it was before there were
// text channels.
//
// Verifies: SEC-032.
func TestAssertionOfADeviceKeepsItsBytes_SEC_032(t *testing.T) {
	t.Parallel()
	f := newFixture(t)
	a := &Assertions{Signer: signing.TokenOnly(f.signer), Issuer: testIssuer, Now: f.clock.Now, Random: zeros{}}
	token, err := a.Issue(t.Context(), AssertionClaims{
		Audience: "https://bank.example", DeviceID: "dev-1", AppID: "app-1", EnvironmentID: "env-1", OrganizationID: "org-1", Assurance: "AL2",
		User: &User{Subject: "user-7", Issuer: idpIssuer}, SCA: &SCAProof{ChallengeID: "c", SummaryHash: "h"}, RequestHash: "r",
	})
	if err != nil {
		t.Fatal(err)
	}
	got, err := base64.RawURLEncoding.DecodeString(strings.Split(token, ".")[1])
	if err != nil {
		t.Fatal(err)
	}
	const want = `{"iss":"https://plux.example","aud":"https://bank.example","sub":"dev-1","app":"app-1","env":"env-1","org":"org-1","al":"AL2",` +
		`"usr":{"sub":"user-7","iss":"https://login.customer.example"},"sca":{"cid":"c","sh":"h"},"rh":"r",` +
		`"iat":1791547200,"exp":1791547260,"jti":"AAAAAAAAAAAAAAAAAAAAAA"}`
	if string(got) != want {
		t.Errorf("payload\n%s\nwant\n%s", got, want)
	}
}

// A session gets past a higher demand only with an exception that holds for
// it now, and only with every factor the exception names.
//
// Verifies: USSD-026, SEC-032.
func TestExceptions_USSD_026(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name   string
		except func(*Exception)
		edit   func(*TextSession)
		policy bool
		open   bool
		want   plxerr.Code
	}{
		{name: "an exception that covers it"},
		{name: "none named", edit: func(s *TextSession) { s.ExceptionID = "" }, want: plxerr.ChannelNotAllowed},
		{name: "one that does not exist", edit: func(s *TextSession) { s.ExceptionID = "exc-2" }, want: plxerr.ChannelNotAllowed},
		{name: "one not approved or revoked", except: func(e *Exception) { e.Active = false }, want: plxerr.ChannelNotAllowed},
		{name: "one that ends now", except: func(e *Exception) { e.ExpiresAt = newClock().Now() }, want: plxerr.ChannelNotAllowed},
		{name: "one of another app", except: func(e *Exception) { e.AppID = "app-2" }, want: plxerr.ChannelNotAllowed},
		{name: "one of another environment", except: func(e *Exception) { e.EnvironmentID = "env-2" }, want: plxerr.ChannelNotAllowed},
		{name: "one of another channel", except: func(e *Exception) { e.Channel = "sms" }, want: plxerr.ChannelNotAllowed},
		{name: "one for a guard", except: func(e *Exception) { e.Guards = []string{"signedIn"} }, want: plxerr.ChannelNotAllowed},
		{name: "one without factors", except: func(e *Exception) { e.Factors = nil }, want: plxerr.ChannelNotAllowed},
		{name: "a factor the session lacks", edit: func(s *TextSession) { s.Factors = nil }, want: plxerr.ExceptionFactorsMissing},
		{
			name: "an unknown SIM that the approver accepted", except: func(e *Exception) { e.AcceptUnknownSIM = true },
			edit: func(s *TextSession) { s.Factors, s.SIMUnknown = nil, true },
		},
		{name: "one that nobody accepted", edit: func(s *TextSession) { s.Factors, s.SIMUnknown = nil, true }, want: plxerr.ExceptionFactorsMissing},
		{
			name: "a swapped SIM where an unknown one was accepted", except: func(e *Exception) { e.AcceptUnknownSIM = true },
			edit: func(s *TextSession) { s.Factors = nil }, want: plxerr.ExceptionFactorsMissing,
		},
		{
			name: "a PIN only the runtime speaks of", except: func(e *Exception) { e.Factors = []string{FactorSIM, FactorPIN} },
			edit: func(s *TextSession) { s.Factors = []string{FactorSIM, FactorPIN} }, want: plxerr.ExceptionFactorsMissing,
		},
		{name: "a call that needs no level", open: true, edit: func(s *TextSession) { s.ExceptionID, s.Factors = "", nil }},
		{name: "the same where the channel needs an exception", open: true, policy: true, edit: func(s *TextSession) { s.ExceptionID = "" }, want: plxerr.ChannelNotAllowed},
		{name: "and has one", open: true, policy: true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newTextFixture(t)
			if tc.except != nil {
				tc.except(&f.exceptions[0])
			}
			f.policy.ExceptionOnly = tc.policy
			if tc.open {
				u := f.ups["bank"]
				u.Assurance = ""
				f.ups["bank"] = u
			}
			err := f.callAs(f.session(tc.edit), balance(), nil)
			if code(err) != tc.want {
				t.Fatalf("%v, want %v", err, tc.want)
			}
			if tc.want == 0 {
				f.next()
			}
			f.none()
			// A function is decided by the same checks.
			need := "AL1"
			if tc.open {
				need = "AL0"
			}
			if err := f.gw.ForFunction(f.session(tc.edit), "quote").Admit(t.Context(), need); code(err) != tc.want {
				t.Errorf("a function: %v, want %v", err, tc.want)
			}
		})
	}
	f := newFixture(t)
	c, err := TextCaller(TextSession{RuntimeID: "r", ProofThumbprint: "p", OrganizationID: "o", AppID: "a", EnvironmentID: "e", Channel: ChannelUSSD, SessionID: "s"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.gw.BeginFor(t.Context(), c, balance()); code(err) != plxerr.ChannelNotAllowed {
		t.Errorf("a gateway without text channels: %v", err)
	}
}

// The institution's token is accepted for the session and the runtime it was
// issued for, for a short time, and in no other form.
//
// Verifies: USSD-022.
func TestSessionToken_USSD_022(t *testing.T) {
	t.Parallel()
	f := newTextFixture(t)
	now := f.clock.Now()
	f.idp.addKey("unpublished", jose.ES256)
	f.idp.keys = f.idp.keys[:1]
	for _, tc := range []struct {
		name  string
		token string
		want  plxerr.Code
	}{
		{"the session's token", f.token(nil), 0},
		{"another session", f.token(func(c map[string]any) { c["sid"] = "session-2" }), plxerr.SessionTokenInvalid},
		{"no session", f.token(func(c map[string]any) { delete(c, "sid") }), plxerr.SessionTokenInvalid},
		{"another runtime's key", f.token(func(c map[string]any) { c["cnf"] = map[string]any{"jkt": "other"} }), plxerr.SessionTokenInvalid},
		{"a bearer token", f.token(func(c map[string]any) { delete(c, "cnf") }), plxerr.SessionTokenInvalid},
		{"a confirmation of another kind", f.token(func(c map[string]any) { c["cnf"] = map[string]any{"x5t#S256": proofKey} }), plxerr.SessionTokenInvalid},
		{"one that has ended", f.token(func(c map[string]any) { c["iat"], c["exp"] = now.Add(-time.Minute).Unix(), now.Unix() }), plxerr.SessionTokenInvalid},
		{"one that lives too long", f.token(func(c map[string]any) { c["exp"] = now.Add(3*time.Minute + time.Second).Unix() }), plxerr.SessionTokenInvalid},
		{"one of an unknown age", f.token(func(c map[string]any) { delete(c, "iat") }), plxerr.SessionTokenInvalid},
		{"another issuer", f.token(func(c map[string]any) { c["iss"] = "https://evil.example" }), plxerr.SessionTokenInvalid},
		{"another audience", f.token(func(c map[string]any) { c["aud"] = "another-app" }), plxerr.SessionTokenInvalid},
		{"no subject", f.token(func(c map[string]any) { delete(c, "sub") }), plxerr.SessionTokenInvalid},
		{"a key that is not published", f.idp.token("unpublished", jose.ES256, now, nil), plxerr.SessionTokenInvalid},
		{"an altered token", f.token(nil)[:40] + "x" + f.token(nil)[41:], plxerr.SessionTokenInvalid},
		{"no token at all", "not-a-token", plxerr.SessionTokenInvalid},
	} {
		err := f.callAs(f.session(func(s *TextSession) { s.UserToken = tc.token }), balance(), nil)
		if code(err) != tc.want {
			t.Errorf("%s: %v, want %v", tc.name, err, tc.want)
		}
		if err != nil && strings.Contains(err.Error(), tc.token) {
			t.Errorf("%s: the refusal repeats the token", tc.name)
		}
		if tc.want == 0 {
			f.next()
		}
		f.none()
		_, err = f.gw.ForFunction(f.session(func(s *TextSession) { s.UserToken = tc.token }), "quote").UserClaims(t.Context())
		if code(err) != tc.want {
			t.Errorf("%s, for a function: %v, want %v", tc.name, err, tc.want)
		}
	}
	// The two kinds of token do not stand in for each other.
	r := balance()
	r.UserToken = f.token(nil)
	if err := f.callAs(f.session(nil), r, nil); code(err) != plxerr.SessionTokenInvalid {
		t.Errorf("a device's token field for a session: %v", err)
	}
	if err := f.callAs(DeviceCaller(f.dev), r, nil); code(err) != plxerr.UserTokenInvalid {
		t.Errorf("the institution's token from a device: %v", err)
	}
}

// approve signs as the institution does.
func (f *textFixture) approve(key *ecdsa.PrivateKey, keyID, challengeID string, summary []byte, at time.Time) *delegate.WireApproval {
	f.t.Helper()
	hash := sha256.Sum256(summary)
	signedAt := at.UTC().Format(time.RFC3339)
	digest := sha256.Sum256(delegate.ApprovalMessage(challengeID, hash[:], signedAt))
	r, s, err := ecdsa.Sign(rand.Reader, key, digest[:])
	if err != nil {
		f.t.Fatal(err)
	}
	sig := make([]byte, SignatureSize)
	r.FillBytes(sig[:SignatureSize/2])
	s.FillBytes(sig[SignatureSize/2:])
	return &delegate.WireApproval{Signature: base64.RawURLEncoding.EncodeToString(sig), KeyID: keyID, SignedAt: signedAt}
}

func approved(id string, a *delegate.WireApproval) Request {
	r := transfer(Challenge{ID: id}, nil)
	r.Approval = a
	return r
}

// A transaction of a text session is what the institution approved, once: the
// amount and payee of the request, this challenge and this session, signed
// with its registered key.
//
// Verifies: USSD-027, SEC-032.
func TestTransactionOfATextSession_USSD_027(t *testing.T) {
	t.Parallel()
	stranger, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		name string
		// call returns the call for a challenge.
		call func(f *textFixture, c Challenge) (Caller, Request, string)
		want plxerr.Code
	}{
		{"what was approved", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(nil), approved(c.ID, f.approve(f.approver, "bank-1", c.ID, c.Summary, f.clock.Now())), payment
		}, 0},
		{"another amount", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(nil), approved(c.ID, f.approve(f.approver, "bank-1", c.ID, c.Summary, f.clock.Now())), strings.Replace(payment, "125.5", "1255", 1)
		}, plxerr.USSDApprovalInvalid},
		{"another payee", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(nil), approved(c.ID, f.approve(f.approver, "bank-1", c.ID, c.Summary, f.clock.Now())), strings.Replace(payment, "DE89", "DE88", 1)
		}, plxerr.USSDApprovalInvalid},
		{"an approval of another summary", func(f *textFixture, c Challenge) (Caller, Request, string) {
			other := []byte(strings.Replace(summaryJSON, "125.50", "1.00", 1))
			return f.session(nil), approved(c.ID, f.approve(f.approver, "bank-1", c.ID, other, f.clock.Now())), payment
		}, plxerr.USSDApprovalInvalid},
		{"an approval of another challenge", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(nil), approved(c.ID, f.approve(f.approver, "bank-1", "another", c.Summary, f.clock.Now())), payment
		}, plxerr.USSDApprovalInvalid},
		{"another key under the institution's name", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(nil), approved(c.ID, f.approve(stranger, "bank-1", c.ID, c.Summary, f.clock.Now())), payment
		}, plxerr.USSDApprovalInvalid},
		{"a key that is not registered", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(nil), approved(c.ID, f.approve(stranger, "bank-2", c.ID, c.Summary, f.clock.Now())), payment
		}, plxerr.USSDApprovalInvalid},
		{"an old approval", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(nil), approved(c.ID, f.approve(f.approver, "bank-1", c.ID, c.Summary, f.clock.Now().Add(-time.Hour))), payment
		}, plxerr.USSDApprovalInvalid},
		{"no approval", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(nil), approved(c.ID, nil), payment
		}, plxerr.USSDApprovalInvalid},
		{"a device's signature in its place", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(nil), transfer(c, f.signTransaction(c, c.Summary)), payment
		}, plxerr.USSDApprovalInvalid},
		{"another session", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(func(s *TextSession) { s.SessionID = "session-2" }), approved(c.ID, f.approve(f.approver, "bank-1", c.ID, c.Summary, f.clock.Now())), payment
		}, plxerr.SCAChallengeInvalid},
		{"another runtime", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return f.session(func(s *TextSession) { s.RuntimeID = "runtime-2" }), approved(c.ID, f.approve(f.approver, "bank-1", c.ID, c.Summary, f.clock.Now())), payment
		}, plxerr.SCAChallengeInvalid},
		{"a device with the session's approval", func(f *textFixture, c Challenge) (Caller, Request, string) {
			return DeviceCaller(f.dev), approved(c.ID, f.approve(f.approver, "bank-1", c.ID, c.Summary, f.clock.Now())), payment
		}, plxerr.SCASignatureInvalid},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			f := newTextFixture(t)
			c, err := f.gw.CreateChallengeFor(t.Context(), f.session(nil), "bank", "transfer", []byte(summaryJSON))
			if err != nil {
				t.Fatal(err)
			}
			caller, r, body := tc.call(f, c)
			if err := f.callAs(caller, r, []byte(body)); code(err) != tc.want {
				t.Fatalf("%v, want %v", err, tc.want)
			}
			if tc.want != 0 {
				f.none()
				return
			}
			claims := f.asserted(f.next())
			hash := sha256.Sum256([]byte(summaryJSON))
			sca, _ := claims["sca"].(map[string]any)
			if sca["cid"] != c.ID || sca["method"] != "ussd-pin" || sca["sh"] != base64.RawURLEncoding.EncodeToString(hash[:]) {
				t.Errorf("sca = %v", sca)
			}
			if err := f.callAs(caller, r, []byte(body)); code(err) != plxerr.SCAChallengeInvalid {
				t.Errorf("the same approval again: %v", err)
			}
			f.none()
		})
	}
}

// A challenge is given only to a session that could use it.
//
// Verifies: USSD-027.
func TestChallengeOfATextSession_USSD_027(t *testing.T) {
	t.Parallel()
	f := newTextFixture(t)
	create := func(edit func(*TextSession)) error {
		_, err := f.gw.CreateChallengeFor(t.Context(), f.session(edit), "bank", "transfer", []byte(summaryJSON))
		return err
	}
	// The PIN of the exception is the one that confirms the transaction, so
	// it cannot have been verified yet.
	f.exceptions[0].Factors = []string{FactorPIN}
	if err := create(nil); err != nil {
		t.Errorf("before the PIN: %v", err)
	}
	if err := create(func(s *TextSession) { s.ExceptionID = "" }); code(err) != plxerr.ChannelNotAllowed {
		t.Errorf("without an exception: %v", err)
	}
	f.keys = nil
	if err := create(nil); code(err) != plxerr.PreconditionFailed {
		t.Errorf("an institution without a key: %v", err)
	}
	f.sca.Approvals = nil
	if err := create(nil); code(err) != plxerr.TransactionRequiresGateway {
		t.Errorf("a server without approval keys: %v", err)
	}
}

// A caller is complete, of a known channel and with known factors, and a
// session is never printed.
//
// Verifies: CHN-019, SEC-092.
func TestTextCaller_CHN_019(t *testing.T) {
	t.Parallel()
	whole := TextSession{
		RuntimeID: "r", ProofThumbprint: "p", OrganizationID: "o", AppID: "a", EnvironmentID: "e", Channel: ChannelUSSD, SessionID: "s", UserToken: "marker",
	}
	for name, tc := range map[string]struct {
		edit func(*TextSession)
		want plxerr.Code
	}{
		"complete":           {func(*TextSession) {}, 0},
		"no runtime":         {func(s *TextSession) { s.RuntimeID = "" }, plxerr.MissingProperty},
		"no proof key":       {func(s *TextSession) { s.ProofThumbprint = "" }, plxerr.MissingProperty},
		"no organisation":    {func(s *TextSession) { s.OrganizationID = "" }, plxerr.MissingProperty},
		"no app":             {func(s *TextSession) { s.AppID = "" }, plxerr.MissingProperty},
		"no environment":     {func(s *TextSession) { s.EnvironmentID = "" }, plxerr.MissingProperty},
		"no session":         {func(s *TextSession) { s.SessionID = "" }, plxerr.MissingProperty},
		"an unknown channel": {func(s *TextSession) { s.Channel = "fax" }, plxerr.InvalidEnumValue},
		"an unknown factor":  {func(s *TextSession) { s.Factors = []string{"face"} }, plxerr.InvalidEnumValue},
	} {
		s := whole
		tc.edit(&s)
		c, err := TextCaller(s)
		if code(err) != tc.want {
			t.Errorf("%s: %v, want %v", name, err, tc.want)
		}
		raw, jerr := json.Marshal(s)
		if jerr != nil {
			t.Fatal(jerr)
		}
		if out := fmt.Sprintf("%v %+v %#v %v %+v %#v", s, s, s, c, c, c) + string(raw); strings.Contains(out, "marker") {
			t.Errorf("%s: the token is printed", name)
		}
	}
	if a, b := (Caller{}).Subject(), DeviceCaller(device.Identity{DeviceID: "d"}).Subject(); a != "" || b != "d" {
		t.Errorf("subjects %q and %q", a, b)
	}
}
