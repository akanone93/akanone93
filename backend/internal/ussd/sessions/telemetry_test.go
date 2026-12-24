// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions_test

import (
	"context"
	"fmt"
	"maps"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"google.golang.org/protobuf/proto"

	"github.com/nightCode42/plux3/backend/internal/analytics"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/textmeter"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/telemetry"
)

// records are what the telemetry of the sessions wrote.
type records struct {
	t        *testing.T
	exporter *telemetry.Exporter

	mu     sync.Mutex
	next   int
	counts textmeter.Counts
	// names count the events by name, and named those with a person.
	names, named map[string]int
	text         strings.Builder
	debug        []*pluxv1.DevEvent
	follow       bool
}

func (r *records) New() (string, error) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.next++
	return fmt.Sprintf("event-%d", r.next), nil
}

func (r *records) WriteEvents(_ context.Context, b analytics.Batch) error {
	for _, e := range b.Events {
		r.names[e.Name]++
		if b.UserHash != "" {
			r.named[e.Name]++
		}
		fmt.Fprintf(&r.text, "%s %s %s %s %s\n", b.UserHash, e.Name, e.PluginKey, e.Route, e.Fields)
	}
	return nil
}

func (r *records) IsTestNumber(context.Context, string, string, string, string) (bool, error) {
	return r.follow, nil
}

func (r *records) WriteDebug(_ context.Context, _, _, _ string, events []telemetry.DebugEvent) error {
	for _, e := range events {
		d := &pluxv1.DevEvent{}
		if err := proto.Unmarshal(e.Event, d); err != nil {
			return err
		}
		r.debug = append(r.debug, d)
		r.text.Write(e.Event)
	}
	return nil
}

func (r *records) Count(_ textmeter.Key, c textmeter.Counts) {
	r.mu.Lock()
	defer r.mu.Unlock()
	r.counts.Sessions += c.Sessions
	r.counts.Screens += c.Screens
}

// wants checks the sessions and screens that were metered and the events, by
// name.
func (r *records) wants(sessions, screens int64, names map[string]int) {
	r.t.Helper()
	if err := r.exporter.Flush(r.t.Context()); err != nil {
		r.t.Fatal(err)
	}
	if r.counts.Sessions != sessions || r.counts.Screens != screens {
		r.t.Errorf("%d sessions and %d screens were metered, want %d and %d", r.counts.Sessions, r.counts.Screens, sessions, screens)
	}
	if !maps.Equal(r.names, names) {
		r.t.Errorf("the events are %v, want %v", r.names, names)
	}
}

// listening is an option that records what the sessions tell.
func listening(t *testing.T) (*records, func(*sessions.Options)) {
	t.Helper()
	r := &records{t: t, names: map[string]int{}, named: map[string]int{}}
	x, err := telemetry.New(telemetry.Options{Events: r, Dev: r, Counter: r, IDs: r, Now: time.Now})
	if err != nil {
		t.Fatal(err)
	}
	r.exporter = x
	return r, func(o *sessions.Options) { o.Parts.Telemetry = x }
}

// Verifies: CHN-022, CHN-030, SEC-161.
//
// Of a person who has not agreed, a session tells that it began and ended, and
// nothing of them. Every screen is metered once, also when each event is
// delivered twice, and the end is told once, however it comes.
func TestWithoutConsentOnlyWhatIsNecessary_CHN_022(t *testing.T) {
	t.Parallel()
	heard, option := listening(t)
	r := newRig(t, option)
	r.twice = true
	r.dial("*847#").choose("My money").choose("Send").types("500").choose("Pay").types("00")
	r.choose("Exit").ends(true)
	heard.wants(1, 7, map[string]int{"session_start": 1, "session_end": 1})
	if len(heard.named) != 0 {
		t.Errorf("the events %v name the person", heard.named)
	}
	r.twice = false
	r.dial("*847#")
	if err := r.sim.Hang(t.Context(), r.session); err != nil {
		t.Fatal(err)
	}
	heard.wants(2, 8, map[string]int{"session_start": 2, "session_end": 2})
	if text := heard.text.String(); strings.Contains(text, "911223344") || strings.Contains(text, "500") {
		t.Error("the telemetry shows a number or what was typed")
	}
}

