// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway_test

import (
	"bytes"
	"crypto/ecdsa"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimegateway"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

func balance() textrt.Call {
	return textrt.Call{Plugin: "shop", DataSource: "bank", Operation: "balance", Method: "GET", Path: "/accounts/42?currency=GHS"}
}

func note() textrt.Call {
	return textrt.Call{
		Plugin: "shop", DataSource: "bank", Operation: "note", Method: "POST", Path: "/notes",
		Header: map[string]string{"Content-Type": "application/json", "idempotency-key": "forged"}, Body: []byte(`{"text":"REQUEST-SECRET"}`), IdempotencyKey: "step-1",
	}
}

// assertionOf reads the claims of the assertion an upstream received. Its
// signature is the gateway's own test's to check.
func assertionOf(t *testing.T, s seen) map[string]any {
	t.Helper()
	parts := strings.Split(s.header.Get(gateway.AssertionHeader), ".")
	if len(parts) != 3 {
		t.Fatal("the upstream received no assertion")
	}
	raw, err := base64.RawURLEncoding.DecodeString(parts[1])
	if err != nil {
		t.Fatal(err)
	}
	var out map[string]any
	if err := json.Unmarshal(raw, &out); err != nil {
		t.Fatal(err)
	}
	return out
}

// A call of a session goes over mutual TLS through the gateway to the
// customer's API, which is told the channel, the session and what was
// verified; the answer comes back as it was given. A step that runs again
// carries the key it had.
//
// Verifies: CHN-019, CHN-014, SEC-032.
func TestCall_CHN_019(t *testing.T) {
	t.Parallel()
	r := newRig(t, nil)
	h := r.host(r.signedIn(), nil)
	res, err := h.Call(t.Context(), balance())
	if err != nil {
		t.Fatal(err)
	}
	if res.Status != http.StatusAccepted || string(res.Body) != `{"balance":"ANSWER-SECRET"}` || res.Header["Content-Type"] != "application/json" {
		t.Errorf("the answer is %d with %d bytes and the headers %v", res.Status, len(res.Body), res.Header)
	}
	got := r.received()
	if len(got) != 1 || got[0].method != "GET" || got[0].uri != "/api/accounts/42?currency=GHS" {
		t.Fatalf("the upstream received %d requests", len(got))
	}
	claims := assertionOf(t, got[0])
	user, _ := claims["usr"].(map[string]any)
	if claims["channel"] != "ussd" || claims["al"] != "AL0" || claims["sub"] != sessionID || user["sub"] != "person-7" {
		t.Errorf("the assertion says channel %v, level %v, session %v", claims["channel"], claims["al"], claims["sub"])
	}
	if f, _ := json.Marshal(claims["factors"]); string(f) != `["sim","pin"]` {
		t.Errorf("the assertion states the factors %s", f)
	}
	for range 2 {
		if _, err := h.Call(t.Context(), note()); err != nil {
			t.Fatal(err)
		}
	}
	got = r.received()
	if len(got) != 2 {
		t.Fatalf("the upstream received %d requests, want 2", len(got))
	}
	for _, s := range got {
		if s.header.Get("Idempotency-Key") != "step-1" || len(s.header.Values("Idempotency-Key")) != 1 || !bytes.Equal(s.body, note().Body) {
			t.Error("the upstream did not receive the step's own key and body")
		}
	}
	if len(r.wire.proofs) != 3 || len(slices.Compact(slices.Sorted(slices.Values(r.wire.proofs)))) != 3 {
		t.Error("two calls share a proof")
	}
}

// Every way a call can fail to be the runtime's own, for this session and this
// message, is the one refusal PLX-6309, and nothing reaches the customer.
//
// Verifies: USSD-022, USSD-031.
func TestCall_ProofDefects_USSD_022(t *testing.T) {
	t.Parallel()
	stranger, err := signing.NewFile(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	for _, tc := range []struct {
		name string
		// tamper changes the request after it was proven.
		tamper func(r *rig, q *http.Request, body []byte) []byte
		client func(r *rig, o *upstream.ClientOptions, s *upstream.Session)
		rig    func(r *rig)
	}{
		{name: "no proof", tamper: func(_ *rig, q *http.Request, b []byte) []byte { q.Header.Del(runtimeproof.Header); return b }},
		{name: "a proof used before", tamper: func(r *rig, q *http.Request, b []byte) []byte {
			q.Header.Set(runtimeproof.Header, r.wire.proofs[0])
			return b
		}},
		{name: "another message", tamper: func(_ *rig, _ *http.Request, b []byte) []byte {
			return bytes.Replace(b, []byte("/accounts/42"), []byte("/accounts/43"), 1)
		}},
		{name: "a proof of another procedure", tamper: func(r *rig, q *http.Request, b []byte) []byte {
			proof, err := prover{keys: r.keys}.Proof(q.Context(), runtimepbconnect.RuntimeGatewayServiceInvokeProcedure, sessionID, sha256.Sum256(b))
			if err != nil {
				t.Error(err)
			}
			q.Header.Set(runtimeproof.Header, proof)
			return b
		}},
		{name: "a proof that covers no message", tamper: func(r *rig, q *http.Request, b []byte) []byte {
			proof, err := runtimeproof.NewProof(q.Context(), r.keys, runtimeproof.Claims{
				RuntimeID: runtimeID, Procedure: runtimepbconnect.RuntimeGatewayServiceCallProcedure, Session: sessionID,
			}, time.Now())
			if err != nil {
				t.Error(err)
			}
			q.Header.Set(runtimeproof.Header, proof)
			return b
		}},
		{name: "a proof for no session", tamper: func(r *rig, q *http.Request, b []byte) []byte {
			proof, err := prover{keys: r.keys}.Proof(q.Context(), runtimepbconnect.RuntimeGatewayServiceCallProcedure, "", sha256.Sum256(b))
			if err != nil {
				t.Error(err)
			}
			q.Header.Set(runtimeproof.Header, proof)
			return b
		}},
		{name: "an old proof", client: func(r *rig, o *upstream.ClientOptions, _ *upstream.Session) {
			o.Prover = prover{keys: r.keys, age: 2 * runtimeproof.Window}
		}},
		{name: "another key", client: func(_ *rig, o *upstream.ClientOptions, _ *upstream.Session) {
			o.Prover = prover{keys: signing.RuntimeOnly(stranger)}
		}},
		{name: "another runtime", client: func(_ *rig, o *upstream.ClientOptions, _ *upstream.Session) { o.RuntimeID = "runtime-2" }},
		{name: "another certificate of the CA", client: func(r *rig, o *upstream.ClientOptions, _ *upstream.Session) {
			cert := r.ca.issue(r.t, "worker")
			o.HTTP = r.client(&cert)
		}},
		{name: "an app it does not serve", client: func(_ *rig, _ *upstream.ClientOptions, s *upstream.Session) { s.AppID = "app-2" }},
		{name: "an environment of another app", client: func(_ *rig, _ *upstream.ClientOptions, s *upstream.Session) { s.EnvironmentID = "env-2" }},
		{name: "a revoked runtime", rig: func(r *rig) { r.registry.revoked = true }},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			r := newRig(t, nil)
			if _, err := r.host(r.signedIn(), nil).Call(t.Context(), balance()); err != nil {
				t.Fatalf("the call without the defect: %v", err)
			}
			r.received()
			if tc.rig != nil {
				tc.rig(r)
			}
			if tc.tamper != nil {
				r.wire.tamper = func(q *http.Request, b []byte) []byte { return tc.tamper(r, q, b) }
			}
			h := r.host(r.signedIn(), func(o *upstream.ClientOptions, s *upstream.Session) {
				if tc.client != nil {
					tc.client(r, o, s)
				}
			})
			if _, err := h.Call(t.Context(), balance()); code(err) != plxerr.ServerRuntimeRefused {
				t.Errorf("%v, want PLX-6309", err)
			}
			if n := len(r.received()); n != 0 {
				t.Errorf("the upstream received %d requests", n)
			}
		})
	}
}

