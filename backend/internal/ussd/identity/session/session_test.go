// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session_test

import (
	"encoding/json"
	"fmt"
	"log/slog"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
)

// Verifies: USSD-021, USSD-022, SEC-092.
// A whole session with everything that can go wrong in it, and then a search for
// the PIN, the number, the customer and the token in all that was written.
func TestNothingSecretIsWritten_USSD_021(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{MaxAttempts: 4}).with(onlyByException)
	w.registry.exceptions = []session.Exception{{
		ID: "ex-1", Channel: "ussd", Factors: []session.Factor{session.FactorSIM, session.FactorPIN}, ExpiresAt: w.clock.Now().Add(time.Hour),
	}}
	ctx := t.Context()
	i := w.begin("s-1")
	var said strings.Builder
	note := func(err error) {
		if err != nil {
			said.WriteString(err.Error())
			fmt.Fprintf(&said, "%+v %#v\n", err, err)
		}
	}
	w.server.Script(delegate.OpIdentify, delegatetest.Status(500, number+goodPIN))
	i.Identify(ctx)
	i.Identify(ctx)
	note(i.Admit(ctx))
	w.operator.err = fmt.Errorf("no answer for %s", number)
	_, err := i.Approve(ctx, pay("1"), goodPIN)
	note(err)
	w.operator.err = nil
	w.server.Script(delegate.OpVerify, delegatetest.Body(`{"v":1,"outcome":"`+goodPIN+number+`"}`))
	for _, pin := range []string{goodPIN, wrongPIN, goodPIN} {
		_, err := i.VerifyPIN(ctx, pin)
		note(err)
	}
	got, err := i.Approve(ctx, pay("2"), goodPIN)
	if err != nil {
		t.Fatal("the transfer of the flow was not approved")
	}
	_, err = i.Approve(ctx, pay("9999999"), goodPIN)
	note(err)
	note(i.Withdraw(ctx, got.ChallengeID))
	token, err := i.Token()
	if err != nil || token.Reveal() == "" {
		t.Fatal("the flow has no token to search for")
	}
	sealed, err := i.State()
	if err != nil {
		t.Fatal(err)
	}
	for range 5 {
		_, err := w.begin("s-2").VerifyPIN(ctx, wrongPIN)
		note(err)
	}
	w.cache.fail.Store("delete", true)
	_, err = w.begin("s-3").VerifyPIN(ctx, goodPIN)
	note(err)

	person := i.Identify(ctx)
	fmt.Fprintf(&said, "%v %+v %#v %s %q %x %d", i, i, i, i, i, i, i)
	fmt.Fprintf(&said, "%v %+v %#v %v", scope("s-1"), scope("s-1"), scope("s-1"), []any{scope("s-1"), person})
	fmt.Fprintf(&said, "%v %+v %#v %s", person, person, person, i.String())
	for _, v := range []any{i, scope("s-1"), person, map[string]any{"x": scope("s-1")}} {
		out, err := json.Marshal(v)
		if err != nil {
			t.Fatal(err)
		}
		said.Write(out)
		slog.New(slog.NewTextHandler(&said, nil)).Info("x", "v", v)
	}

	w.auditor.mu.Lock()
	rows := fmt.Sprintf("%+v", w.auditor.records)
	w.auditor.mu.Unlock()
	for name, text := range map[string]string{
		"the log": w.logs.String(), "the cache": w.cache.String(), "the audit log": rows, "the errors and values": said.String(), "the state": string(sealed),
	} {
		if text == "" {
			t.Errorf("%s is empty, so the search proves nothing", name)
		}
		if leaks(text, token.Reveal(), strings.Split(token.Reveal(), ".")[1]) {
			t.Errorf("%s holds something secret", name)
		}
	}
	if !strings.Contains(rows, numberHash) {
		t.Error("the audit log does not say whom an entry is about")
	}
	for _, body := range w.server.Requests(delegate.OpVerify) {
		if strings.Contains(string(body), goodPIN) || strings.Contains(string(body), wrongPIN) {
			t.Error("a PIN went to the institution in clear")
		}
	}
}

// Verifies: USSD-023, USSD-025, USSD-026.
func TestEventsAreActionsOfTheAuditLog_USSD_025(t *testing.T) {
	t.Parallel()
	for _, e := range session.Events() {
		if !audit.Registered(audit.Action(e)) {
			t.Errorf("%s is not an action of the audit log", e)
		}
	}
}

func TestNewRefusesWhatIsMissing(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	for name, change := range map[string]func(*session.Deps, *session.Scope){
		"delegate":  func(d *session.Deps, _ *session.Scope) { d.Delegate = nil },
		"cache":     func(d *session.Deps, _ *session.Scope) { d.Cache = nil },
		"auditor":   func(d *session.Deps, _ *session.Scope) { d.Auditor = nil },
		"proof key": func(d *session.Deps, _ *session.Scope) { d.ProofKey = "" },
		"wait":      func(d *session.Deps, _ *session.Scope) { d.IdentifyWait = 0 },
		"number":    func(_ *session.Deps, s *session.Scope) { s.MSISDN = "" },
		"hash":      func(_ *session.Deps, s *session.Scope) { s.NumberHash = "" },
		"attempts": func(d *session.Deps, _ *session.Scope) {
			d.Settings = values{settings.UssdPinMaxAttempts: settings.IntValue(0)}
		},
		"unknown": func(d *session.Deps, _ *session.Scope) {
			d.Settings = values{settings.UssdSimSwapUnknown: settings.TextValue("maybe")}
		},
		"channel": func(d *session.Deps, _ *session.Scope) {
			d.Settings = values{settings.UssdChannel: settings.TextValue("")}
		},
		"block time": func(d *session.Deps, _ *session.Scope) {
			d.Settings = values{settings.UssdSimSwapBlockHours: settings.IntValue(-1)}
		},
	} {
		d, s := w.deps, scope("s-1")
		change(&d, &s)
		if i, err := session.New(d, s); err == nil || i != nil {
			t.Errorf("%s: an identity without it was made", name)
		} else if _, coded := plxerr.CodeOf(err); coded || leaks(err.Error()) {
			t.Errorf("%s: %v", name, err)
		}
	}
}