// Verifies: CHN-021, CHN-022.
//
// From the moment a person agrees, the session tells of pages and actions
// under the hash of their number. The next session remembers their answer.
func TestConsentOpensTheTelemetry_CHN_021(t *testing.T) {
	t.Parallel()
	heard, option := listening(t)
	m := &memory{all: map[string]textrt.Profile{}}
	r := newRig(t, option, func(o *sessions.Options) { o.Parts.Profiles = m })
	r.releases.all[1] = fixture{sequence: 1, channel: `"consent": true, `}.release(t)
	r.dial("*847#").sees("May we record").choose("Yes")
	r.choose("My money").choose("Send")
	heard.wants(1, 4, map[string]int{"session_start": 1, "screen_view": 2, "action_run": 1})
	if want := map[string]int{"screen_view": 2, "action_run": 1}; !maps.Equal(heard.named, want) {
		t.Errorf("the events that name the person are %v, want %v", heard.named, want)
	}
	r.dial("*847#")
	heard.wants(2, 5, map[string]int{"session_start": 2, "screen_view": 2, "action_run": 1})
	if heard.named["session_start"] != 1 {
		t.Error("the second session does not know who agreed")
	}
}

// Verifies: USSD-038.
//
// The dev tools see the screens and actions of a test number, in one session
// whichever instance answers, and nothing that was typed.
func TestATestNumberIsFollowed_USSD_038(t *testing.T) {
	t.Parallel()
	heard, option := listening(t)
	heard.follow = true
	bank, institution := withInstitution(t)
	r := newRig(t, institution, option)
	r.dial("*847#").choose("Vault").choose("Sign in").types(goodPIN).sees("signed in")
	// The vault has a source that asks for a person who is signed in.
	heard.wants(1, 4, map[string]int{"session_start": 1, "error": 1})
	var devices, paths []string
	traces := 0
	for _, d := range heard.debug {
		if !slices.Contains(devices, d.DeviceId) {
			devices = append(devices, d.DeviceId)
		}
		if l := d.GetLog(); l != nil && l.NodePath != "" {
			paths = append(paths, l.NodePath)
		}
		if d.GetActionTrace() != nil {
			traces++
		}
	}
	if len(devices) != 1 || traces == 0 || !slices.Contains(paths, "vault:vault") {
		t.Errorf("the stream has the sessions %v, %d traces and the screens %v", devices, traces, paths)
	}
	text := heard.text.String()
	for i, x := range []string{goodPIN, strings.TrimPrefix(number, "+"), "cust-8841"} {
		if strings.Contains(text, x) {
			t.Errorf("the stream shows the secret %d", i)
		}
	}
	if len(bank.events()) == 0 {
		t.Error("the person did not sign in")
	}
}

// Verifies: USSD-029, CHN-030.
//
// A push nobody has seen is no session; one that was taken is.
func TestOnlyAPushThatWasSeenIsMetered_CHN_030(t *testing.T) {
	t.Parallel()
	heard, option := listening(t)
	r := newRig(t, option)
	if err := r.instances[0].Open(t.Context(), opening("wallet", "balance"), func(context.Context, push.Screen) (string, error) {
		return "", push.ErrNotSent
	}); err == nil {
		t.Fatal("the operator's refusal was lost")
	}
	heard.wants(0, 0, map[string]int{})
	if _, err := r.pushes(opening("wallet", "balance")); err != nil {
		t.Fatal(err)
	}
	r.choose("Send")
	heard.wants(1, 2, map[string]int{"session_start": 1})
}
