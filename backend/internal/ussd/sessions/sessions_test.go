// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"crypto/hmac"
	"crypto/sha256"
	"errors"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

func sum(key, data []byte) []byte {
	m := hmac.New(sha256.New, key)
	m.Write(data)
	return m.Sum(nil)
}

// Verifies: USSD-013, CHN-012, CHN-014.
//
// A person dials, walks through the pages of a compiled release and ends the
// session. Two instances share a cache and answer in turn, and every event
// is delivered twice.
func TestDialToTheEnd_CHN_012(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.twice = true
	r.dial("*847#").sees("Abay Bank", "My money", "Loans").ends(false)
	r.choose("My money").sees("Birr 100")
	r.choose("Send").sees("Sent 0 times", "Amount")
	r.types("500").sees("Pay")
	r.choose("Pay").types("0").sees("Sent 1 times")
	r.types("00").sees("My money", "Loans")
	r.choose("Exit").ends(true)
	if r.releases.starts != 1 {
		t.Errorf("%d sessions were started, want 1", r.releases.starts)
	}
	r.silent(number)
}

// Verifies: USSD-013.
//
// A sub-code opens a page, and what follows it answers the first screens.
func TestDialASubCode_USSD_013(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.routes.targets["847*2"] = routing.Target{Kind: routing.KindApp, App: bank, Plugin: "wallet", Route: "send"}
	r.dial("*847*2#").sees("Sent 0 times")
	r.dial("*847*1#").sees("Birr 100")
	r.dial("*847*1*1#").sees("Sent 0 times")
}

// Verifies: USSD-013, CHN-014.
//
// A gateway that sends the whole history reports a dial with extra digits as
// a reply. It is the first event of the session, also when it comes twice.
func TestAHistoryIsADial_USSD_013(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	e := adapter.Event{
		Kind: adapter.EventContinue, Adapter: "gateway", Session: "s-1", MSISDN: number, ShortCode: "847", Text: "1", History: "1", Sequence: 1,
	}
	for range 2 {
		got, err := r.HandleUSSD(t.Context(), e)
		if err != nil {
			t.Fatal(err)
		}
		r.now = got
		r.sees("Birr 100").ends(false)
	}
	e.Text, e.History, e.Sequence = "1", "1*1", 2
	r.now, _ = r.HandleUSSD(t.Context(), e)
	r.sees("Sent 0 times")
}

// Verifies: USSD-011, USSD-012.
//
// What opens nothing ends with a short text that names no reason of the
// inside: a code that is not in service, a dial that proved a code, a reply
// to a session nobody knows, and a cache that is away.
func TestRefusals_USSD_012(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.dial("*999#").sees("This short code is not in service.", "!PLX").ends(true)
	r.routes.targets["850"] = routing.Target{Kind: routing.KindProof}
	r.dial("*850*123456#").sees("The short code is confirmed.").ends(true)

	unknown, err := r.HandleUSSD(t.Context(), adapter.Event{Kind: adapter.EventContinue, Adapter: "gateway", Session: "gone", MSISDN: number, Text: "1"})
	if err != nil {
		t.Fatal(err)
	}
	r.now = unknown
	r.sees("This session has ended.").ends(true)

	r.routes.set(func(x *routes) { x.err = errors.New("the database is away") })
	r.dial("*847#").sees("The service is not available right now.", "!database", "!PLX").ends(true)
	r.routes.set(func(x *routes) { x.err = nil })
	r.dial("*847#").ends(false)
	r.cache.down.Store(true)
	r.choose("My money").sees("The service is not available right now.").ends(true)
	r.dial("*847#").sees("The service is not available right now.").ends(true)
	for outcome, want := range map[string]float64{"unknown_code": 1, "proven": 1, "expired": 1, "unavailable": 3, "screen": 1} {
		if got := r.events(outcome); got != want {
			t.Errorf("%v events are %s, want %v", got, outcome, want)
		}
	}
	r.silent(number, "123456")
}

// Verifies: USSD-016.
//
// The operator's profile lowers the room of a screen, and what does not fit
// follows on the next one.
func TestTheProfileLowersTheBudget_USSD_016(t *testing.T) {
	t.Parallel()
	r := newRig(t, func(o *sessions.Options) {
		o.Connection = func(string) sessions.Connection {
			return sessions.Connection{Limits: adapter.Limits{CharsGSM7: 32}}
		}
	})
	r.dial("*847#").sees("My money", "98 More", "!Exit")
	for strings.Contains(r.now.Text, "98 More") {
		if len(r.now.Text) > 32 {
			t.Fatalf("a screen has %d characters:\n%s", len(r.now.Text), r.now.Text)
		}
		r.types("98")
	}
	r.sees("Exit")
}

// Verifies: CHN-024.
//
// Pausing an app ends its sessions with the app's own message, in the
// language there is one for, and lets nobody in.
func TestPaused_CHN_024(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.dial("*847#").ends(false)
	r.routes.set(func(x *routes) {
		x.settings = routing.Settings{Paused: true, PausedMessage: map[string]string{"am": "ተዘግቷል", "en": "Back at nine."}}
	})
	r.choose("My money").sees("Back at nine.").ends(true)
	r.dial("*847#").sees("Back at nine.").ends(true)
	r.routes.set(func(x *routes) { x.settings.PausedMessage = nil })
	r.dial("*847#").sees("This service is paused.").ends(true)
	r.routes.set(func(x *routes) { x.settings.Paused = false })
	r.dial("*847#").sees("My money").ends(false)
}

// Verifies: CHN-013.
//
// A session stays on its release, whichever instance takes the reply; the
// next one has the new release.
func TestAReleaseInBetween_CHN_013(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.releases.all = map[int64]*textrt.Release{1: r.releases.all[1], 2: fixture{sequence: 2, balance: "Birr 200"}.release(t)}
	r.dial("*847#")
	r.releases.latest = 2
	r.choose("My money").sees("Birr 100")
	r.dial("*847*1#").sees("Birr 200")
}

// Verifies: CHN-012, USSD-019.
//
// A person who hangs up ends the session: its identifier names a new one
// when the gateway uses it again. Another dial under an identifier that is
// still known does the same.
func TestAnIdentifierIsUsedAgain_CHN_012(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.routes.targets["851"] = routing.Target{Kind: routing.KindApp, App: bank, Plugin: "loans"}
	event := func(kind adapter.EventKind, code, text string) {
		t.Helper()
		got, err := r.HandleUSSD(t.Context(), adapter.Event{Kind: kind, Adapter: "gateway", Session: "same", MSISDN: number, ShortCode: code, Text: text})
		if err != nil {
			t.Fatal(err)
		}
		r.now = got
	}
	event(adapter.EventBegin, "847", "")
	r.sees("My money")
	event(adapter.EventContinue, "", "1")
	r.sees("Birr 100")
	event(adapter.EventEnd, "", "")
	event(adapter.EventContinue, "", "1")
	r.sees("This session has ended.")
	event(adapter.EventBegin, "847", "")
	event(adapter.EventContinue, "", "1")
	r.sees("Birr 100")
	event(adapter.EventBegin, "847", "")
	r.sees("My money", "!Birr 100")
	event(adapter.EventBegin, "851", "")
	r.sees("No loans")
}