// Without a certificate of the internal CA there is no connection, and a
// listener that forgot to ask for one still refuses.
//
// Verifies: SEC-043, USSD-031.
func TestCall_WithoutACertificate_SEC_043(t *testing.T) {
	t.Parallel()
	r := newRig(t, nil)
	h := r.host(r.signedIn(), func(o *upstream.ClientOptions, _ *upstream.Session) { o.HTTP = r.client(nil) })
	if _, err := h.Call(t.Context(), balance()); err == nil || code(err) != 0 {
		t.Errorf("a client without a certificate: %v", err)
	}
	handler, err := runtimegateway.New(runtimegateway.Options{Runtimes: r.registry, Gateway: r.gateway()})
	if err != nil {
		t.Fatal(err)
	}
	mux := http.NewServeMux()
	mux.Handle(handler.Mutual())
	open := httptest.NewServer(mux)
	t.Cleanup(open.Close)
	h = r.host(r.signedIn(), func(o *upstream.ClientOptions, _ *upstream.Session) {
		o.HTTP = &http.Client{Transport: open.Client().Transport}
		o.GatewayURL = open.URL
	})
	if _, err := h.Call(t.Context(), balance()); err == nil {
		t.Error("a listener without client certificates let a call through")
	}
	// A process that runs both roles names its runtime's certificate itself.
	both := httptest.NewServer(handler.InProcess(r.registry.cert))
	t.Cleanup(both.Close)
	h = r.host(r.signedIn(), func(o *upstream.ClientOptions, _ *upstream.Session) {
		o.HTTP = &http.Client{Transport: both.Client().Transport}
		o.GatewayURL = both.URL
	})
	if _, err := h.Call(t.Context(), balance()); err != nil {
		t.Errorf("the runtime of the same process: %v", err)
	}
	if n := len(r.received()); n != 1 {
		t.Errorf("the upstream received %d requests, want the one of the same process", n)
	}
}

