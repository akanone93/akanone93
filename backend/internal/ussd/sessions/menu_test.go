// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"fmt"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

// share makes *848# the menu of n apps, of which the bank is the last.
func share(r *rig, n int) {
	t := routing.Target{Kind: routing.KindMenu, MenuTitle: map[string]string{"en": "Abay City"}}
	for i := 1; i < n; i++ {
		t.Menu = append(t.Menu, routing.MenuItem{App: routing.AppRef{Organization: "org", App: fmt.Sprint("app-", i), Environment: "env"}, Name: fmt.Sprint("Service ", i)})
	}
	t.Menu = append(t.Menu, routing.MenuItem{App: bank, Name: "bank", Label: map[string]string{"en": "Abay Bank", "am": "ዓባይ ባንክ"}})
	r.routes.targets["848"] = t
}

// Verifies: USSD-014, USSD-017, CHN-014.
//
// A shared code shows its apps, takes a number for one of them and says so
// when it is none, whichever instance has the step and however often an event
// is delivered.
func TestASharedMenu_USSD_014(t *testing.T) {
	t.Parallel()
	for _, twice := range []bool{false, true} {
		t.Run(fmt.Sprint("delivered twice: ", twice), func(t *testing.T) {
			t.Parallel()
			r := newRig(t)
			r.twice = twice
			share(r, 3)
			r.dial("*848#").sees("Abay City", "1. Service 1", "3. Abay Bank", "!Choose").ends(false)
			r.types("7").sees("Choose one of the options.", "3. Abay Bank").ends(false)
			r.types("*").sees("Choose one")
			r.choose("Abay Bank").sees("My money", "!Abay City")
			r.choose("My money").sees("Birr 100")
			r.choose("Send").sees("Sent 0 times")
			r.silent(number)
		})
	}
}

// Verifies: USSD-013, USSD-014.
//
// The digits after a shared code answer the menu and then the app.
func TestTheDialAnswersTheMenu_USSD_013(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.twice = true
	share(r, 2)
	r.dial("*848*2#").sees("My money")
	r.dial("*848*2*1*1#").sees("Sent 0 times")
	r.dial("*848*9*2#").sees("Choose one of the options.", "Abay City").ends(false)
	r.choose("Abay Bank").sees("My money")
}

// Verifies: USSD-014, USSD-016.
//
// A menu that does not fit one screen goes on at the next, and a number is
// taken there as well.
func TestALongMenu_USSD_016(t *testing.T) {
	t.Parallel()
	r := newRig(t, func(o *sessions.Options) {
		o.Connection = func(string) sessions.Connection { return sessions.Connection{Limits: adapter.Limits{CharsGSM7: 50}} }
	})
	share(r, 9)
	r.dial("*848#").sees("Abay City")
	for range 9 {
		if strings.Contains(r.now.Text, "Abay Bank") {
			break
		}
		if n := len(r.now.Text); n > 50 {
			t.Fatalf("a screen has %d characters", n)
		}
		r.types("98")
	}
	r.types("0").sees("!Choose", "!Abay Bank").types("98").choose("Abay Bank").sees("My money")
}

// Verifies: USSD-014, CHN-014.
//
// A gateway that does not number its events has the choice answered once,
// also when it comes twice. A session that ends at the menu leaves nothing.
func TestAMenuWithoutNumbers_CHN_014(t *testing.T) {
	t.Parallel()
	now := time.Now()
	r := newRig(t, func(o *sessions.Options) { o.Now = func() time.Time { return now } })
	share(r, 2)
	send := func(kind adapter.EventKind, text string) *rig {
		t.Helper()
		var err error
		r.now, err = r.HandleUSSD(t.Context(), adapter.Event{Kind: kind, Adapter: "gateway", Session: "s", MSISDN: number, ShortCode: "848", Text: text})
		if err != nil {
			t.Fatal(err)
		}
		return r
	}
	send(adapter.EventBegin, "").sees("Abay City")
	send(adapter.EventContinue, "2").sees("My money")
	send(adapter.EventContinue, "2").sees("My money")
	now = now.Add(time.Minute)
	send(adapter.EventContinue, "2").sees("No loans")

	send(adapter.EventBegin, "").sees("Abay City")
	send(adapter.EventEnd, "")
	send(adapter.EventContinue, "2").sees("This session has ended.").ends(true)
}
