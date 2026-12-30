// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway_test

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"io"
	"net/http"
	"slices"
	"strings"
	"testing"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimegateway"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	storagetest "github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
	identity "github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

const (
	caller    = "+251911234567"
	callerPIN = "73519"
)

// inService are the delegates of the app app-1 in env-1; one without a
// transport is none.
type inService struct {
	auth, storage identity.ServiceDelegate
	err           error
}

func (s *inService) of(d identity.ServiceDelegate, app, environment string) (identity.ServiceDelegate, bool, error) {
	return d, d.Transport != "" && app == "app-1" && environment == "env-1", s.err
}

func (s *inService) AuthDelegate(_ context.Context, app, environment string) (identity.ServiceDelegate, bool, error) {
	return s.of(s.auth, app, environment)
}

func (s *inService) StorageDelegate(_ context.Context, app, environment string) (identity.ServiceDelegate, bool, error) {
	return s.of(s.storage, app, environment)
}

// viaFunctions is an app whose delegates are both functions.
func viaFunctions() *inService {
	return &inService{
		auth:    identity.ServiceDelegate{Transport: identity.TransportFunction, Function: "bank.auth"},
		storage: identity.ServiceDelegate{Transport: identity.TransportFunction, Function: "bank.store"},
	}
}

// delegating is a rig whose app has delegates.
func delegating(t *testing.T, d *inService, server func(context.Context, function.ServerCall) (function.Result, error)) *rig {
	t.Helper()
	return newRig(t, func(r *rig, o *runtimegateway.Options) {
		o.Delegates, r.functions.server = d, server
	})
}

// echo is a function that answers with a reply no contract knows.
func echo(context.Context, function.ServerCall) (function.Result, error) {
	return function.Result{Output: []byte(`{"v":1}`)}, nil
}

