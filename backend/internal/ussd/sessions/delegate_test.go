// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"context"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"net/http"
	"net/http/httptest"
	"strings"
	"sync"
	"testing"
	"time"

	connectrpc "connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	storagedelegate "github.com/nightCode42/plux3/backend/internal/userdata/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

// functionRole is the api role, whose functions answer as the bank does.
type functionRole struct {
	runtimepbconnect.UnimplementedRuntimeGatewayServiceHandler

	t    *testing.T
	bank *institution
	// serve says that the delegates of the bank are functions.
	serve bool

	mu sync.Mutex
	// fail is what a function fails with, if it does, and calls counts them by
	// purpose and operation.
	fail  error
	calls map[string]int
}

func (f *functionRole) CallDelegate(ctx context.Context, q *connectrpc.Request[runtimepb.CallDelegateRequest]) (*connectrpc.Response[runtimepb.CallDelegateResponse], error) {
	var told struct{ Op, App, Environment string }
	if err := json.Unmarshal(q.Msg.GetRequest(), &told); err != nil {
		return nil, connectrpc.NewError(connectrpc.CodeInvalidArgument, errors.New("no request of the contract"))
	}
	// The platform is told the environment by its identifier, and the
	// institution by its key.
	if s := q.Msg.GetSession(); s.GetAppId() != bank.App || s.GetEnvironmentId() != bank.Environment || s.GetUserToken() != "" || told.App != bank.App || told.Environment != "production" {
		f.t.Errorf("the call is for %q and tells the function %q", s.GetEnvironmentId(), told.Environment)
	}
	f.mu.Lock()
	defer f.mu.Unlock()
	if f.calls == nil {
		f.calls = map[string]int{}
	}
	f.calls[q.Msg.GetPurpose()+" "+told.Op]++
	if f.fail != nil {
		return nil, f.fail
	}
	l := f.bank.server.Listener
	if q.Msg.GetPurpose() == "storage" {
		l = f.bank.storage.Listener
	}
	reply, err := answer(ctx, l, told.Op, q.Msg.GetRequest())
	if err != nil {
		return nil, err
	}
	return connectrpc.NewResponse(&runtimepb.CallDelegateResponse{Reply: reply}), nil
}

// answer has the reference delegate behind a listener answer.
func answer(ctx context.Context, l *delegatetest.Listener, op string, request []byte) ([]byte, error) {
	client, err := l.Client(time.Minute)
	if err != nil {
		return nil, err //nolint:wrapcheck // a test
	}
	to, err := delegate.NewHTTPS(l.Endpoint(), client, 1<<20)
	if err != nil {
		return nil, err //nolint:wrapcheck // a test
	}
	return to.Do(ctx, op, request) //nolint:wrapcheck // a test
}

// count is how often a purpose and operation was called.
func (f *functionRole) count(call string) int {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.calls[call]
}

// failing has every function fail.
func (f *functionRole) failing(err error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.fail = err
}

// unproven makes proofs nobody checks: the proof is package runtimegateway's.
type unproven struct{}

func (unproven) Proof(context.Context, string, string, [sha256.Size]byte) (string, error) {
	return "proof", nil
}

// client starts the role and returns the way of a runtime to it.
func (f *functionRole) client(t *testing.T) *upstream.Client {
	t.Helper()
	mux := http.NewServeMux()
	mux.Handle(runtimepbconnect.NewRuntimeGatewayServiceHandler(f))
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	c, err := upstream.NewClient(upstream.ClientOptions{
		HTTP: &http.Client{Transport: srv.Client().Transport}, GatewayURL: "http://127.0.0.1:1", APIURL: srv.URL, RuntimeID: "runtime-1", Prover: unproven{},
	})
	if err != nil {
		t.Fatal(err)
	}
	return c
}

