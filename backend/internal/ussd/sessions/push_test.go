// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"context"
	"errors"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

const heading = "Abay Bank"

// opening is a push of the bank to the person of the rig.
func opening(plugin, page string) push.Opening {
	return push.Opening{
		Scope:   push.Scope{Organization: bank.Organization, App: bank.App, Environment: bank.Environment},
		Adapter: "simulated", ShortCode: "847", Number: number, Plugin: plugin, Page: page, Heading: heading,
	}
}

// pushes opens a session from the network's side, as the sender does.
func (r *rig) pushes(o push.Opening) (push.Screen, error) {
	r.t.Helper()
	var first push.Screen
	err := r.instances[0].Open(r.t.Context(), o, func(ctx context.Context, s push.Screen) (string, error) {
		first = s
		id, err := r.sim.Push(ctx, adapter.Push{MSISDN: o.Number, ShortCode: o.ShortCode, Text: o.Heading + "\n" + s.Text, Reply: !s.End})
		r.session, r.now = id, adapter.Reply{Text: s.Text, End: s.End}
		return id, err
	})
	return first, err
}

// clocked is an option that lets a test move the time.
func clocked() (*time.Time, func(*sessions.Options)) {
	now := time.Now()
	return &now, func(o *sessions.Options) { o.Now = func() time.Time { return now } }
}

// Verifies: USSD-029, CHN-012.
//
// A push begins a session that the person goes on with under the operator's
// identifier, on any instance, with room for the heading on every screen.
func TestAPushBeginsASession_USSD_029(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	first, err := r.pushes(opening("wallet", "balance"))
	if err != nil {
		t.Fatal(err)
	}
	if first.AsksPIN || first.End || !strings.Contains(first.Text, "Birr 100") {
		t.Fatalf("the first screen is %+v", first)
	}
	r.choose("Send").sees("Sent 0 times").types("25").choose("Pay").types("0").sees("Sent 1 times")
	if got := r.events("pushed"); got != 1 {
		t.Errorf("%v pushed sessions were counted, want 1", got)
	}
	r.silent(number)
}

// Verifies: USSD-029, USSD-016.
//
// A long page is cut so that the heading and the screen fit together.
func TestTheHeadingHasRoom_USSD_029(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.releases.all[1] = fixture{sequence: 1, balance: strings.Repeat("All is well. ", 40)}.release(t)
	first, err := r.pushes(opening("wallet", "balance"))
	if err != nil {
		t.Fatal(err)
	}
	for range 3 {
		if n := len(heading + "\n" + r.now.Text); n > 182 {
			t.Errorf("the screen takes %d characters with its heading:\n%s", n, r.now.Text)
		}
		r.types("99")
	}
	if first.End {
		t.Error("the long page ended the session")
	}
}

// Verifies: USSD-029.
//
// A push the operator did not take leaves nothing behind.
func TestAPushNobodySaw_USSD_029(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	err := r.instances[0].Open(t.Context(), opening("wallet", "balance"), func(context.Context, push.Screen) (string, error) {
		return "", push.ErrNotSent
	})
	if !errors.Is(err, push.ErrNotSent) {
		t.Fatalf("the failure of the operator came back as %v", err)
	}
	// The person is in no session now, so the next push is not refused.
	if _, err := r.pushes(opening("wallet", "balance")); err != nil {
		t.Fatal(err)
	}
	r.silent(number)
}

// Verifies: USSD-029.
//
// Without a release that can be served, nothing is shown.
func TestAPushWithoutARelease_USSD_029(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	delete(r.releases.all, 1)
	shown := false
	err := r.instances[0].Open(t.Context(), opening("wallet", "balance"), func(context.Context, push.Screen) (string, error) {
		shown = true
		return "x", nil
	})
	if err == nil || shown {
		t.Errorf("something was shown: %t, %v", shown, err)
	}
}

// Verifies: USSD-029, CHN-031.
//
// A push does not end the session the person is in.
func TestAPushDoesNotInterrupt_USSD_029(t *testing.T) {
	t.Parallel()
	r := newRig(t)
	r.dial("*847#").choose("My money").sees("Birr 100")
	dialled := r.session
	if _, err := r.pushes(opening("loans", "loans")); err == nil {
		t.Fatal("a push was shown over a running session")
	}
	r.session = dialled
	r.choose("Send").sees("Sent 0 times")
}

// Verifies: USSD-029, USSD-020.
//
// A pushed session asks for the PIN only until its time has passed, and one
// without a time never.
func TestThePINOfAPush_USSD_029(t *testing.T) {
	t.Parallel()
	for _, c := range []struct {
		name  string
		until time.Duration
		wait  time.Duration
		asks  bool
	}{
		{"in time", time.Minute, 0, true},
		{"too late", time.Minute, 2 * time.Minute, false},
		{"never", 0, 0, false},
	} {
		t.Run(c.name, func(t *testing.T) {
			t.Parallel()
			bank, option := withInstitution(t)
			now, clock := clocked()
			r := newRig(t, option, clock)
			o := opening("vault", "vault")
			if c.until > 0 {
				o.PINUntil = now.Add(c.until)
			}
			if first, err := r.pushes(o); err != nil || first.AsksPIN {
				t.Fatalf("the first screen is %+v, %v", first, err)
			}
			*now = now.Add(c.wait)
			r.choose("Sign in")
			if !c.asks {
				r.sees("do not ask for your PIN", "!To open the vault").ends(true)
				if len(bank.events()) > 0 {
					t.Errorf("the log has %v", bank.events())
				}
				return
			}
			r.sees("To open the vault").types(goodPIN).sees("signed in", "!not signed in")
			r.silent(number, goodPIN)
		})
	}
}

// Verifies: USSD-029.
//
// What a person does in a session they dialled is remembered for the pushes,
// not at every step, and what they do in a pushed one is not.
func TestActionsAreRemembered_USSD_029(t *testing.T) {
	t.Parallel()
	var acted []push.Scope
	now, clock := clocked()
	r := newRig(t, clock, func(o *sessions.Options) {
		o.Parts.Acted = func(_ context.Context, at push.Scope, who string) error {
			if who != number {
				t.Error("another person acted")
			}
			acted = append(acted, at)
			return nil
		}
	})
	r.dial("*847#").choose("My money").choose("Send").types("5")
	if len(acted) != 1 || acted[0] != opening("", "").Scope {
		t.Fatalf("the actions are %v, want one", acted)
	}
	*now = now.Add(time.Minute)
	r.choose("Pay")
	if len(acted) != 2 {
		t.Errorf("a minute later there are %d actions, want 2", len(acted))
	}
	r2 := newRig(t, func(o *sessions.Options) {
		o.Parts.Acted = func(context.Context, push.Scope, string) error {
			t.Error("an action in a pushed session was remembered")
			return nil
		}
	})
	if _, err := r2.pushes(opening("wallet", "balance")); err != nil {
		t.Fatal(err)
	}
	r2.choose("Send").types("5")
}
