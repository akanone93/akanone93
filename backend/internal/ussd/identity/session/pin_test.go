// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session_test

import (
	"encoding/json"
	"fmt"
	"slices"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate/delegatetest"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
)

// patient is an institution that does not lock by itself, so that only Plux does.
var patient = delegatetest.Options{MaxAttempts: 1000}

// Verifies: USSD-020, CHN-021.
func TestIdentify_USSD_020(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	i := w.begin("s-1")
	if i.Consent() != delegate.ConsentUnknown {
		t.Error("consent is assumed before anybody was asked")
	}
	p := i.Identify(t.Context())
	if !p.Known || p.UserID != userID || p.Locale != "am" || p.Consent != delegate.ConsentUnknown {
		t.Error("the person is not the account's")
	}
	if got := i.Identified(); got.Authenticated || string(got.User["tier"]) != "2" {
		t.Error("the runtime does not see an identified person who has not signed in")
	}

	for _, fault := range []delegatetest.Fault{delegatetest.Status(500, "x"), delegatetest.Body("no JSON")} {
		w.server.Script(delegate.OpIdentify, fault)
		if p := i.Identify(t.Context()); p.Known || p.UserID != "" || p.Consent != delegate.ConsentUnknown {
			t.Error("an institution that fails still names the person")
		}
	}
	w.server.Script(delegate.OpIdentify, delegatetest.Hang())
	w.deps.IdentifyWait = 50 * time.Millisecond
	began := time.Now()
	if p := w.begin("s-2").Identify(t.Context()); p.Known || time.Since(began) > 5*time.Second {
		t.Error("an institution that hangs keeps the menu waiting")
	}
}

// Verifies: CHN-021.
func TestConsentIsKeptByTheInstitution_CHN_021(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	i := w.begin("s-1")
	for _, granted := range []bool{true, false} {
		if err := i.SetConsent(t.Context(), granted); err != nil {
			t.Fatal(err)
		}
		want := map[bool]delegate.Consent{true: delegate.ConsentGranted, false: delegate.ConsentRefused}[granted]
		if i.Consent() != want || w.server.Consent(number) != want {
			t.Errorf("consent is not %s in both places", want)
		}
		if p := w.begin("s-2").Identify(t.Context()); p.Consent != want {
			t.Errorf("the next session does not know that consent is %s", want)
		}
	}
	w.server.Script(delegate.OpConsent, delegatetest.Status(503, ""))
	expect(t, "an answer that was not stored", i.SetConsent(t.Context(), true), plxerr.AuthDelegateFailed)
	if i.Consent() != delegate.ConsentRefused {
		t.Error("consent counts although nobody stored it")
	}
}

