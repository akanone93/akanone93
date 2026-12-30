// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session_test

import (
	"errors"
	"slices"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
)

var (
	onlyByException = values{settings.UssdChannel: settings.TextValue("exceptionOnly")}
	limitsGuard     = session.Subject{Guard: "limits"}
	cardOperation   = session.Subject{DataSource: "cards", Operation: "block"}
)

// Verifies: USSD-026.
func TestRequire_USSD_026(t *testing.T) {
	t.Parallel()
	at := time.Date(2026, 12, 23, 9, 30, 0, 0, time.UTC)
	exception := func(change func(*session.Exception)) session.Exception {
		e := session.Exception{ID: "ex-1", Channel: "ussd", Factors: []session.Factor{session.FactorPIN}, ExpiresAt: at.Add(time.Hour)}
		if change != nil {
			change(&e)
		}
		return e
	}
	factors := func(f ...session.Factor) session.Exception {
		return exception(func(e *session.Exception) { e.Factors = f })
	}
	for _, c := range []struct {
		name       string
		settings   values
		subject    session.Subject
		need       session.Level
		exceptions []session.Exception
		pin        bool
		swap       adapter.SIMSwap
		inApp      session.InApp
		want       plxerr.Code
		missing    string
	}{
		{name: "AL0 is what a session has", subject: limitsGuard},
		{name: "AL1 is not", subject: limitsGuard, need: 1, pin: true, want: plxerr.ChannelNotAllowed},
		{name: "an exception for the app", subject: limitsGuard, need: 2, pin: true, exceptions: []session.Exception{exception(nil)}},
		{name: "it covers operations", subject: cardOperation, need: 1, pin: true, exceptions: []session.Exception{exception(nil)}},
		{name: "its factor is missing", subject: limitsGuard, need: 1, exceptions: []session.Exception{exception(nil)}, want: plxerr.ExceptionFactorsMissing, missing: "pin"},
		{name: "for this guard", subject: limitsGuard, need: 1, pin: true, exceptions: []session.Exception{exception(func(e *session.Exception) { e.Guards = []string{"other", "limits"} })}},
		{name: "for another guard", subject: limitsGuard, need: 1, pin: true, exceptions: []session.Exception{exception(func(e *session.Exception) { e.Guards = []string{"other"} })}, want: plxerr.ChannelNotAllowed},
		{name: "for guards, asked for an operation", subject: cardOperation, need: 1, pin: true, exceptions: []session.Exception{exception(func(e *session.Exception) { e.Guards = []string{"limits", ""} })}, want: plxerr.ChannelNotAllowed},
		{name: "for another channel", subject: limitsGuard, need: 1, pin: true, exceptions: []session.Exception{exception(func(e *session.Exception) { e.Channel = "sms" })}, want: plxerr.ChannelNotAllowed},
		{name: "a moment before its end", subject: limitsGuard, need: 1, pin: true, exceptions: []session.Exception{exception(func(e *session.Exception) { e.ExpiresAt = at.Add(time.Millisecond) })}},
		{name: "at its end", subject: limitsGuard, need: 1, pin: true, exceptions: []session.Exception{exception(func(e *session.Exception) { e.ExpiresAt = at })}, want: plxerr.ChannelNotAllowed},
		{name: "without factors", subject: limitsGuard, need: 1, pin: true, exceptions: []session.Exception{factors()}, want: plxerr.ChannelNotAllowed},
		{name: "with a factor nobody knows", subject: limitsGuard, need: 1, pin: true, exceptions: []session.Exception{factors("voice")}, want: plxerr.ExceptionFactorsMissing, missing: "voice"},
		{name: "all factors are needed", subject: limitsGuard, need: 1, pin: true, swap: adapter.SIMSwap{Known: true, SwappedAt: at}, exceptions: []session.Exception{factors("sim", "pin", "inapp")}, want: plxerr.ExceptionFactorsMissing, missing: "sim inapp"},
		{name: "all factors are there", subject: limitsGuard, need: 1, pin: true, swap: adapter.SIMSwap{Known: true}, inApp: inApp{ok: true}, exceptions: []session.Exception{factors("sim", "pin", "inapp")}},
		{name: "a later exception fits", subject: limitsGuard, need: 1, pin: true, exceptions: []session.Exception{factors("inapp"), exception(nil)}},

		{name: "an unknown SIM where it is allowed", subject: limitsGuard, need: 1, exceptions: []session.Exception{factors("sim")}},
		{name: "an unknown SIM under limits", settings: values{settings.UssdSimSwapUnknown: settings.TextValue("limits")}, subject: limitsGuard, need: 1, exceptions: []session.Exception{factors("sim")}, want: plxerr.ExceptionFactorsMissing, missing: "sim"},
		{name: "an unknown SIM the exception accepts", settings: values{settings.UssdSimSwapUnknown: settings.TextValue("deny")}, subject: limitsGuard, need: 1, exceptions: []session.Exception{exception(func(e *session.Exception) {
			e.Factors, e.AcceptUnknownSIM = []session.Factor{"sim"}, true
		})}},

		{name: "AL0 is not enough by exception only", settings: onlyByException, subject: limitsGuard, pin: true, want: plxerr.ChannelNotAllowed},
		{name: "unless there is one", settings: onlyByException, subject: limitsGuard, pin: true, exceptions: []session.Exception{exception(nil)}},
		{name: "with its factors", settings: onlyByException, subject: limitsGuard, exceptions: []session.Exception{exception(nil)}, want: plxerr.ExceptionFactorsMissing, missing: "pin"},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			w := newWorld(t, delegatetest.Options{}).with(c.settings)
			w.registry.exceptions, w.operator.swap, w.deps.InApp = c.exceptions, c.swap, c.inApp
			i := w.begin("s-1")
			if c.pin {
				_, err := i.VerifyPIN(t.Context(), goodPIN)
				expect(t, "sign in", err, 0)
			}
			for range 2 {
				e := expect(t, c.name, i.Require(t.Context(), c.subject, c.need), c.want)
				if e != nil && e[session.DetailMissing] != c.missing {
					t.Errorf("missing %q, want %q", e[session.DetailMissing], c.missing)
				}
			}
			used := 0
			if c.want == 0 && len(c.exceptions) > 0 {
				used = 1
			}
			if got := w.auditor.count(session.EventExceptionUsed); got != used {
				t.Errorf("%d first uses recorded, want %d", got, used)
			}
		})
	}
}

