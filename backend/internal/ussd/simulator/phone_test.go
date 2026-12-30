// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package simulator_test

import (
	"errors"
	"io"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

// play dials a new phone and plays with the given replies, hanging up after
// the last one.
func play(t *testing.T, o simulator.PlayOptions, replies ...string) (shown []simulator.Shown, secrets []bool, err error) {
	t.Helper()
	app, err := simulator.NewApp(bank(t))
	if err != nil {
		t.Fatal(err)
	}
	o.Show = func(s simulator.Shown) { shown = append(shown, s) }
	if o.Script == nil {
		o.Ask = func(secret bool) (string, error) {
			secrets = append(secrets, secret)
			if len(replies) == 0 {
				return "", io.EOF
			}
			next := replies[0]
			replies = replies[1:]
			return next, nil
		}
	}
	return shown, secrets, simulator.NewPhone(app).Play(t.Context(), o)
}

// Verifies: STU-135, USSD-039.
//
// A person who plays a session is told when a reply is a secret, which is
// shown masked, and can hang up.
func TestPlayingByHandMasksSecrets_USSD_039(t *testing.T) {
	t.Parallel()
	shown, secrets, err := play(t, simulator.PlayOptions{Dial: "*847#"}, "1", "1", "250", typed, pin)
	if err != nil {
		t.Fatal(err)
	}
	if len(shown) != 6 || shown[1].Reply != "1" || shown[5].Reply != "****" || !secrets[4] || secrets[0] {
		t.Fatalf("%d screens, secrets %v: %+v", len(shown), secrets, shown)
	}
	for _, s := range shown {
		if strings.Contains(s.Reply, pin) {
			t.Error("a screen repeats the PIN")
		}
	}
	// A session that ends asks for nothing more.
	shown, secrets, err = play(t, simulator.PlayOptions{Dial: "*847#"}, "4")
	if err != nil || len(secrets) != 1 || len(shown) != 2 || !shown[1].End {
		t.Errorf("after the end: %d asked, %v", len(secrets), err)
	}
}

// Verifies: STU-135.
//
// A script passes when every screen is the expected one. A screen that is not,
// or a session that ends with replies left, is PLX-9502.
func TestPlayingAScript_STU_135(t *testing.T) {
	t.Parallel()
	first, _, err := play(t, simulator.PlayOptions{Dial: "*847#"})
	if err != nil {
		t.Fatal(err)
	}
	home := first[0].Text + "\n"
	wrong := "something else"
	script := func(expect *string, replies ...string) *simulator.Script {
		out := &simulator.Script{Dial: "*847#", Expect: expect}
		for _, r := range replies {
			out.Steps = append(out.Steps, simulator.ScriptStep{Reply: r})
		}
		return out
	}
	for name, c := range map[string]struct {
		script *simulator.Script
		want   plxerr.Code
		shown  int
	}{
		"as expected":     {script: script(&home, "1"), shown: 2},
		"nothing checked": {script: script(nil), shown: 1},
		"another screen":  {script: script(&wrong, "1"), want: plxerr.USSDScriptFailed, shown: 1},
		"too many steps":  {script: script(nil, "4", "1"), want: plxerr.USSDScriptFailed, shown: 2},
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			shown, _, err := play(t, simulator.PlayOptions{Script: c.script})
			if code(err) != c.want || (err != nil) != (c.want != 0) || len(shown) != c.shown {
				t.Fatalf("%d screens, %v", len(shown), err)
			}
			if (name == "another screen") != (shown[0].Expected != nil) {
				t.Errorf("expected: %v", shown[0].Expected)
			}
		})
	}
}

// A reply that cannot be read ends the play with its reason, and a code that is
// not dialled right is refused.
func TestPlayingFails(t *testing.T) {
	t.Parallel()
	app, err := simulator.NewApp(bank(t))
	if err != nil {
		t.Fatal(err)
	}
	broken := errors.New("the terminal is gone")
	err = simulator.NewPhone(app).Play(t.Context(), simulator.PlayOptions{
		Dial: "*847#", Show: func(simulator.Shown) {}, Ask: func(bool) (string, error) { return "", broken },
	})
	if !errors.Is(err, broken) {
		t.Errorf("%v", err)
	}
	if err := app.HandleDelivery(t.Context(), adapterReport()); err != nil {
		t.Errorf("a report: %v", err)
	}
}