// Verifies: USSD-020, USSD-021, SEC-092.
//
// An institution whose auth delegate is a Plux Function knows its customers,
// verifies their PIN and approves a payment as one with an endpoint. When the
// function fails nobody is known, and what it says is nowhere.
func TestTheAuthDelegateIsAFunction_USSD_020(t *testing.T) {
	t.Parallel()
	bank, option := withInstitution(t)
	bank.functions.serve = true
	r := newRig(t, option)
	r.dial("*847#").choose("Vault").sees("Tier 2")
	r.choose("Sign in").types(wrongPIN).sees("Attempts left")
	r.types(goodPIN).sees("signed in", "!not signed in")
	r.choose("Pay").types(goodPIN).sees("paid r-1")
	if bank.functions.count("auth identify") == 0 || bank.functions.count("auth verify") != 3 {
		t.Errorf("the function identified %d times and verified %d times", bank.functions.count("auth identify"), bank.functions.count("auth verify"))
	}
	token := bank.evidence[len(bank.evidence)-1].Token.Reveal()
	if token == "" {
		t.Error("the payment went without the token of the function")
	}

	bank.functions.failing(connectrpc.NewError(connectrpc.CodeUnknown, errors.New("SECRET "+number+" "+goodPIN)))
	r.dial("*847#").choose("Vault").sees("Tier 0", "!SECRET")
	r.choose("Sign in").types(goodPIN).sees("not signed in", "!SECRET")
	r.silent(number, goodPIN, wrongPIN, token, "cust-8841", "SECRET")
}

// Verifies: CHN-017, SEC-092.
//
// A storage delegate that is a function keeps the records of a person, and its
// failure is PLX-5600 without what it said.
func TestTheStorageDelegateIsAFunction_CHN_017(t *testing.T) {
	t.Parallel()
	in, option := withInstitution(t)
	in.functions.serve = true
	newRig(t, option)
	step := sessions.Step{
		Scope: textchan.Scope{Organization: bank.Organization, App: bank.App, Environment: bank.Environment, Session: "session-1"},
	}
	if _, err := in.people.Storage(t.Context(), step); !coded(err, plxerr.UserDataDelegateFailed) {
		t.Errorf("without a delegate: %v, want PLX-5600", err)
	}
	server, err := storagedelegate.New(storagedelegate.Options{})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(server.Close)
	in.storage = server
	if _, err := in.people.Storage(t.Context(), step); !coded(err, plxerr.UserDataDelegateFailed) {
		t.Errorf("without a release: %v, want PLX-5600", err)
	}
	step.Serving = &release.Serving{Environment: "production"}
	stores, err := userdata.NewDelegated(userdata.DelegatedOptions{
		Delegates: func(ctx context.Context, _, _ string) ([]userdata.Delegate, error) {
			d, err := in.people.Storage(ctx, step)
			return []userdata.Delegate{d}, err
		},
		Limits: func(context.Context, string, string) (limits.Set, error) { return limits.Defaults(), nil },
	})
	if err != nil {
		t.Fatal(err)
	}
	store, err := stores.For(userdata.Scope{Organization: bank.Organization, App: bank.App, Environment: bank.Environment, User: "cust-8841"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := store.Put(t.Context(), "notes", textrt.Record{Key: "a", Value: json.RawMessage(`"kept"`)}); err != nil {
		t.Fatal(err)
	}
	if got, err := store.Get(t.Context(), "notes", "a"); err != nil || string(got.Value) != `"kept"` {
		t.Errorf("the record is %s, %v", got.Value, err)
	}
	if in.functions.count("storage put") != 1 || in.functions.count("storage get") != 1 {
		t.Error("the function was not asked once for each operation")
	}
	in.functions.failing(connectrpc.NewError(connectrpc.CodeUnknown, errors.New("SECRET cust-8841")))
	if _, err := store.Get(t.Context(), "notes", "a"); !coded(err, plxerr.UserDataDelegateFailed) || strings.Contains(err.Error(), "SECRET") || strings.Contains(err.Error(), "cust-8841") {
		t.Error("the failure of a function is not PLX-5600, or repeats what it said")
	}
}

func coded(err error, want plxerr.Code) bool {
	code, ok := plxerr.CodeOf(err)
	return ok && code == want
}
