// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package upstream_test

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/api"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

// The end-to-end tests, over mutual TLS and with the real gateway, are in
// internal/runtimegateway; here the other role is one that misbehaves.

// The client is the part of a textrt.Host that leaves the process.
var _ interface {
	Call(ctx context.Context, c textrt.Call) (textrt.Response, error)
	Invoke(ctx context.Context, i textrt.Invocation) (json.RawMessage, error)
} = (*upstream.Host)(nil)

// role answers every call with what a test says.
type role struct {
	call      func(context.Context, *runtimepb.CallRequest) (*runtimepb.CallResponse, error)
	challenge *runtimepb.CreateChallengeResponse
	config    func(*runtimepb.ReadConfigRequest) (*runtimepb.ReadConfigResponse, error)
	delegate  func(context.Context, *runtimepb.CallDelegateRequest) (*runtimepb.CallDelegateResponse, error)
	invoked   int
	// approval answers a request for one, and asked counts them.
	approval error
	asked    int
}

func (r *role) RequestApproval(context.Context, *connect.Request[runtimepb.RequestApprovalRequest]) (*connect.Response[runtimepb.RequestApprovalResponse], error) {
	r.asked++
	if r.approval != nil {
		return nil, r.approval
	}
	return connect.NewResponse(&runtimepb.RequestApprovalResponse{Approved: true}), nil
}

func (r *role) CallDelegate(ctx context.Context, q *connect.Request[runtimepb.CallDelegateRequest]) (*connect.Response[runtimepb.CallDelegateResponse], error) {
	res, err := r.delegate(ctx, q.Msg)
	if err != nil {
		return nil, err
	}
	return connect.NewResponse(res), nil
}

func (r *role) ReadConfig(_ context.Context, q *connect.Request[runtimepb.ReadConfigRequest]) (*connect.Response[runtimepb.ReadConfigResponse], error) {
	res, err := r.config(q.Msg)
	if err != nil {
		return nil, err
	}
	return connect.NewResponse(res), nil
}

func (r *role) Call(ctx context.Context, q *connect.Request[runtimepb.CallRequest]) (*connect.Response[runtimepb.CallResponse], error) {
	res, err := r.call(ctx, q.Msg)
	if err != nil {
		return nil, err
	}
	return connect.NewResponse(res), nil
}

func (r *role) CreateChallenge(context.Context, *connect.Request[runtimepb.CreateChallengeRequest]) (*connect.Response[runtimepb.CreateChallengeResponse], error) {
	return connect.NewResponse(r.challenge), nil
}

func (r *role) Invoke(context.Context, *connect.Request[runtimepb.InvokeRequest]) (*connect.Response[runtimepb.InvokeResponse], error) {
	r.invoked++
	return connect.NewResponse(&runtimepb.InvokeResponse{Result: &runtimepb.InvokeResponse_Output{Output: []byte(`1`)}}), nil
}

// spy is a prover that says in the proof what it was asked to prove.
type spy struct{ err error }

func (s spy) Proof(_ context.Context, procedure, session string, body [sha256.Size]byte) (string, error) {
	return procedure + " " + session + " " + hex.EncodeToString(body[:]), s.err
}

// start serves a role and returns its address and the headers and hashes of
// what it received.
func start(t *testing.T, r *role) (address string, received func() (http.Header, string)) {
	t.Helper()
	path, handler := runtimepbconnect.NewRuntimeGatewayServiceHandler(r)
	mux := http.NewServeMux()
	var header http.Header
	var hash string
	mux.HandleFunc(path, func(w http.ResponseWriter, q *http.Request) {
		body, err := io.ReadAll(q.Body)
		if err != nil {
			t.Error(err)
		}
		sum := sha256.Sum256(body)
		header, hash = q.Header.Clone(), hex.EncodeToString(sum[:])
		q.Body = io.NopCloser(strings.NewReader(string(body)))
		handler.ServeHTTP(w, q)
	})
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	return srv.URL, func() (http.Header, string) { return header, hash }
}

func host(t *testing.T, gatewayURL, apiURL string, p upstream.Prover, evidence func(context.Context) (upstream.Evidence, error)) *upstream.Host {
	t.Helper()
	c, err := upstream.NewClient(upstream.ClientOptions{HTTP: &http.Client{Transport: &http.Transport{}}, GatewayURL: gatewayURL, APIURL: apiURL, RuntimeID: "runtime-1", Prover: p})
	if err != nil {
		t.Fatal(err)
	}
	h, err := c.Session(upstream.Session{ID: "session-1", AppID: "app-1", EnvironmentID: "env-1", Channel: "ussd", Evidence: evidence})
	if err != nil {
		t.Fatal(err)
	}
	return h
}