// The auth delegate and the storage delegate of an app may be Plux Functions.
// Every operation then goes through the api role to the function that is
// registered, with nobody's privileges, and works as over an endpoint.
//
// Verifies: USSD-020, CHN-017, CHN-025.
func TestCallDelegate_USSD_020(t *testing.T) {
	t.Parallel()
	bank, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(bank.Close)
	bank.SetAccount(caller, delegatetest.Account{PIN: callerPIN, UserID: "cust-1"})
	client, err := bank.Client(time.Minute)
	if err != nil {
		t.Fatal(err)
	}
	auth, err := delegate.NewHTTPS(bank.Endpoint(), client, 1<<16)
	if err != nil {
		t.Fatal(err)
	}
	records, err := storagetest.New(storagetest.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(records.Close)
	r := delegating(t, viaFunctions(), func(ctx context.Context, c function.ServerCall) (out function.Result, err error) {
		if c.Function == "bank.auth" {
			var q delegate.WireRequest
			if err := json.Unmarshal(c.Input, &q); err != nil {
				return out, err //nolint:wrapcheck // a test
			}
			out.Output, err = auth.Do(ctx, q.Op, c.Input)
			return out, err //nolint:wrapcheck // a test
		}
		reply, err := records.Answer(c.Input)
		if err != nil {
			return out, err //nolint:wrapcheck // a test
		}
		out.Output, err = json.Marshal(reply)
		return out, err //nolint:wrapcheck // a test
	})
	// The session's evidence comes from the delegate, so it is not asked for.
	h := r.host(upstream.Evidence{}, func(_ *upstream.ClientOptions, s *upstream.Session) {
		s.Evidence = func(context.Context) (upstream.Evidence, error) {
			t.Error("the call of a delegate asks the session for its evidence")
			return upstream.Evidence{}, nil
		}
	})

	calls, err := delegate.New(delegate.Config{Transport: h.AuthDelegate(), MaxTokenLifetime: time.Minute, MaxReplyBytes: 1 << 16})
	if err != nil {
		t.Fatal(err)
	}
	from := delegate.Caller{App: "app-1", Environment: "production", Channel: gateway.ChannelUSSD, Session: sessionID, MSISDN: caller}
	if who, err := calls.Identify(t.Context(), from); err != nil || !who.Known || who.UserID != "cust-1" {
		t.Errorf("identify: known %t, %v", who.Known, err)
	}
	if got, err := calls.Verify(t.Context(), from, delegate.Verification{PIN: seal(t, bank), ProofKey: r.registry.jkt}); err != nil || got.Outcome != delegate.OK || got.Token.Reveal() == "" {
		t.Errorf("verify: %s, %v", got.Outcome, err)
	}
	if err := calls.SetConsent(t.Context(), from, true); err != nil || bank.Consent(caller) != delegate.ConsentGranted {
		t.Errorf("consent: %s, %v", bank.Consent(caller), err)
	}
	for _, c := range r.functions.delegated() {
		if c.OrganizationID != "org-1" || c.AppID != "app-1" || c.EnvironmentID != "env-1" || c.Function != "bank.auth" || c.Alias != "" {
			t.Error("a call names another function, app or environment")
		}
	}

	stores, err := userdata.NewDelegated(userdata.DelegatedOptions{
		Delegates: func(context.Context, string, string) ([]userdata.Delegate, error) {
			return []userdata.Delegate{{EnvironmentID: "env-1", App: "app-1", Environment: "production", Transport: h.StorageDelegate()}}, nil
		},
		Limits: func(context.Context, string, string) (limits.Set, error) { return limits.Defaults(), nil },
	})
	if err != nil {
		t.Fatal(err)
	}
	store, err := stores.For(userdata.Scope{Organization: "org-1", App: "app-1", Environment: "env-1", User: "cust-1"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := store.Put(t.Context(), "notes", textrt.Record{Key: "a", Value: json.RawMessage(`"kept"`)}); err != nil {
		t.Errorf("put: %v", err)
	}
	if got, err := store.Get(t.Context(), "notes", "a"); err != nil || string(got.Value) != `"kept"` {
		t.Errorf("get: %v", err)
	}
	if served := r.functions.delegated(); len(served) != 2 || served[0].Function != "bank.store" || served[1].Function != "bank.store" {
		t.Errorf("the storage delegate was called %d times, want 2", len(served))
	}
}

// seal seals the PIN of the caller for the bank.
func seal(t *testing.T, bank *delegatetest.Server) pinenv.Envelope {
	t.Helper()
	out, err := pinenv.Seal([]byte(callerPIN), bank.PINKey(), delegatetest.PINKeyID, pinenv.Binding{App: "app-1", Environment: "production", Session: sessionID, Nonce: [pinenv.NonceSize]byte{1}}, nil)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// Only the enrolled runtime, with a proof of a session over the very message,
// calls the delegates, and only those of an app it serves that are functions
// in service. In every other case no function runs.
//
// Verifies: USSD-020, USSD-022, USSD-031.
func TestCallDelegate_Refusals_USSD_022(t *testing.T) {
	t.Parallel()
	endpoint := identity.ServiceDelegate{Transport: identity.TransportHTTPS, Endpoint: "https://bank.example/", Function: "bank.auth"}
	type client = func(*rig, *upstream.ClientOptions, *upstream.Session)
	for name, tc := range map[string]struct {
		delegates *inService
		client    client
		tamper    func(*http.Request, []byte) []byte
		// auth and storage are the refusals for each purpose.
		auth, storage plxerr.Code
	}{
		"another certificate": {
			client: func(r *rig, o *upstream.ClientOptions, _ *upstream.Session) {
				cert := r.ca.issue(r.t, "ussd")
				o.HTTP = r.client(&cert)
			}, auth: plxerr.ServerRuntimeRefused, storage: plxerr.ServerRuntimeRefused,
		},
		"a proof without a session": {
			client: func(r *rig, o *upstream.ClientOptions, _ *upstream.Session) {
				o.Prover = sessionless{prover{keys: r.keys}}
			},
			auth: plxerr.ServerRuntimeRefused, storage: plxerr.ServerRuntimeRefused,
		},
		"an old proof": {
			client: func(r *rig, o *upstream.ClientOptions, _ *upstream.Session) {
				o.Prover = prover{keys: r.keys, age: time.Hour}
			}, auth: plxerr.ServerRuntimeRefused, storage: plxerr.ServerRuntimeRefused,
		},
		"a proof of another message": {
			tamper: func(_ *http.Request, body []byte) []byte {
				return bytes.Replace(body, []byte("+251"), []byte("+254"), 1)
			},
			auth: plxerr.ServerRuntimeRefused, storage: plxerr.ServerRuntimeRefused,
		},
		"an app the runtime does not serve": {
			client: func(_ *rig, _ *upstream.ClientOptions, s *upstream.Session) { s.AppID = "app-2" },
			auth:   plxerr.ServerRuntimeRefused, storage: plxerr.ServerRuntimeRefused,
		},
		"an environment that is not the app's": {
			client: func(_ *rig, _ *upstream.ClientOptions, s *upstream.Session) { s.EnvironmentID = "env-2" },
			auth:   plxerr.ServerRuntimeRefused, storage: plxerr.ServerRuntimeRefused,
		},
		"delegates that are endpoints": {
			delegates: &inService{auth: endpoint, storage: endpoint}, auth: plxerr.AuthDelegateFailed, storage: plxerr.UserDataDelegateFailed,
		},
		"no delegates": {delegates: &inService{}, auth: plxerr.AuthDelegateFailed, storage: plxerr.UserDataDelegateFailed},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			d := tc.delegates
			if d == nil {
				d = viaFunctions()
			}
			r := delegating(t, d, echo)
			h := r.host(upstream.Evidence{}, func(o *upstream.ClientOptions, s *upstream.Session) {
				if tc.client != nil {
					tc.client(r, o, s)
				}
			})
			r.wire.tamper = tc.tamper
			request := []byte(`{"v":1,"op":"identify","msisdn":"` + caller + `"}`)
			if _, err := h.AuthDelegate().Do(t.Context(), delegate.OpIdentify, request); code(err) != tc.auth {
				t.Errorf("auth: %v, want %v", err, tc.auth)
			}
			if _, err := h.StorageDelegate().Do(t.Context(), string(userdata.DelegateGet), request); code(err) != tc.storage {
				t.Errorf("storage: %v, want %v", err, tc.storage)
			}
			if n := len(r.functions.delegated()); n != 0 {
				t.Errorf("a function ran %d times", n)
			}
		})
	}
}

// sessionless proves calls for no session.
type sessionless struct{ prover }

func (s sessionless) Proof(ctx context.Context, procedure, _ string, body [sha256.Size]byte) (string, error) {
	return s.prover.Proof(ctx, procedure, "", body)
}

// ask sends a message as it is, with a sound proof.
func (r *rig) ask(m *runtimepb.CallDelegateRequest) error {
	r.t.Helper()
	next := r.http.Transport
	signed := roundTripper(func(q *http.Request) (*http.Response, error) {
		body, err := io.ReadAll(q.Body)
		if err != nil {
			return nil, err //nolint:wrapcheck // a test
		}
		proof, err := prover{keys: r.keys}.Proof(q.Context(), runtimepbconnect.RuntimeGatewayServiceCallDelegateProcedure, sessionID, sha256.Sum256(body))
		if err != nil {
			return nil, err
		}
		q.Header.Set(runtimeproof.HeaderRuntimeID, runtimeID)
		q.Header.Set(runtimeproof.Header, proof)
		q.Body = io.NopCloser(bytes.NewReader(body))
		return next.RoundTrip(q) //nolint:wrapcheck // a test
	})
	m.Session = &runtimepb.Session{AppId: "app-1", EnvironmentId: "env-1", Channel: gateway.ChannelUSSD}
	_, err := runtimepbconnect.NewRuntimeGatewayServiceClient(&http.Client{Transport: signed}, r.wire.base).CallDelegate(r.t.Context(), connect.NewRequest(m))
	return err //nolint:wrapcheck // a test
}

// A request or a reply over the limit of the delegate goes no further, a
// purpose nobody knows is refused, and a process without a runner says so.
//
// Verifies: USSD-020, LIM-001.
func TestCallDelegate_Bounds_LIM_001(t *testing.T) {
	t.Parallel()
	most := limits.Defaults().Get(limits.UssdDelegateResponseBytes)
	r := delegating(t, viaFunctions(), func(context.Context, function.ServerCall) (function.Result, error) {
		return function.Result{Output: bytes.Repeat([]byte("1"), int(most)+1)}, nil
	})
	if err := r.ask(&runtimepb.CallDelegateRequest{Purpose: "auth", Request: bytes.Repeat([]byte("1"), int(most)+1)}); connect.CodeOf(err) != connect.CodeResourceExhausted {
		t.Errorf("a request over the limit: %v", err)
	}
	if err := r.ask(&runtimepb.CallDelegateRequest{Purpose: "bank.auth"}); connect.CodeOf(err) != connect.CodeInvalidArgument {
		t.Errorf("a purpose nobody knows: %v", err)
	}
	if n := len(r.functions.delegated()); n != 0 {
		t.Errorf("a function ran %d times", n)
	}
	h := r.host(upstream.Evidence{}, nil)
	if _, err := h.AuthDelegate().Do(t.Context(), delegate.OpIdentify, []byte(`{}`)); code(err) != plxerr.AuthDelegateFailed {
		t.Errorf("a reply over the limit of the auth delegate: %v", err)
	}
	if reply, err := h.StorageDelegate().Do(t.Context(), string(userdata.DelegateGet), []byte(`{}`)); err != nil || int64(len(reply)) != most+1 {
		t.Errorf("the storage delegate has a limit of its own: %v", err)
	}
	for name, edit := range map[string]func(*rig, *runtimegateway.Options){
		"no runner":   func(_ *rig, o *runtimegateway.Options) { o.Delegates, o.Functions = viaFunctions(), nil },
		"no registry": func(*rig, *runtimegateway.Options) {},
	} {
		if err := newRig(t, edit).ask(&runtimepb.CallDelegateRequest{Purpose: "auth"}); connect.CodeOf(err) != connect.CodeUnimplemented {
			t.Errorf("%s: %v", name, err)
		}
	}
	broken := viaFunctions()
	broken.err = errors.New("the database is away")
	if err := delegating(t, broken, echo).ask(&runtimepb.CallDelegateRequest{Purpose: "auth"}); err == nil || strings.Contains(err.Error(), "database") {
		t.Errorf("without the registry's answer: %v", err)
	}
}

// What a function says about a failure can name the person. Neither it nor the
// PIN nor the number reaches an error or the log; a function that takes too
// long is given up in the time an endpoint has.
//
// Verifies: SEC-092, USSD-021, CHN-020.
func TestCallDelegate_NothingIsTold_SEC_092(t *testing.T) {
	t.Parallel()
	bank, err := delegatetest.New(delegatetest.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(bank.Close)
	short, err := limits.Defaults().Tighten(limits.UssdAPIBudget, limits.ScopeInstallation, 200)
	if err != nil {
		t.Fatal(err)
	}
	const told = "FUNCTION-SECRET"
	for name, tc := range map[string]struct {
		server func(context.Context, function.ServerCall) (function.Result, error)
		limits limits.Set
		late   bool
	}{
		"an error of the platform": {server: func(_ context.Context, c function.ServerCall) (function.Result, error) {
			return function.Result{}, plxerr.New(plxerr.FunctionTimeout, "%s %s", told, c.Input)
		}},
		"an error without a code": {server: func(_ context.Context, c function.ServerCall) (function.Result, error) {
			return function.Result{}, errors.New(told + string(c.Input))
		}},
		"an error of its own": {server: func(_ context.Context, c function.ServerCall) (function.Result, error) {
			return function.Result{Business: &function.BusinessError{Code: told, MessageKey: caller, Params: c.Input}}, nil
		}},
		"no reply of the contract": {server: func(_ context.Context, c function.ServerCall) (function.Result, error) {
			return function.Result{Output: slices.Concat([]byte(told), c.Input)}, nil
		}},
		"no answer in time": {server: func(ctx context.Context, _ function.ServerCall) (function.Result, error) {
			<-ctx.Done()
			return function.Result{}, errors.New(told)
		}, limits: short, late: true},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := delegating(t, viaFunctions(), tc.server)
			h := r.host(upstream.Evidence{}, func(o *upstream.ClientOptions, _ *upstream.Session) { o.Limits = tc.limits })
			calls, err := delegate.New(delegate.Config{Transport: h.AuthDelegate(), MaxTokenLifetime: time.Minute, MaxReplyBytes: 1 << 16})
			if err != nil {
				t.Fatal(err)
			}
			envelope := seal(t, bank)
			sealed, err := json.Marshal(envelope)
			if err != nil {
				t.Fatal(err)
			}
			_, err = calls.Verify(t.Context(), delegate.Caller{
				App: "app-1", Environment: "production", Channel: gateway.ChannelUSSD, Session: sessionID, MSISDN: caller,
			}, delegate.Verification{PIN: envelope})
			if code(err) != plxerr.AuthDelegateFailed || errors.Is(err, context.DeadlineExceeded) != tc.late {
				t.Fatalf("%v, want PLX-6311", err)
			}
			served := r.functions.delegated()
			if len(served) != 1 || !bytes.Contains(served[0].Input, sealed) || bytes.Contains(served[0].Input, []byte(callerPIN)) {
				t.Fatalf("the function ran %d times, or without the sealed PIN", len(served))
			}
			texts := map[string]string{"the error": err.Error()}
			if !tc.late {
				// The runtime drops what the role says, so the role's own
				// answer is looked at as well.
				if raw := r.ask(&runtimepb.CallDelegateRequest{Purpose: "auth", Request: served[0].Input}); raw != nil {
					texts["the answer of the role"] = raw.Error()
				}
			}
			texts["the log"] = r.log.String()
			for where, text := range texts {
				for _, s := range []string{told, callerPIN, strings.TrimPrefix(caller, "+"), string(sealed)} {
					if strings.Contains(text, s) {
						t.Errorf("%s holds something of the call", where)
					}
				}
			}
		})
	}
}