// Verifies: USSD-026.
func TestAdmit_USSD_026(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	expect(t, "where the channel is allowed", w.begin("s-1").Admit(t.Context()), 0)
	w.with(onlyByException)
	expect(t, "without an exception", w.begin("s-1").Admit(t.Context()), plxerr.ChannelNotAllowed)
	e := session.Exception{ID: "ex-1", Channel: "ussd", Guards: []string{"limits"}, Factors: []session.Factor{session.FactorPIN}, ExpiresAt: w.clock.Now().Add(time.Hour)}
	w.registry.exceptions = []session.Exception{e}
	expect(t, "with one for a guard", w.begin("s-1").Admit(t.Context()), plxerr.ChannelNotAllowed)
	e.Guards = nil
	w.registry.exceptions = []session.Exception{e}

	// The menu opens, so that the person can enter the PIN; what needs a factor waits.
	i := w.begin("s-1")
	expect(t, "with one for the app", i.Admit(t.Context()), 0)
	expect(t, "a guard before the PIN", i.Require(t.Context(), limitsGuard, 0), plxerr.ExceptionFactorsMissing)
	_, err := i.Approve(t.Context(), pay("1"), wrongPIN)
	expect(t, "a transfer with a wrong PIN", err, plxerr.PINRejected)
	_, err = i.Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "a transfer, whose PIN is the factor", err, 0)
	expect(t, "a guard after the PIN", i.Require(t.Context(), limitsGuard, 2), 0)

	// The first use is recorded once, also across the steps of the session.
	sealed, err := i.State()
	expect(t, "state", err, 0)
	next := w.begin("s-1")
	expect(t, "the next step", next.Restore(sealed), 0)
	expect(t, "its guard", next.Require(t.Context(), limitsGuard, 2), 0)
	if got := w.auditor.count(session.EventExceptionUsed); got != 1 {
		t.Errorf("%d first uses recorded, want 1", got)
	}
	w.registry.exceptions = nil
	expect(t, "a guard after the revocation", next.Require(t.Context(), limitsGuard, 2), plxerr.ChannelNotAllowed)
	_, err = next.Approve(t.Context(), pay("1"), goodPIN)
	expect(t, "a transfer after it", err, plxerr.ChannelNotAllowed)
}

