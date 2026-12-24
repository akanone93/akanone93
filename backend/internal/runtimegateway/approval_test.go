// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway_test

import (
	"errors"
	"fmt"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimegateway"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

const transferSummary = `{"amount":"50.00","currency":"GHS","payee":"SUMMARY-SECRET"}`

func waitingTransfer(edit func(*session.Action)) session.Action {
	a := session.Action{Subject: session.Subject{DataSource: "bank", Operation: "transfer"}, Summary: []byte(transferSummary), UserID: "person-7"}
	if edit != nil {
		edit(&a)
	}
	return a
}

// A session asks the api role for the approval of the person its token names, or,
// before there is a token, of the one the institution named; the answer is the
// server's.
//
// Verifies: USSD-028, USSD-022.
func TestRequestApproval_USSD_028(t *testing.T) {
	t.Parallel()
	kept := &approvals{}
	r := newRig(t, func(_ *rig, o *runtimegateway.Options) { o.Approvals = kept })
	for name, evidence := range map[string]upstream.Evidence{"with a token": r.signedIn(), "before the sign-in": {}} {
		for _, ok := range []bool{false, true} {
			kept.ok, kept.asked = ok, nil
			got, err := r.host(evidence, nil).Approved(t.Context(), waitingTransfer(nil))
			if err != nil || got != ok {
				t.Fatalf("%s: %v, %v; want %v", name, got, err, ok)
			}
			if len(kept.asked) != 1 {
				t.Fatalf("%s: asked %d times", name, len(kept.asked))
			}
			a := kept.asked[0]
			if a.OrganizationID != "org-1" || a.AppID != "app-1" || a.EnvironmentID != "env-1" || a.Runtime != runtimeID ||
				a.Person != "person-7" || a.DataSource != "bank" || a.Operation != "transfer" || string(a.Summary) != transferSummary {
				t.Errorf("%s: another action was asked for", name)
			}
		}
	}
}

// What the server cannot tie to a transaction, to a person and to the runtime's
// own app is refused before anybody is asked.
//
// Verifies: USSD-028, USSD-022.
func TestRequestApproval_Refusals_USSD_028(t *testing.T) {
	t.Parallel()
	kept := &approvals{ok: true}
	r := newRig(t, func(_ *rig, o *runtimegateway.Options) { o.Approvals = kept })
	summary := func(s string) func(*session.Action) { return func(a *session.Action) { a.Summary = []byte(s) } }
	for _, c := range []struct {
		name     string
		evidence upstream.Evidence
		edit     func(*session.Action)
		host     func(*upstream.ClientOptions, *upstream.Session)
		want     plxerr.Code
	}{
		{name: "another person than the token names", evidence: r.signedIn(), edit: func(a *session.Action) { a.UserID = "person-8" }, want: plxerr.SessionTokenInvalid},
		{name: "the token of another session", evidence: r.signedIn(), host: func(_ *upstream.ClientOptions, s *upstream.Session) { s.ID = "session-2" }, want: plxerr.SessionTokenInvalid},
		{name: "an unknown upstream", edit: func(a *session.Action) { a.DataSource = "shop" }, want: plxerr.GatewayUpstreamUnknown},
		{name: "no transaction", edit: func(a *session.Action) { a.Operation = "note" }, want: plxerr.GatewayDestinationRefused},
		{name: "a summary that is not canonical", edit: summary(`{"currency":"GHS","amount":"50.00","payee":"x"}`), want: plxerr.InvalidFormat},
		{name: "a summary without a payee", edit: summary(`{"amount":"50.00","currency":"GHS"}`), want: plxerr.InvalidFormat},
		{name: "a summary that says more", edit: summary(`{"amount":"50.00","currency":"GHS","note":"x","payee":"y"}`), want: plxerr.InvalidFormat},
		{name: "a person without end", edit: func(a *session.Action) { a.UserID = strings.Repeat("x", 257) }, want: plxerr.LimitExceeded},
		{name: "another app", host: func(_ *upstream.ClientOptions, s *upstream.Session) { s.AppID = "app-2" }, want: plxerr.ServerRuntimeRefused},
	} {
		ok, err := r.host(c.evidence, c.host).Approved(t.Context(), waitingTransfer(c.edit))
		if ok || code(err) != c.want {
			t.Errorf("%s: %v, %v; want %v", c.name, ok, err, c.want)
		}
	}
	if len(kept.asked) != 0 {
		t.Errorf("%d refused requests reached the approvals", len(kept.asked))
	}

	// Nothing is sent for what nobody could approve.
	before := len(r.wire.proofs)
	for name, edit := range map[string]func(*session.Action){
		"a guard":            func(a *session.Action) { a.Subject = session.Subject{Guard: "kyc"} },
		"no summary":         func(a *session.Action) { a.Summary = nil },
		"an unknown person":  func(a *session.Action) { a.UserID = "" },
		"without operations": func(a *session.Action) { a.Operation = "" },
	} {
		if ok, err := r.host(upstream.Evidence{}, nil).Approved(t.Context(), waitingTransfer(edit)); ok || err != nil {
			t.Errorf("%s: %v, %v", name, ok, err)
		}
	}
	if len(r.wire.proofs) != before {
		t.Error("a call was made for what nobody could approve")
	}

	kept.err = errors.New("PERSON-SECRET")
	ok, err := r.host(upstream.Evidence{}, nil).Approved(t.Context(), waitingTransfer(nil))
	if ok || err == nil {
		t.Error("a failing server let the action through")
	}
	none := newRig(t, nil)
	if ok, err := none.host(upstream.Evidence{}, nil).Approved(t.Context(), waitingTransfer(nil)); ok || err == nil {
		t.Error("a server that keeps no approvals let the action through")
	}
	for _, text := range []string{r.log.String(), fmt.Sprint(err), fmt.Sprintf("%+v", waitingTransfer(nil))} {
		for _, secret := range []string{"SUMMARY-SECRET", "person-7"} {
			if strings.Contains(text, secret) {
				t.Error("an error, the log or a printed action holds something of the call")
			}
		}
	}
}

// Verifies: USSD-028.
func TestApprovable_NeedsATextSession_USSD_028(t *testing.T) {
	t.Parallel()
	r := newRig(t, nil)
	if _, err := r.gateway().Approvable(t.Context(), gateway.Caller{}, "bank", "transfer", []byte(transferSummary), "person-7"); code(err) != plxerr.ChannelNotAllowed {
		t.Errorf("a caller that is no session: %v", err)
	}
}