func code(err error) plxerr.Code {
	c, _ := plxerr.CodeOf(err)
	return c
}

// A call is proven for its procedure, its session and the bytes that are sent;
// a function goes to the api role and a call to the gateway.
//
// Verifies: USSD-022, CHN-025.
func TestProof_USSD_022(t *testing.T) {
	t.Parallel()
	gateway := &role{call: func(context.Context, *runtimepb.CallRequest) (*runtimepb.CallResponse, error) {
		return &runtimepb.CallResponse{Status: 204}, nil
	}}
	api := &role{}
	gatewayURL, atGateway := start(t, gateway)
	apiURL, atAPI := start(t, api)
	h := host(t, gatewayURL, apiURL, spy{}, nil)
	if res, err := h.Call(t.Context(), textrt.Call{DataSource: "bank", Body: []byte(`{"a":1}`)}); err != nil || res.Status != 204 {
		t.Fatalf("%d, %v", res.Status, err)
	}
	header, hash := atGateway()
	if want := runtimepbconnect.RuntimeGatewayServiceCallProcedure + " session-1 " + hash; header.Get(runtimeproof.Header) != want || header.Get(runtimeproof.HeaderRuntimeID) != "runtime-1" {
		t.Errorf("the proof is over %q", header.Get(runtimeproof.Header))
	}
	if _, err := h.Invoke(t.Context(), textrt.Invocation{Function: "quote", Version: 1}); err != nil {
		t.Fatal(err)
	}
	header, hash = atAPI()
	if want := runtimepbconnect.RuntimeGatewayServiceInvokeProcedure + " session-1 " + hash; header.Get(runtimeproof.Header) != want {
		t.Errorf("the proof is over %q", header.Get(runtimeproof.Header))
	}
	if api.invoked != 1 || gateway.invoked != 0 {
		t.Error("a function did not run at the api role")
	}
	if _, err := host(t, gatewayURL, apiURL, spy{err: errors.New("the key is away")}, nil).Call(t.Context(), textrt.Call{}); err == nil || code(err) != 0 {
		t.Errorf("without a proof: %v", err)
	}
}

// The approval in the registered app is asked for at the api role, which keeps it,
// with a proof of its own. An answer that does not come is no approval.
//
// Verifies: USSD-028, USSD-022.
func TestApproved_USSD_028(t *testing.T) {
	t.Parallel()
	gateway, api := &role{}, &role{}
	gatewayURL, _ := start(t, gateway)
	apiURL, atAPI := start(t, api)
	h := host(t, gatewayURL, apiURL, spy{}, nil)
	transfer := session.Action{Subject: session.Subject{DataSource: "bank", Operation: "transfer"}, Summary: []byte(`{}`), UserID: "person-7"}
	if ok, err := h.Approved(t.Context(), transfer); !ok || err != nil {
		t.Fatalf("%v, %v", ok, err)
	}
	header, hash := atAPI()
	if want := runtimepbconnect.RuntimeGatewayServiceRequestApprovalProcedure + " session-1 " + hash; header.Get(runtimeproof.Header) != want {
		t.Errorf("the proof is over %q", header.Get(runtimeproof.Header))
	}
	if api.asked != 1 || gateway.asked != 0 {
		t.Error("the approval was not asked for at the api role")
	}
	api.approval = connect.NewError(connect.CodeUnavailable, errors.New("SECRET"))
	if ok, err := h.Approved(t.Context(), transfer); ok || err == nil || strings.Contains(err.Error(), "SECRET") {
		t.Errorf("a failed request: %v, %v", ok, err)
	}
	away := host(t, gatewayURL, apiURL, spy{}, func(context.Context) (upstream.Evidence, error) { return upstream.Evidence{}, errors.New("away") })
	if ok, err := away.Approved(t.Context(), transfer); ok || err == nil {
		t.Errorf("a session that cannot say who it is for: %v, %v", ok, err)
	}
}