// The institution's token counts only for the session the proof names and the
// key it is signed with, and what else the runtime says of the person is
// checked by the gateway.
//
// Verifies: USSD-022, USSD-026.
func TestCall_PersonDefects_USSD_022(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name     string
		evidence func(r *rig) upstream.Evidence
		session  string
		channel  string
		only     bool
		want     plxerr.Code
	}{
		{name: "nobody signed in", evidence: func(*rig) upstream.Evidence { return upstream.Evidence{} }},
		{name: "a token of another session", session: "session-2", want: plxerr.SessionTokenInvalid},
		{name: "a token for another runtime", evidence: func(r *rig) upstream.Evidence {
			return upstream.Evidence{Token: delegate.NewToken(r.token(func(c map[string]any) { c["cnf"] = map[string]any{"jkt": "other"} }))}
		}, want: plxerr.SessionTokenInvalid},
		{name: "a token that lives too long", evidence: func(r *rig) upstream.Evidence {
			return upstream.Evidence{Token: delegate.NewToken(r.token(func(c map[string]any) { c["exp"] = time.Now().Add(time.Hour).Unix() }))}
		}, want: plxerr.SessionTokenInvalid},
		{name: "an opaque token", evidence: func(*rig) upstream.Evidence {
			return upstream.Evidence{Token: delegate.NewToken("opaque")}
		}, want: plxerr.SessionTokenInvalid},
		{name: "a factor nobody knows", evidence: func(*rig) upstream.Evidence {
			return upstream.Evidence{Factors: []string{"face"}}
		}, want: plxerr.InvalidEnumValue},
		{name: "another channel", channel: "sms", want: plxerr.InvalidEnumValue},
		{name: "a channel that needs an exception", only: true, want: plxerr.ChannelNotAllowed},
		{name: "and has one", only: true, evidence: func(*rig) upstream.Evidence {
			return upstream.Evidence{Factors: []string{gateway.FactorSIM}, ExceptionID: "exc-1"}
		}},
		{name: "one whose factor is missing", only: true, evidence: func(*rig) upstream.Evidence {
			return upstream.Evidence{ExceptionID: "exc-1"}
		}, want: plxerr.ExceptionFactorsMissing},
		{name: "one that accepts an unknown SIM", only: true, evidence: func(*rig) upstream.Evidence {
			return upstream.Evidence{SIMUnknown: true, ExceptionID: "exc-1"}
		}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			r := newRig(t, func(r *rig, _ *runtimegateway.Options) { r.policy.ExceptionOnly = tc.only })
			evidence := r.signedIn()
			if tc.evidence != nil {
				evidence = tc.evidence(r)
			}
			h := r.host(evidence, func(_ *upstream.ClientOptions, s *upstream.Session) {
				if tc.session != "" {
					s.ID = tc.session
				}
				if tc.channel != "" {
					s.Channel = tc.channel
				}
			})
			_, err := h.Call(t.Context(), balance())
			if code(err) != tc.want || (tc.want == 0 && err != nil) {
				t.Errorf("%v, want %v", err, tc.want)
			}
			if n := len(r.received()); (n == 1) != (tc.want == 0) {
				t.Errorf("the upstream received %d requests", n)
			}
		})
	}
}

// approve signs a transaction as the institution does.
func (r *rig) approve(challenge string, summary []byte) *textrt.Approval {
	r.t.Helper()
	return r.approveWith(r.approver, keyID, challenge, summary)
}