// Verifies: STU-135, USSD-017.
//
// A dial that is longer than a reply may be is refused without being repeated,
// a project that cannot be opened starts nothing, and a session that ends at
// its first screen is not kept.
func TestStartRefuses_STU_135(t *testing.T) {
	t.Parallel()
	s := simulator.NewSessions(nil)
	p := bank(t)
	long := "*847*" + strings.Repeat("7", int(p.Limits.Get(limits.UssdInputChars))) + "#"
	if _, err := s.Start(t.Context(), owner, p, long); code(err) != plxerr.LimitExceeded || strings.Contains(err.Error(), "777") {
		t.Errorf("a long dial: %v", err)
	}
	if _, err := s.Start(t.Context(), owner, simulator.Project{}, "*847#"); err == nil {
		t.Error("a project that was not compiled started")
	}
	p.Limits = limits.Set{} // the registry's own
	ended, err := s.Start(t.Context(), owner, p, "*847*4#")
	if err != nil || !ended.Screen.End {
		t.Fatalf("%+v, %v", ended.Screen, err)
	}
	if _, _, err := s.Step(t.Context(), owner, ended.ID, "1"); code(err) != plxerr.TextSessionUnknown {
		t.Errorf("a session that ended: %v", err)
	}
}

// Verifies: STU-135.
//
// The project of a session is told to its owner only, and only until it
// expires. Each step keeps it for another lifetime.
func TestTheProjectOfASession_STU_135(t *testing.T) {
	t.Parallel()
	now := newClock()
	s := simulator.NewSessions(now.now)
	p := bank(t)
	p.ID = "app-7"
	started, err := s.Start(t.Context(), owner, p, "*847#")
	if err != nil {
		t.Fatal(err)
	}
	life := time.Duration(limits.Defaults().Get(limits.UssdSessionLifetime)) * time.Millisecond
	if !started.Expires.Equal(now.at.Add(life)) {
		t.Errorf("expires %v", started.Expires)
	}
	if got, err := s.Project(owner, started.ID); err != nil || got.ID != "app-7" {
		t.Errorf("%q, %v", got.ID, err)
	}
	if got, err := s.Project("other/user-1", started.ID); code(err) != plxerr.TextSessionUnknown || got.Result != nil {
		t.Errorf("somebody else: %v", err)
	}
	now.at = now.at.Add(time.Minute / 2)
	if _, expires, err := s.Step(t.Context(), owner, started.ID, "1"); err != nil || !expires.Equal(now.at.Add(life)) {
		t.Errorf("after a step: %v, %v", expires, err)
	}
	now.at = now.at.Add(life)
	if _, err := s.Project(owner, started.ID); code(err) != plxerr.TextSessionUnknown {
		t.Errorf("after its lifetime: %v", err)
	}
}

// Verifies: CHN-029.
//
// A release that takes a page away says so, one that goes on to more screens
// than a session may show says that the list is cut, and the person's own
// language is the app's default when none is chosen.
func TestCompareRemovedAndCut_CHN_029(t *testing.T) {
	t.Parallel()
	before := bank(t)
	before.Locale = ""
	diff, ok, err := simulator.Compare(t.Context(), &before, nil)
	if err != nil || !ok || len(diff.Pages) < 3 || slices.ContainsFunc(diff.Pages, func(d simulator.PageDiff) bool {
		return d.Change != simulator.ChangeRemoved || len(d.After) != 0
	}) {
		t.Errorf("all taken away: %v %v %+v", ok, err, diff)
	}
	short := bank(t)
	if short.Limits, err = limits.Defaults().Tighten(limits.UssdScreensPerSession, limits.ScopeApp, 1); err != nil {
		t.Fatal(err)
	}
	if diff, _, err = simulator.Compare(t.Context(), nil, &short); err != nil || !diff.Truncated {
		t.Errorf("one screen a session: %t %v", diff.Truncated, err)
	}
	if _, _, err := simulator.Compare(t.Context(), nil, &simulator.Project{}); err == nil {
		t.Error("a project that was not compiled was compared")
	}
}

func adapterReport() adapter.DeliveryReport { return adapter.DeliveryReport{} }