// An answer is bounded by the limits in force for the app of the session, or by
// the client's for a session that brings none.
//
// Verifies: LIM-002.
func TestAnswerIsBounded_LIM_002(t *testing.T) {
	t.Parallel()
	url, _ := start(t, &role{call: func(context.Context, *runtimepb.CallRequest) (*runtimepb.CallResponse, error) {
		return &runtimepb.CallResponse{Status: 200, Body: []byte("0123456789")}, nil
	}})
	c, err := upstream.NewClient(upstream.ClientOptions{HTTP: &http.Client{Transport: &http.Transport{}}, GatewayURL: url, APIURL: url, RuntimeID: "runtime-1", Prover: spy{}})
	if err != nil {
		t.Fatal(err)
	}
	for most, want := range map[int64]plxerr.Code{0: 0, 10: 0, 9: plxerr.GatewayUpstreamFailed} {
		s := upstream.Session{ID: "session-1", AppID: "app-1", EnvironmentID: "env-1", Channel: "ussd"}
		if most > 0 {
			if s.Limits, err = limits.Defaults().Tighten(limits.GatewayResponseBytes, limits.ScopeApp, most); err != nil {
				t.Fatal(err)
			}
		}
		h, err := c.Session(s)
		if err != nil {
			t.Fatal(err)
		}
		if _, err := h.Call(t.Context(), textrt.Call{DataSource: "bank"}); code(err) != want || (err != nil) != (want != 0) {
			t.Errorf("under a limit of %d bytes: %v, want %v", most, err, want)
		}
	}
}

// An error is the gateway's code, the end of the budget, or no answer. It never
// repeats what the other role wrote.
//
// Verifies: CHN-020, SEC-092.
func TestErrors_CHN_020(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name   string
		answer func(ctx context.Context) error
		budget time.Duration
		want   plxerr.Code
		is     error
	}{
		{name: "a code of the gateway", answer: func(context.Context) error {
			return api.Error(plxerr.New(plxerr.GatewayUpstreamFailed, "SECRET"), "")
		}, want: plxerr.GatewayUpstreamFailed},
		{name: "a refused session token", answer: func(context.Context) error {
			return api.Error(plxerr.New(plxerr.SessionTokenInvalid, "SECRET"), "")
		}, want: plxerr.SessionTokenInvalid},
		{name: "an error without a code", answer: func(context.Context) error {
			return connect.NewError(connect.CodeUnavailable, errors.New("SECRET"))
		}},
		{name: "the budget of the reply is spent", budget: 50 * time.Millisecond, answer: func(ctx context.Context) error {
			<-ctx.Done()
			return ctx.Err()
		}, is: context.DeadlineExceeded},
		{name: "the gateway's own clock was faster", answer: func(context.Context) error {
			return connect.NewError(connect.CodeDeadlineExceeded, errors.New("SECRET"))
		}, is: context.DeadlineExceeded},
		{name: "the call was cancelled there", answer: func(context.Context) error {
			return connect.NewError(connect.CodeCanceled, errors.New("SECRET"))
		}, is: context.Canceled},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			url, _ := start(t, &role{call: func(ctx context.Context, _ *runtimepb.CallRequest) (*runtimepb.CallResponse, error) {
				return nil, tc.answer(ctx)
			}})
			ctx := t.Context()
			if tc.budget > 0 {
				var cancel context.CancelFunc
				ctx, cancel = context.WithTimeout(ctx, tc.budget)
				defer cancel()
			}
			_, err := host(t, url, url, spy{}, nil).Call(ctx, textrt.Call{DataSource: "bank"})
			if err == nil || code(err) != tc.want || (tc.is != nil && !errors.Is(err, tc.is)) {
				t.Errorf("%v, want %v or %v", err, tc.want, tc.is)
			}
			if err != nil && strings.Contains(err.Error(), "SECRET") {
				t.Error("the error repeats what the gateway wrote")
			}
		})
	}
	gone := httptest.NewServer(http.NotFoundHandler())
	gone.Close()
	if _, err := host(t, gone.URL, gone.URL, spy{}, nil).Call(t.Context(), textrt.Call{}); err == nil || code(err) != 0 {
		t.Errorf("a role that is away: %v", err)
	}
}

