// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"context"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions/parts"
)

// tight are the defaults with lower values.
func tight(t *testing.T, lower map[limits.Key]int64) limits.Set {
	t.Helper()
	set := limits.Defaults()
	for key, value := range lower {
		var err error
		if set, err = set.Tighten(key, limits.ScopeApp, value); err != nil {
			t.Fatal(err)
		}
	}
	return set
}

// lowered is a rig whose bank, under *847#, has the limits that set gives it.
// Another app, under *849#, has those of the installation.
func lowered(t *testing.T, set func() limits.Set, change ...func(*sessions.Options)) (*rig, *time.Time) {
	t.Helper()
	r, now := held(t, nil, append(change, func(o *sessions.Options) {
		installation := o.Limits
		o.LimitsOf = func(organization, app, environment string) limits.Set {
			if (routing.AppRef{Organization: organization, App: app, Environment: environment}) == bank {
				return set()
			}
			return installation
		}
	})...)
	r.routes.targets["849"] = routing.Target{Kind: routing.KindApp, App: routing.AppRef{Organization: "org", App: "other", Environment: "env"}}
	return r, now
}

// Verifies: LIM-002, USSD-016, USSD-040.
//
// What an app has lowered holds for its sessions, over all instances: the room
// of a screen and the sessions of a number in an hour. Another app of the same
// installation has the installation's.
func TestLimitsOfAnApp_LIM_002(t *testing.T) {
	t.Parallel()
	own := tight(t, map[limits.Key]int64{limits.UssdScreenCharsGsm: 32, limits.UssdSessionsPerNumberPerHour: 2})
	r, _ := lowered(t, func() limits.Set { return own })
	for range 2 {
		r.dial("*847#").sees("My money", "98 More", "!Exit").ends(false)
		for strings.Contains(r.now.Text, "98 More") {
			if n := len(r.now.Text); n > 32 {
				t.Fatalf("a screen has %d characters:\n%s", n, r.now.Text)
			}
			r.types("98")
		}
		r.sees("Exit")
	}
	r.dial("*847#").ends(true)
	if n := r.events("limited"); n != 1 {
		t.Errorf("%v events are limited, want 1", n)
	}
	for range 3 {
		r.dial("*849#").sees("My money", "Exit", "!98 More").ends(false)
	}
	r.silent(number)
}

// Verifies: LIM-002, USSD-014.
//
// The menu of a shared code belongs to no app. The limits of the app that is
// chosen from it hold from its first screen on.
func TestLimitsAfterASharedMenu_LIM_002(t *testing.T) {
	t.Parallel()
	own := tight(t, map[limits.Key]int64{limits.UssdScreenCharsGsm: 32})
	r, _ := lowered(t, func() limits.Set { return own })
	r.twice = true
	share(r, 3)
	r.dial("*848#").sees("Abay City", "1. Service 1", "3. Abay Bank", "!98 More")
	r.choose("Abay Bank").sees("My money", "98 More", "!Exit")
	r.dial("*848*3#").sees("My money", "98 More", "!Exit")
	r.dial("*848*1#").sees("My money", "Exit", "!98 More")
}

// Verifies: LIM-002, CHN-012.
//
// A limit that is lowered while people are in a session holds from their next
// step: how many screens the session may have and how long it waits.
func TestLimitsOfARunningSession_LIM_002(t *testing.T) {
	t.Parallel()
	var own atomic.Pointer[limits.Set]
	lower := func(l map[limits.Key]int64) {
		set := tight(t, l)
		own.Store(&set)
	}
	lower(nil)
	r, now := lowered(t, func() limits.Set { return *own.Load() })
	step := func(session, text string) *rig {
		r.session = session
		return r.types(text)
	}
	ofBank := r.dial("*847#").choose("My money").sees("Birr 100").session
	ofOther := r.dial("*849#").choose("My money").sees("Birr 100").session
	lower(map[limits.Key]int64{limits.UssdScreensPerSession: 2})
	step(ofBank, "1").ends(true)
	step(ofOther, "1").sees("Sent 0 times").ends(false)

	lower(map[limits.Key]int64{limits.UssdSessionLifetime: 60_000})
	ofBank = r.dial("*847#").sees("My money").session
	*now = now.Add(time.Minute)
	step(ofBank, "1").ends(true)
	step(ofOther, "00").sees("My money").ends(false)
	if n := r.events("expired"); n != 1 {
		t.Errorf("%v events are of an expired session, want 1", n)
	}
}

// Verifies: LIM-002.
//
// The parts that serve a step are told the limits of its app.
func TestLimitsReachTheParts_LIM_002(t *testing.T) {
	t.Parallel()
	own := tight(t, map[limits.Key]int64{limits.SmsPerNumberPerDay: 1})
	var got atomic.Int64
	inForce := parts.Limits(limits.Defaults())
	r, _ := lowered(t, func() limits.Set { return own }, func(o *sessions.Options) {
		o.Parts.Messages = messages(func(ctx context.Context, s sessions.Step) error {
			current, ok := sessions.Current(ctx)
			if !ok || current.Limits.Get(limits.SmsPerNumberPerDay) != s.Limits.Get(limits.SmsPerNumberPerDay) {
				t.Error("the step of the context has other limits")
			}
			if set, err := inForce(ctx, "", ""); err != nil || set.Get(limits.SmsPerNumberPerDay) != s.Limits.Get(limits.SmsPerNumberPerDay) {
				t.Errorf("the user data has other limits: %v", err)
			}
			got.Store(s.Limits.Get(limits.SmsPerNumberPerDay))
			return nil
		})
	})
	for code, want := range map[string]int64{"*847#": 1, "*849#": limits.Defaults().Get(limits.SmsPerNumberPerDay)} {
		if r.dial(code).choose("Vault").choose("Text me").sees("sent"); got.Load() != want {
			t.Errorf("a message of %s was sent under %d a day, want %d", code, got.Load(), want)
		}
	}
	if set, err := inForce(context.Background(), "", ""); err != nil || set.Get(limits.SmsPerNumberPerDay) != limits.Defaults().Get(limits.SmsPerNumberPerDay) {
		t.Errorf("outside a session: %v", err)
	}
}

// Verifies: LIM-002, USSD-020.
//
// What speaks to the institution goes by the limits of the step as well. It is
// seen with the size of an answer: the bank's is longer than one byte.
func TestLimitsOfTheInstitutionsAnswer_LIM_002(t *testing.T) {
	t.Parallel()
	_, option := withInstitution(t)
	var own atomic.Pointer[limits.Set]
	set := limits.Defaults()
	own.Store(&set)
	r, _ := lowered(t, func() limits.Set { return *own.Load() }, option)
	r.dial("*847#").choose("Vault").sees("Tier 2")
	short, err := set.Tighten(limits.UssdDelegateResponseBytes, limits.ScopeInstallation, 1)
	if err != nil {
		t.Fatal(err)
	}
	own.Store(&short)
	r.dial("*847#").choose("Vault").sees("Tier 0")
}

// messages is a part that is called with each message.
type messages func(ctx context.Context, s sessions.Step) error

func (m messages) SendTemplate(ctx context.Context, s sessions.Step, _ textrt.TemplateSMS) error {
	return m(ctx, s)
}

func (m messages) SendText(ctx context.Context, s sessions.Step, _, _ string) error { return m(ctx, s) }