// approveWith signs a transaction with a key under a name.
func (r *rig) approveWith(key *ecdsa.PrivateKey, name, challenge string, summary []byte) *textrt.Approval {
	r.t.Helper()
	hash := sha256.Sum256(summary)
	at := time.Now().UTC().Format(time.RFC3339)
	digest := sha256.Sum256(delegate.ApprovalMessage(challenge, hash[:], at))
	x, y, err := ecdsa.Sign(rand.Reader, key, digest[:])
	if err != nil {
		r.t.Fatal(err)
	}
	sig := make([]byte, 64)
	x.FillBytes(sig[:32])
	y.FillBytes(sig[32:])
	raw, err := json.Marshal(delegate.WireApproval{Signature: base64.RawURLEncoding.EncodeToString(sig), KeyID: name, SignedAt: at})
	if err != nil {
		r.t.Fatal(err)
	}
	return &textrt.Approval{ChallengeID: challenge, Signature: raw}
}

// A transaction is what the institution approved for this session, once.
//
// Verifies: USSD-027.
func TestTransaction_USSD_027(t *testing.T) {
	t.Parallel()
	r := newRig(t, nil)
	h := r.host(r.signedIn(), nil)
	summary := []byte(`{"amount":"50.00","currency":"GHS","payee":"SUMMARY-SECRET"}`)
	transfer := func(amount string, a *textrt.Approval) error {
		_, err := h.Call(t.Context(), textrt.Call{
			DataSource: "bank", Operation: "transfer", Method: "POST", Path: "/transfers", Approval: a,
			Header: map[string]string{"Content-Type": "application/json"}, Body: []byte(`{"amount":"` + amount + `","currency":"GHS","to":"SUMMARY-SECRET"}`),
		})
		return err
	}
	open := func() string {
		t.Helper()
		id, err := h.Challenge(t.Context(), textrt.Transaction{DataSource: "bank", Operation: "transfer", Summary: summary})
		if err != nil {
			t.Fatal(err)
		}
		return id
	}
	if err := transfer("50.00", nil); err == nil {
		t.Error("a transaction went through without an approval")
	}
	if err := transfer("5000.00", r.approve(open(), summary)); code(err) != plxerr.USSDApprovalInvalid {
		t.Errorf("another amount than was approved: %v", err)
	}
	if n := len(r.received()); n != 0 {
		t.Fatalf("the upstream received %d requests", n)
	}
	approval := r.approve(open(), summary)
	if err := transfer("50.00", approval); err != nil {
		t.Fatal(err)
	}
	got := r.received()
	if len(got) != 1 {
		t.Fatalf("the upstream received %d requests, want 1", len(got))
	}
	if sca, _ := assertionOf(t, got[0])["sca"].(map[string]any); sca["method"] != "ussd-pin" {
		t.Errorf("the assertion names the method %v", sca["method"])
	}
	if err := transfer("50.00", approval); code(err) != plxerr.SCAChallengeInvalid {
		t.Errorf("the approval used twice: %v", err)
	}
}