// Verifies: USSD-020, USSD-021.
func TestPINOutcomes_USSD_021(t *testing.T) {
	t.Parallel()
	const unlock = 90 * time.Minute
	for _, c := range []struct {
		name string
		pin  string
		// account and fault change what the institution does.
		account  delegate.Outcome
		stranger bool
		fault    delegatetest.Fault
		want     plxerr.Code
		details  map[string]string
		asked    int
		events   []string
	}{
		{name: "right", pin: goodPIN, asked: 1, events: []string{"pin_verified sign-in"}},
		{
			name: "wrong", pin: wrongPIN, want: plxerr.PINRejected, details: map[string]string{session.DetailAttempts: "1"}, asked: 1,
			events: []string{"pin_failed sign-in: wrong"},
		},
		{name: "too short", pin: "123", want: plxerr.PINRejected},
		{name: "too long", pin: "1234567890123", want: plxerr.PINRejected},
		{name: "letters", pin: "7351a", want: plxerr.PINRejected},
		{name: "digits of another script", pin: "٧٣٥١", want: plxerr.PINRejected},
		{
			name: "to be changed", pin: goodPIN, account: delegate.Expired, want: plxerr.PINRejected,
			details: map[string]string{session.DetailOutcome: "expired"}, asked: 1, events: []string{"pin_failed sign-in: expired"},
		},
		{
			name: "a customer who may not", pin: goodPIN, account: delegate.Refused, want: plxerr.PINRejected,
			details: map[string]string{session.DetailOutcome: "refused"}, asked: 1, events: []string{"pin_failed sign-in: refused"},
		},
		{
			name: "nobody's number", pin: goodPIN, stranger: true, want: plxerr.PINRejected,
			details: map[string]string{session.DetailOutcome: "unregistered"}, asked: 1, events: []string{"pin_failed sign-in: unregistered"},
		},
		{
			name: "no answer", pin: goodPIN, fault: delegatetest.Status(502, goodPIN), want: plxerr.AuthDelegateFailed, asked: 1,
			events: []string{"pin_failed sign-in: no answer"},
		},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			// The institution leaves fewer attempts than Plux; the person hears that.
			w := newWorld(t, delegatetest.Options{MaxAttempts: 2, LockFor: unlock})
			if c.account != "" {
				w.server.SetAccount(number, delegatetest.Account{PIN: goodPIN, UserID: userID, Outcome: c.account})
			}
			if c.fault != nil {
				w.server.Script(delegate.OpVerify, c.fault)
			}
			s := scope("s-1")
			if c.stranger {
				s.MSISDN = "+251900000000"
			}
			i, err := session.New(w.deps, s)
			if err != nil {
				t.Fatal(err)
			}
			got, err := i.VerifyPIN(t.Context(), c.pin)
			e := expect(t, c.name, err, c.want)
			for k, v := range c.details {
				if e[k] != v {
					t.Errorf("detail %s is %q, want %q", k, e[k], v)
				}
			}
			if ok := c.want == 0; got.Authenticated != ok || i.Identified().Authenticated != ok {
				t.Error("the session does not agree with the outcome")
			}
			if w.verifications() != c.asked {
				t.Errorf("the institution was asked %d times, want %d", w.verifications(), c.asked)
			}
			if events := w.auditor.events(); !slices.Equal(events, c.events) {
				t.Errorf("recorded %q, want %q", events, c.events)
			}
		})
	}
}

// Verifies: USSD-023.
// Forty sessions of one number guess at once; no more than the attempts reach the
// institution until the lock has ended.
func TestParallelSessionsShareTheAttempts_USSD_023(t *testing.T) {
	t.Parallel()
	w := newWorld(t, patient).with(values{settings.UssdPinMaxAttempts: settings.IntValue(3)})
	for round := 1; round <= 2; round++ {
		codes := make([]plxerr.Code, 40)
		var wg sync.WaitGroup
		for n := range codes {
			i := w.begin(fmt.Sprintf("s-%d-%d", round, n))
			wg.Go(func() {
				_, err := i.VerifyPIN(t.Context(), fmt.Sprintf("%05d", n))
				codes[n], _ = plxerr.CodeOf(err)
			})
		}
		wg.Wait()
		if got := w.verifications(); got != 3*round {
			t.Fatalf("round %d: the institution saw %d PINs, want %d", round, got, 3*round)
		}
		rejected := 0
		for _, code := range codes {
			switch code {
			case plxerr.PINRejected:
				rejected++
			case plxerr.PINLockedOut:
			default:
				t.Fatalf("a wrong PIN ended with %s", code)
			}
		}
		if rejected != 2 {
			t.Errorf("round %d: %d sessions may try again, want 2: the third wrong PIN locks", round, rejected)
		}
		if got := w.auditor.count(session.EventPINLocked); got != round {
			t.Errorf("round %d: %d locks recorded", round, got)
		}
		w.clock.Add(30 * time.Minute)
	}
}