// What cannot be a confirmed transaction does not leave the process, and a
// summary the person was not shown is not approved.
//
// Verifies: USSD-027.
func TestApproval_USSD_027(t *testing.T) {
	t.Parallel()
	calls := 0
	var got *runtimepb.Approval
	r := &role{
		call: func(_ context.Context, m *runtimepb.CallRequest) (*runtimepb.CallResponse, error) {
			calls++
			got = m.GetApproval()
			return &runtimepb.CallResponse{Status: 200}, nil
		},
		challenge: &runtimepb.CreateChallengeResponse{ChallengeId: "ch-1", Summary: []byte(`{"amount":"5.00","fee":"1.00"}`)},
	}
	url, _ := start(t, r)
	h := host(t, url, url, spy{}, nil)
	for name, a := range map[string]textrt.Approval{
		"no statement": {ChallengeID: "ch-1"}, "no JSON": {ChallengeID: "ch-1", Signature: []byte("x")}, "no challenge": {Signature: []byte(`{}`)},
	} {
		if _, err := h.Call(t.Context(), textrt.Call{Approval: &a}); code(err) != plxerr.USSDApprovalInvalid {
			t.Errorf("%s: %v", name, err)
		}
	}
	if calls != 0 {
		t.Error("a call without a valid approval was sent")
	}
	statement, err := json.Marshal(delegate.WireApproval{Signature: "sig", KeyID: "key-1", SignedAt: "2026-12-23T10:00:00Z"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := h.Call(t.Context(), textrt.Call{Approval: &textrt.Approval{ChallengeID: "ch-1", Signature: statement}}); err != nil {
		t.Fatal(err)
	}
	if got.GetChallengeId() != "ch-1" || got.GetSignature() != "sig" || got.GetKeyId() != "key-1" || got.GetSignedAt() != "2026-12-23T10:00:00Z" {
		t.Error("the approval changed on its way")
	}
	if _, err := h.Challenge(t.Context(), textrt.Transaction{Summary: []byte(`{"amount":"5.00"}`)}); code(err) != plxerr.USSDApprovalInvalid {
		t.Errorf("a summary the person was not shown: %v", err)
	}
	if id, err := h.Challenge(t.Context(), textrt.Transaction{Summary: r.challenge.GetSummary()}); err != nil || id != "ch-1" {
		t.Errorf("%q, %v", id, err)
	}
}

// What is known of the person is asked for before each call, and its error ends
// the call.
//
// Verifies: USSD-022.
func TestEvidence_USSD_022(t *testing.T) {
	t.Parallel()
	var got *runtimepb.Session
	url, _ := start(t, &role{call: func(_ context.Context, m *runtimepb.CallRequest) (*runtimepb.CallResponse, error) {
		got = m.GetSession()
		return &runtimepb.CallResponse{}, nil
	}})
	evidence, expired := upstream.Evidence{}, error(nil)
	h := host(t, url, url, spy{}, func(context.Context) (upstream.Evidence, error) { return evidence, expired })
	evidence = upstream.Evidence{Token: delegate.NewToken("token-1"), Factors: []string{"sim"}, SIMUnknown: true, ExceptionID: "exc-1"}
	if _, err := h.Call(t.Context(), textrt.Call{}); err != nil {
		t.Fatal(err)
	}
	if got.GetUserToken() != "token-1" || len(got.GetFactors()) != 1 || !got.GetSimUnknown() || got.GetExceptionId() != "exc-1" ||
		got.GetAppId() != "app-1" || got.GetEnvironmentId() != "env-1" || got.GetChannel() != "ussd" {
		t.Error("the session is not the one of the evidence")
	}
	got, expired = nil, plxerr.New(plxerr.SessionTokenInvalid, "it has expired")
	for name, call := range map[string]func() error{
		"a call":      func() error { _, err := h.Call(t.Context(), textrt.Call{}); return err },
		"a function":  func() error { _, err := h.Invoke(t.Context(), textrt.Invocation{}); return err },
		"a challenge": func() error { _, err := h.Challenge(t.Context(), textrt.Transaction{}); return err },
	} {
		if err := call(); code(err) != plxerr.SessionTokenInvalid || got != nil {
			t.Errorf("%s with an expired token: %v", name, err)
		}
	}
}

// Verifies: USSD-022.
func TestNewClient_USSD_022(t *testing.T) {
	t.Parallel()
	if _, err := upstream.NewClient(upstream.ClientOptions{}); err == nil {
		t.Error("a client that cannot reach or prove anything was made")
	}
	c, err := upstream.NewClient(upstream.ClientOptions{HTTP: &http.Client{Transport: &http.Transport{}}, GatewayURL: "http://g", APIURL: "http://a", RuntimeID: "r", Prover: spy{}})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := c.Session(upstream.Session{}); err == nil {
		t.Error("a session without an identifier was made")
	}
}

// A live value is read at the gateway with a proof of its own, and one that
// cannot be read keeps the gateway's code and none of its text.
//
// Verifies: DAT-090, USSD-022.
func TestReadConfig_DAT_090(t *testing.T) {
	t.Parallel()
	gateway := &role{config: func(q *runtimepb.ReadConfigRequest) (*runtimepb.ReadConfigResponse, error) {
		if q.GetSession().GetAppId() != "app-1" || q.GetSession().GetEnvironmentId() != "env-1" || q.GetKey() != "feeRate" {
			return nil, connect.NewError(connect.CodeUnavailable, errors.New("SECRET"))
		}
		return &runtimepb.ReadConfigResponse{Type: "decimal", Value: []byte(`"0.015"`)}, nil
	}}
	gatewayURL, atGateway := start(t, gateway)
	apiURL, _ := start(t, &role{})
	h := host(t, gatewayURL, apiURL, spy{}, nil)
	if v, err := h.ReadConfig(t.Context(), "feeRate"); err != nil || v.Type != "decimal" || string(v.Value) != `"0.015"` {
		t.Errorf("%s %s, %v", v.Type, v.Value, err)
	}
	header, hash := atGateway()
	if want := runtimepbconnect.RuntimeGatewayServiceReadConfigProcedure + " session-1 " + hash; header.Get(runtimeproof.Header) != want {
		t.Errorf("the proof is over %q", header.Get(runtimeproof.Header))
	}
	if v, err := h.ReadConfig(t.Context(), "other"); err == nil || strings.Contains(err.Error(), "SECRET") || v.Value != nil {
		t.Errorf("a failed read: %v", err)
	}
}

// The delegate of an app that is a function is called through the api role, in
// the proven name of the session and without what the session knows of its
// person. A failure is its code and no more, and a call ends in the time an
// endpoint would have.
//
// Verifies: USSD-020, CHN-017, CHN-020.
func TestDelegate_USSD_020(t *testing.T) {
	t.Parallel()
	const told = "ROLE-SECRET"
	reply, failure := []byte(`{"v":1}`), error(nil)
	hang := false
	var got []*runtimepb.CallDelegateRequest
	apiRole := &role{delegate: func(ctx context.Context, q *runtimepb.CallDelegateRequest) (*runtimepb.CallDelegateResponse, error) {
		got = append(got, q)
		if hang {
			<-ctx.Done()
			return nil, ctx.Err()
		}
		return &runtimepb.CallDelegateResponse{Reply: reply}, failure
	}}
	apiURL, atAPI := start(t, apiRole)
	set, err := limits.Defaults().Tighten(limits.UserDataDelegateTimeout, limits.ScopeInstallation, 100)
	if err != nil {
		t.Fatal(err)
	}
	c, err := upstream.NewClient(upstream.ClientOptions{
		HTTP: &http.Client{Transport: &http.Transport{}}, GatewayURL: "http://127.0.0.1:1", APIURL: apiURL, RuntimeID: "runtime-1", Prover: spy{}, Limits: set,
	})
	if err != nil {
		t.Fatal(err)
	}
	h, err := c.Session(upstream.Session{
		ID: "session-1", AppID: "app-1", EnvironmentID: "env-1", Channel: "ussd",
		Evidence: func(context.Context) (upstream.Evidence, error) { return upstream.Evidence{}, errors.New("asked") },
	})
	if err != nil {
		t.Fatal(err)
	}
	for purpose, d := range map[string]delegate.Transport{"auth": h.AuthDelegate(), "storage": h.StorageDelegate()} {
		out, err := d.Do(t.Context(), "get", []byte(`{"op":"get"}`))
		if err != nil || string(out) != string(reply) {
			t.Errorf("%s: %s, %v", purpose, out, err)
		}
		q := got[len(got)-1]
		if s := q.GetSession(); q.GetPurpose() != purpose || string(q.GetRequest()) != `{"op":"get"}` || s.GetAppId() != "app-1" || s.GetEnvironmentId() != "env-1" || s.GetChannel() != "ussd" {
			t.Errorf("%s: the call changed on its way", purpose)
		}
		header, hash := atAPI()
		if want := runtimepbconnect.RuntimeGatewayServiceCallDelegateProcedure + " session-1 " + hash; header.Get(runtimeproof.Header) != want {
			t.Errorf("%s: the proof is over %q", purpose, header.Get(runtimeproof.Header))
		}
	}
	reply = []byte(strings.Repeat("1", int(set.Get(limits.UssdDelegateResponseBytes))+1))
	if out, err := h.AuthDelegate().Do(t.Context(), "identify", nil); err == nil || out != nil {
		t.Error("a reply over the limit was taken")
	}
	failure = connect.NewError(connect.CodeUnavailable, errors.New(told))
	if _, err := h.AuthDelegate().Do(t.Context(), "identify", nil); err == nil || strings.Contains(err.Error(), told) {
		t.Errorf("a failure repeats what the role said, or is none: %v", err)
	}
	hang = true
	if _, err := h.StorageDelegate().Do(t.Context(), "get", nil); !errors.Is(err, context.DeadlineExceeded) {
		t.Errorf("a role that does not answer: %v", err)
	}
}