// A function runs for the session as for a device: it is told who the person
// is, and its own errors come back as such. Only a process that reaches the
// function runner runs one.
//
// Verifies: CHN-025.
func TestInvoke_CHN_025(t *testing.T) {
	t.Parallel()
	r := newRig(t, nil)
	h := r.host(r.signedIn(), nil)
	in := textrt.Invocation{Plugin: "shop", Function: "quote", Version: 3, Input: json.RawMessage(`{"n":1}`), IdempotencyKey: "step-2"}
	out, err := h.Invoke(t.Context(), in)
	if err != nil || string(out) != `{"ok":true}` {
		t.Fatalf("%s, %v", out, err)
	}
	f := r.functions
	d := f.caller.Device
	if d.OrganizationID != "org-1" || d.AppID != "app-1" || d.EnvironmentID != "env-1" || d.Assurance != "AL0" || d.DeviceID != "" {
		t.Error("the function runs for another app or for a device")
	}
	if !strings.Contains(f.caller.Text.Subject, sessionID) || !strings.Contains(string(f.user), "person-7") {
		t.Error("the function does not know the session or the person")
	}
	if f.call.Function != "quote" || f.call.Version != 3 || string(f.call.Input) != `{"n":1}` || f.call.IdempotencyKey != "step-2" {
		t.Error("the call changed on its way")
	}
	f.answer = function.Result{Business: &function.BusinessError{Code: "too-old", MessageKey: "shop.tooOld", Params: json.RawMessage(`{"age":"PARAM-SECRET"}`)}}
	_, err = h.Invoke(t.Context(), in)
	var e *plxerr.Error
	if !errors.As(err, &e) || e.Code != plxerr.FunctionBusinessError || e.Details["code"] != "too-old" || e.Details["messageKey"] != "shop.tooOld" {
		t.Errorf("a business error: %v", err)
	}
	f.answer, f.err = function.Result{}, plxerr.New(plxerr.FunctionTimeout, "too slow")
	if _, err = h.Invoke(t.Context(), in); code(err) != plxerr.FunctionTimeout {
		t.Errorf("a system error: %v", err)
	}
	f.err = nil
	runs := f.runs
	in.Version = 0
	if _, err = h.Invoke(t.Context(), in); code(err) != plxerr.FunctionNotFound || f.runs != runs {
		t.Errorf("no version: %v", err)
	}
	in.Version = 3
	stolen := r.host(r.signedIn(), func(_ *upstream.ClientOptions, s *upstream.Session) { s.ID = "session-2" })
	if _, err = stolen.Invoke(t.Context(), in); code(err) != plxerr.SessionTokenInvalid {
		t.Errorf("a token of another session: %v", err)
	}
	none := newRig(t, func(_ *rig, o *runtimegateway.Options) { o.Functions = nil })
	if _, err = none.host(none.signedIn(), nil).Invoke(t.Context(), in); err == nil || code(err) != 0 {
		t.Errorf("a role without functions: %v", err)
	}
}

// A message is read to the limit of the largest body and no further.
//
// Verifies: LIM-001.
func TestCall_TooLarge_LIM_001(t *testing.T) {
	t.Parallel()
	r := newRig(t, func(_ *rig, o *runtimegateway.Options) {
		for _, k := range []limits.Key{limits.GatewayRequestBytes, limits.GatewayResponseBytes, limits.FunctionInputSize, limits.FunctionOutputSize} {
			set, err := o.Limits.Tighten(k, limits.ScopeInstallation, 1024)
			if err != nil {
				t.Fatal(err)
			}
			o.Limits = set
		}
	})
	h := r.host(r.signedIn(), nil)
	c := note()
	c.Body = bytes.Repeat([]byte("x"), int(runtimegateway.MessageBytes(r.limits)))
	if _, err := h.Call(t.Context(), c); code(err) != plxerr.LimitExceeded {
		t.Errorf("%v, want the limit", err)
	}
	if n := len(r.received()); n != 0 {
		t.Errorf("the upstream received %d requests", n)
	}
}

// Neither the log of the gateway nor an error of the runtime holds a message,
// an answer, a token or a proof.
//
// Verifies: SEC-092, USSD-022.
func TestNothingIsLogged_SEC_092(t *testing.T) {
	t.Parallel()
	r := newRig(t, nil)
	evidence := r.signedIn()
	h := r.host(evidence, nil)
	stolen := r.host(evidence, func(_ *upstream.ClientOptions, s *upstream.Session) { s.ID = "session-2" })
	var texts []string
	for _, err := range []error{
		func() error { _, err := h.Call(t.Context(), note()); return err }(),
		func() error { _, err := stolen.Call(t.Context(), note()); return err }(),
		func() error {
			_, err := h.Challenge(t.Context(), textrt.Transaction{DataSource: "bank", Operation: "transfer", Summary: []byte(`{"amount":"SUMMARY-SECRET"}`)})
			return err
		}(),
		func() error {
			_, err := h.Invoke(t.Context(), textrt.Invocation{Function: "quote", Input: json.RawMessage(`"REQUEST-SECRET"`)})
			return err
		}(),
	} {
		if err != nil {
			texts = append(texts, err.Error())
		}
	}
	if len(texts) != 3 {
		t.Fatalf("%d of the calls failed, want 3", len(texts))
	}
	texts = append(texts, r.log.String())
	secrets := append([]string{"REQUEST-SECRET", "ANSWER-SECRET", "SUMMARY-SECRET", "person-7", evidence.Token.Reveal()}, r.wire.proofs...)
	for _, text := range texts {
		for _, s := range secrets {
			if s != "" && strings.Contains(text, s) {
				t.Error("an error or the log holds something of a call")
			}
		}
	}
}

// Verifies: USSD-022.
func TestNew_USSD_022(t *testing.T) {
	t.Parallel()
	if _, err := runtimegateway.New(runtimegateway.Options{}); err == nil {
		t.Error("a handler without a registry was made")
	}
}