// Verifies: USSD-023.
func TestLockEndsOnTime_USSD_023(t *testing.T) {
	t.Parallel()
	w := newWorld(t, patient).with(values{settings.UssdPinMaxAttempts: settings.IntValue(2), settings.UssdPinLockoutSeconds: settings.IntValue(600)})
	ctx := t.Context()
	try := func(name, pin string, want plxerr.Code, minutes string) {
		t.Helper()
		_, err := w.begin("s-"+name).VerifyPIN(ctx, pin)
		if e := expect(t, name, err, want); e != nil && e[session.DetailMinutes] != minutes {
			t.Errorf("%s: %q minutes left, want %q", name, e[session.DetailMinutes], minutes)
		}
	}
	try("first", wrongPIN, plxerr.PINRejected, "")
	try("second", wrongPIN, plxerr.PINLockedOut, "10")
	try("the right one is too late", goodPIN, plxerr.PINLockedOut, "10")
	w.clock.Add(9*time.Minute + time.Second)
	try("in the last minute", goodPIN, plxerr.PINLockedOut, "1")
	w.clock.Add(59*time.Second - time.Millisecond)
	try("a moment before the end", goodPIN, plxerr.PINLockedOut, "1")
	w.clock.Add(time.Millisecond)
	try("at the end", wrongPIN, plxerr.PINRejected, "")
	try("a right PIN clears", goodPIN, 0, "")
	try("so there are two again", wrongPIN, plxerr.PINRejected, "")
	try("and the last may be right", goodPIN, 0, "")

	// Another number, and the same number in another app, have their own attempts.
	try("one", wrongPIN, plxerr.PINRejected, "")
	try("two", wrongPIN, plxerr.PINLockedOut, "10")
	for _, change := range []func(*session.Scope){
		func(s *session.Scope) { s.NumberHash = "another" },
		func(s *session.Scope) { s.App = "com.example.other" },
	} {
		s := scope("s-other")
		change(&s)
		i, err := session.New(w.deps, s)
		if err != nil {
			t.Fatal(err)
		}
		_, err = i.VerifyPIN(ctx, goodPIN)
		expect(t, "somebody else", err, 0)
	}

	// Fewer attempts than were already used lock at once.
	w.clock.Add(10 * time.Minute)
	try("before the change", wrongPIN, plxerr.PINRejected, "")
	w.with(values{settings.UssdPinMaxAttempts: settings.IntValue(1)})
	asked := w.verifications()
	try("after the change", goodPIN, plxerr.PINLockedOut, "10")
	if w.verifications() != asked {
		t.Error("an attempt over the new setting reached the institution")
	}
}

// Verifies: USSD-023.
func TestInstitutionsLockIsRespected_USSD_023(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		name     string
		lockFor  time.Duration
		noTime   bool
		minutes  string
		asksNext time.Duration
	}{
		{name: "shorter than Plux's", lockFor: 10 * time.Minute, minutes: "10", asksNext: 10 * time.Minute},
		// The institution may lift a long lock early, so Plux asks again after its own.
		{name: "longer than Plux's", lockFor: 72 * time.Hour, minutes: "4320", asksNext: 30 * time.Minute},
		{name: "without an end", noTime: true, minutes: "30", asksNext: 30 * time.Minute},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			w := newWorld(t, delegatetest.Options{MaxAttempts: 1, LockFor: c.lockFor})
			if c.noTime {
				w.server.Script(delegate.OpVerify, delegatetest.Body(`{"v":1,"outcome":"locked"}`))
			}
			i := w.begin("s-1")
			for _, pin := range []string{wrongPIN, goodPIN} {
				_, err := i.VerifyPIN(t.Context(), pin)
				if e := expect(t, c.name, err, plxerr.PINLockedOut); e[session.DetailMinutes] != c.minutes {
					t.Errorf("%q minutes left, want %q", e[session.DetailMinutes], c.minutes)
				}
			}
			w.clock.Add(c.asksNext - time.Millisecond)
			_, err := i.VerifyPIN(t.Context(), goodPIN)
			expect(t, "before the end", err, plxerr.PINLockedOut)
			if w.verifications() != 1 {
				t.Errorf("the institution was asked %d times while it had locked", w.verifications())
			}
			w.clock.Add(time.Second)
			_, _ = i.VerifyPIN(t.Context(), goodPIN)
			if w.verifications() != 2 {
				t.Error("the institution was not asked again")
			}
			if want := []string{"pin_failed sign-in: locked", "pin_locked sign-in: by the institution"}; !slices.Equal(w.auditor.events()[:2], want) {
				t.Errorf("recorded %q", w.auditor.events())
			}
		})
	}
}