// Verifies: USSD-026.
func TestExceptionFailsClosed_USSD_026(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{}).with(onlyByException)
	w.registry.exceptions = []session.Exception{{ID: "ex-1", Channel: "ussd", Factors: []session.Factor{session.FactorInApp}, ExpiresAt: w.clock.Now().Add(time.Hour)}}
	w.deps.InApp = inApp{err: errors.New("away")}
	if err := w.begin("s-1").Require(t.Context(), limitsGuard, 1); err == nil {
		t.Error("an approval that could not be asked for counts")
	}
	w.auditor.refuse = session.EventExceptionUsed
	if err := w.begin("s-1").Admit(t.Context()); err == nil {
		t.Error("a use that was not recorded is allowed")
	}
	w.auditor.refuse = ""
	w.registry.err = errors.New("away")
	i := w.begin("s-1")
	if i.Admit(t.Context()) == nil || i.Require(t.Context(), limitsGuard, 0) == nil {
		t.Error("the channel is open although the exceptions cannot be read")
	}
	if got := w.auditor.events(); !slices.Equal(got, nil) {
		t.Errorf("recorded %q", got)
	}
}

// Verifies: USSD-026.
//
// What a call can rely on at the gateway is an exception for the whole app,
// first of all one whose factors are verified. The operator is asked before
// its silence counts.
func TestReliance_USSD_026(t *testing.T) {
	t.Parallel()
	at := time.Date(2026, 12, 23, 9, 30, 0, 0, time.UTC)
	exception := func(id string, factors ...session.Factor) session.Exception {
		return session.Exception{ID: id, Channel: "ussd", Factors: factors, ExpiresAt: at.Add(time.Hour)}
	}
	guarded, expired := exception("guarded", session.FactorSIM), exception("expired", session.FactorSIM)
	guarded.Guards, expired.ExpiresAt = []string{"limits"}, at
	for _, c := range []struct {
		name       string
		exceptions []session.Exception
		swap       adapter.SIMSwap
		want       string
		unknown    bool
	}{
		{name: "none"},
		{name: "none for the app", exceptions: []session.Exception{guarded, expired}},
		{name: "one that lacks a factor", exceptions: []session.Exception{exception("pin", session.FactorPIN), exception("inapp", session.FactorInApp)}, want: "pin"},
		{name: "a later one that lacks none", exceptions: []session.Exception{exception("pin", session.FactorPIN), exception("sim", session.FactorSIM)}, swap: adapter.SIMSwap{Known: true}, want: "sim"},
		{name: "an operator that does not say", exceptions: []session.Exception{exception("sim", session.FactorSIM)}, want: "sim", unknown: true},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			w := newWorld(t, delegatetest.Options{})
			w.registry.exceptions, w.operator.swap = c.exceptions, c.swap
			i, err := session.New(w.deps, scope("s-1"))
			if err != nil {
				t.Fatal(err)
			}
			if i.SIMUnknown() {
				t.Error("nobody has asked the operator yet")
			}
			got, err := i.Reliance(t.Context())
			if err != nil || got != c.want {
				t.Errorf("the session relies on %q (%v), want %q", got, err, c.want)
			}
			if i.SIMUnknown() != c.unknown {
				t.Errorf("the SIM is unknown: %t, want %t", i.SIMUnknown(), c.unknown)
			}
		})
	}
}
