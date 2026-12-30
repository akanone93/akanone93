// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package telemetry

import (
	"context"
	"fmt"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/analytics"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/textmeter"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

type seq struct{ n int }

func (s *seq) New() (string, error) { s.n++; return strconv.Itoa(s.n), nil }

type world struct {
	mu      sync.Mutex
	batches []analytics.Batch
	debug   []DebugEvent
	until   map[string]time.Time
	now     time.Time
	counts  textmeter.Counts
}

func (w *world) WriteEvents(_ context.Context, b analytics.Batch) error {
	w.batches = append(w.batches, b)
	return nil
}

func (w *world) IsTestNumber(_ context.Context, _, _, _, hash string) (bool, error) {
	return w.now.Before(w.until[hash]), nil
}

func (w *world) WriteDebug(_ context.Context, _, _, _ string, e []DebugEvent) error {
	w.debug = append(w.debug, e...)
	return nil
}

func (w *world) Count(_ textmeter.Key, c textmeter.Counts) {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.counts.Sessions += c.Sessions
	w.counts.Screens += c.Screens
}

// stored is everything that was written, as text to search.
func (w *world) stored() string {
	var s strings.Builder
	for _, b := range w.batches {
		fmt.Fprintf(&s, "%s|%s|%s|", b.Channel, b.UserHash, b.Locale)
		for _, e := range b.Events {
			fmt.Fprintf(&s, "%s|%s|%s|%s|", e.Name, e.PluginKey, e.Route, e.Fields)
		}
	}
	for _, e := range w.debug {
		s.Write(e.Event)
	}
	return s.String()
}

func setup(t *testing.T) (*world, *Exporter) {
	t.Helper()
	w := &world{now: time.Date(2026, 1, 2, 3, 0, 0, 0, time.UTC), until: map[string]time.Time{}}
	e, err := New(Options{Events: w, Dev: w, Counter: w, IDs: &seq{}, Now: func() time.Time { return w.now }})
	if err != nil {
		t.Fatal(err)
	}
	return w, e
}

const (
	number = "+251911234567"
	pin    = "493817"
	typed  = "typed-account-note"
)

// play runs a session that handles the planted values.
func play(r *Recorder) {
	ctx := context.Background()
	r.Emit(ctx, textrt.Event{Name: "session_start"})
	r.Screen("bank", "pay")
	r.Emit(ctx, textrt.Event{Name: "screen_view", Plugin: "bank", Page: "pay"})
	r.Action(textrt.RunTrace{
		RunID: "r1", GraphID: "g", Route: "pay", Plugin: "bank", Status: textrt.TraceFailed, ErrorCode: "PLX-1",
		Steps: []textrt.StepTrace{{
			ID: "s", Action: "call", Status: textrt.TraceOK,
			Inputs: map[string]pxl.Value{"a": number, "b": pin, "c": typed},
			Output: typed,
		}},
	})
	r.Emit(ctx, textrt.Event{Name: "error", Plugin: "bank", Page: "pay", Attributes: map[string]string{"code": "PLX-1"}})
	r.Emit(ctx, textrt.Event{Name: "custom", Plugin: "bank", Attributes: map[string]string{"name": "to " + number}})
	r.End(time.Minute)
}

// session is a session of a person who has not granted consent, in an app
// that asks for it or not.
func session(required bool) Session {
	return Session{
		Organization: "o", App: "a", Environment: "e", ID: "s1", UserHash: "hash", Locale: "am",
		ConsentRequired: required, Consent: func() bool { return false },
	}
}

// Verifies: CHN-022, USSD-038.
func TestNoNumberPINOrTypedTextIsKept_CHN_022_USSD_038(t *testing.T) {
	t.Parallel()
	w, e := setup(t)
	w.until["hash"] = w.now.Add(time.Hour)
	play(e.Session(session(false)))
	if err := e.Flush(context.Background()); err != nil {
		t.Fatal(err)
	}
	got := w.stored()
	for i, planted := range []string{number, pin, typed, "251911234567"} {
		if strings.Contains(got, planted) {
			t.Errorf("planted value %d was kept", i)
		}
	}
	if len(w.batches) != 1 || w.batches[0].Channel != "ussd" || w.batches[0].UserHash != "hash" || len(w.debug) == 0 {
		t.Errorf("batches %d, dev events %d", len(w.batches), len(w.debug))
	}
	if w.counts.Sessions != 1 || w.counts.Screens != 1 {
		t.Errorf("counted %+v", w.counts)
	}
}

// Verifies: SEC-161.
func TestEventWithoutConsentIsNotStored_SEC_161(t *testing.T) {
	t.Parallel()
	w, e := setup(t)
	play(e.Session(session(true)))
	if err := e.Flush(context.Background()); err != nil {
		t.Fatal(err)
	}
	for _, b := range w.batches {
		if b.UserHash != "" || b.Locale != "" {
			t.Error("an event without consent names the person")
		}
		for _, ev := range b.Events {
			if ev.Category != necessary {
				t.Errorf("%s was stored without consent", ev.Name)
			}
		}
	}
	if len(w.batches) == 0 || len(w.debug) != 0 {
		t.Errorf("batches %d, dev events %d", len(w.batches), len(w.debug))
	}
}

// Verifies: USSD-038.
func TestDevStreamEndsWithTheAllowlist_USSD_038(t *testing.T) {
	t.Parallel()
	w, e := setup(t)
	w.until["hash"] = w.now.Add(time.Hour)
	w.now = w.now.Add(time.Hour)
	play(e.Session(session(false)))
	if err := e.Flush(context.Background()); err != nil {
		t.Fatal(err)
	}
	if len(w.debug) != 0 {
		t.Errorf("%d dev events after the expiry", len(w.debug))
	}
}

// Verifies: CHN-024.
func TestPausedSessionIsNotRecorded_CHN_024(t *testing.T) {
	t.Parallel()
	w, e := setup(t)
	s := session(false)
	s.Paused = true
	play(e.Session(s))
	if err := e.Flush(context.Background()); err != nil {
		t.Fatal(err)
	}
	if len(w.batches) != 0 || w.counts != (textmeter.Counts{}) {
		t.Errorf("recorded %d batches and %+v", len(w.batches), w.counts)
	}
}

// Verifies: CHN-022.
func TestFullBufferDropsAndCounts_CHN_022(t *testing.T) {
	t.Parallel()
	_, e := setup(t)
	r := e.Session(session(false))
	for range queueSize/2 + 1 {
		r.Emit(context.Background(), textrt.Event{Name: "error", Plugin: "p", Page: "r"})
	}
	if e.Dropped() == 0 {
		t.Error("nothing was counted as dropped")
	}
}