// Verifies: USSD-023.
// An institution that fails only on wrong PINs must not give attempts for nothing.
func TestAttemptWithoutAnswerCounts_USSD_023(t *testing.T) {
	t.Parallel()
	w := newWorld(t, patient).with(values{settings.UssdPinMaxAttempts: settings.IntValue(2)})
	w.server.Script(delegate.OpVerify, delegatetest.Status(401, ""), delegatetest.Drop())
	for n, want := range []plxerr.Code{plxerr.AuthDelegateFailed, plxerr.AuthDelegateFailed, plxerr.PINLockedOut} {
		_, err := w.begin("s").VerifyPIN(t.Context(), wrongPIN)
		expect(t, fmt.Sprint("attempt ", n+1), err, want)
	}
	if w.auditor.count(session.EventPINLocked) != 1 {
		t.Error("the lock was not recorded")
	}
}

// Verifies: USSD-023.
func TestNoCacheNoPIN_USSD_023(t *testing.T) {
	t.Parallel()
	for _, call := range []string{"get", "swap"} {
		w := newWorld(t, patient)
		w.cache.fail.Store(call, true)
		_, err := w.begin("s").VerifyPIN(t.Context(), goodPIN)
		expect(t, call, err, plxerr.TextSessionStateUnavailable)
		if w.verifications() != 0 {
			t.Errorf("%s: a PIN that could not be counted was sent", call)
		}
	}
	// A counter that cannot be read is no counter that is empty.
	broken := newWorld(t, patient)
	if err := broken.cache.Set(t.Context(), "ussd-pin:com.example.bank:"+numberHash, []byte("x"), time.Hour); err != nil {
		t.Fatal(err)
	}
	_, err := broken.begin("s").VerifyPIN(t.Context(), goodPIN)
	expect(t, "a broken counter", err, plxerr.TextSessionStateUnavailable)

	// A right PIN stays right when the attempts cannot be cleared; they count on.
	w := newWorld(t, patient).with(values{settings.UssdPinMaxAttempts: settings.IntValue(2)})
	w.cache.fail.Store("delete", true)
	i := w.begin("s")
	_, err = i.VerifyPIN(t.Context(), goodPIN)
	expect(t, "clear", err, 0)
	_, err = i.VerifyPIN(t.Context(), wrongPIN)
	expect(t, "after it", err, plxerr.PINLockedOut)
}

// Verifies: USSD-023.
func TestUnrecordedPINIsNoSignIn_USSD_023(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		event session.Event
		pin   string
	}{{session.EventPINVerified, goodPIN}, {session.EventPINFailed, wrongPIN}, {session.EventPINLocked, wrongPIN}} {
		w := newWorld(t, patient).with(values{settings.UssdPinMaxAttempts: settings.IntValue(1)})
		w.auditor.refuse = c.event
		i := w.begin("s")
		_, err := i.VerifyPIN(t.Context(), c.pin)
		if _, coded := plxerr.CodeOf(err); err == nil || coded || i.Identified().Authenticated {
			t.Errorf("%s: the outcome counts although it was not recorded", c.event)
		}
	}
}

// The institution is told the environment by its key, as the test call of
// Studio and a data-subject request do, and the envelope of the PIN is bound to
// the same text.
//
// Verifies: USSD-020.
func TestTheInstitutionKnowsTheEnvironmentByItsKey_USSD_020(t *testing.T) {
	t.Parallel()
	w := newWorld(t, delegatetest.Options{})
	i := w.begin("s-key")
	if p := i.Identify(t.Context()); p.UserID != userID {
		t.Fatalf("the person is %q", p.UserID)
	}
	if _, err := i.VerifyPIN(t.Context(), goodPIN); err != nil {
		t.Fatal(err)
	}
	for _, op := range []string{delegate.OpIdentify, delegate.OpVerify} {
		sent := w.server.Requests(op)
		var r delegate.WireRequest
		if len(sent) != 1 || json.Unmarshal(sent[0], &r) != nil || r.Environment != "production" {
			t.Errorf("%s: %d requests, the first for the environment %q, want one for production", op, len(sent), r.Environment)
		}
	}
}
