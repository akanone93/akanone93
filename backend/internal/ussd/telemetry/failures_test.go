// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package telemetry

import (
	"context"
	"errors"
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
)

var errDown = errors.New("down")

// sink fails where it is told to, and tells of each batch of events.
type sink struct {
	mu                      sync.Mutex
	events, numbers, writes error
	batches                 []int
	devEvents               []DebugEvent
	wrote                   chan int
}

func (s *sink) WriteEvents(_ context.Context, b analytics.Batch) error {
	s.mu.Lock()
	s.batches = append(s.batches, len(b.Events))
	err := s.events
	s.mu.Unlock()
	if s.wrote != nil {
		s.wrote <- len(b.Events)
	}
	return err
}

func (s *sink) IsTestNumber(context.Context, string, string, string, string) (bool, error) {
	return s.numbers == nil, s.numbers
}

func (s *sink) WriteDebug(_ context.Context, _, _, _ string, e []DebugEvent) error {
	s.devEvents = append(s.devEvents, e...)
	return s.writes
}

func (*sink) Count(textmeter.Key, textmeter.Counts) {}

type noIDs struct{}

func (noIDs) New() (string, error) { return "", errDown }

func exporter(t *testing.T, s *sink, ids IDs) *Exporter {
	t.Helper()
	e, err := New(Options{Events: s, Dev: s, Counter: s, IDs: ids, Now: func() time.Time { return time.Unix(0, 0) }})
	if err != nil {
		t.Fatal(err)
	}
	return e
}

func TestNewNeedsEveryPart(t *testing.T) {
	t.Parallel()
	s := &sink{}
	full := Options{Events: s, Dev: s, Counter: s, IDs: &seq{}, Now: time.Now}
	for name, without := range map[string]func(*Options){
		"events":  func(o *Options) { o.Events = nil },
		"dev":     func(o *Options) { o.Dev = nil },
		"counter": func(o *Options) { o.Counter = nil },
		"ids":     func(o *Options) { o.IDs = nil },
		"clock":   func(o *Options) { o.Now = nil },
	} {
		o := full
		without(&o)
		if e, err := New(o); err == nil || e != nil {
			t.Errorf("an exporter without %s was made", name)
		}
	}
}

// Verifies: CHN-022.
//
// What cannot be written is dropped, counted and reported, and is not tried
// again.
func TestFailedWritesAreDroppedAndCounted_CHN_022(t *testing.T) {
	t.Parallel()
	for name, c := range map[string]struct {
		sink    *sink
		dropped int64
	}{
		"events":            {&sink{events: errDown}, 1},
		"the test numbers":  {&sink{numbers: errDown}, 1},
		"the dev events":    {&sink{writes: errDown}, 1},
		"events and events": {&sink{events: errDown, writes: errDown}, 2},
	} {
		s := c.sink
		e := exporter(t, s, &seq{})
		e.Session(Session{UserHash: "h"}).Emit(t.Context(), textrt.Event{Name: "session_start"})

		err := e.Flush(t.Context())

		if !errors.Is(err, errDown) || e.Dropped() != c.dropped {
			t.Errorf("%s: %v, %d dropped, want %d", name, err, e.Dropped(), c.dropped)
		}
		written := len(s.batches)
		if err := e.Flush(t.Context()); err != nil || len(s.batches) != written {
			t.Errorf("%s: tried again: %v", name, err)
		}
	}
}

func TestAnEventWithoutIdentifierOrFieldsIsDropped(t *testing.T) {
	t.Parallel()
	s := &sink{}
	e := exporter(t, s, noIDs{})
	e.Session(Session{}).ControlApplied(1, "applied")
	if err := e.Flush(t.Context()); err != nil || e.Dropped() != 1 || len(s.batches) != 0 {
		t.Errorf("no identifier: %v, %d dropped, %d batches", err, e.Dropped(), len(s.batches))
	}

	e = exporter(t, s, &seq{})
	e.Session(Session{}).record("odd", necessary, "", "", map[string]any{"c": make(chan int)})
	if err := e.Flush(t.Context()); err != nil || e.Dropped() != 1 || len(s.batches) != 0 {
		t.Errorf("fields that are not JSON: %v, %d dropped, %d batches", err, e.Dropped(), len(s.batches))
	}
}

// A dev event that cannot be encoded is not written.
func TestADevEventThatCannotBeEncodedIsDropped(t *testing.T) {
	t.Parallel()
	s := &sink{}
	e := exporter(t, s, &seq{})
	e.Session(Session{UserHash: "h"}).log("not \xff UTF-8", "")
	if err := e.Flush(t.Context()); err == nil || e.Dropped() != 1 || len(s.devEvents) != 0 {
		t.Errorf("%v, %d dropped, %d written", err, e.Dropped(), len(s.devEvents))
	}
}

// Verifies: CHN-022.
//
// Run writes a full batch without waiting for more, and what is left when it
// ends, and reports what failed.
func TestRunWritesBatchesAndWhatIsLeft_CHN_022(t *testing.T) {
	t.Parallel()
	s := &sink{events: errDown, wrote: make(chan int, queueSize)}
	e := exporter(t, s, &seq{})
	r := e.Session(Session{})
	for range batchSize {
		r.ControlApplied(1, "applied")
	}
	ctx, cancel := context.WithCancel(t.Context())
	defer cancel()
	var failures sync.Map
	done := make(chan struct{})
	go func() {
		defer close(done)
		e.Run(ctx, func(err error) { failures.Store(errors.Is(err, errDown), true) })
	}()

	total := <-s.wrote
	for range 3 {
		r.ControlApplied(2, "applied")
	}
	cancel()
	<-done
	for len(s.wrote) > 0 {
		total += <-s.wrote
	}

	if _, ok := failures.Load(true); !ok || total != batchSize+3 || e.Dropped() != batchSize+3 {
		t.Errorf("wrote %d, dropped %d", total, e.Dropped())
	}
}

// Verifies: CHN-030.
func TestPushesAndMessagesAreMetered_CHN_030(t *testing.T) {
	t.Parallel()
	w, e := setup(t)
	m := &meter{}
	e.o.Counter = m
	r := e.Session(Session{Organization: "o", App: "a", Environment: "e"})

	r.Push()
	r.SMS(3)
	r.SMS(0)
	r.ControlApplied(1, "applied")

	want := []textmeter.Counts{{Pushes: 1}, {Segments: 3}}
	key := textmeter.Key{Organization: "o", App: "a", Environment: "e", Channel: Channel}
	if !slices.Equal(m.counts, want) || !slices.Equal(m.keys, []textmeter.Key{key, key}) {
		t.Errorf("metered %+v for %+v", m.counts, m.keys)
	}
	if err := e.Flush(t.Context()); err != nil || len(w.batches) != 1 {
		t.Fatalf("%d batches (%v)", len(w.batches), err)
	}
	ev := w.batches[0].Events[0]
	if ev.Name != eventControlApplied || string(ev.Fields) != `{"outcome":"applied","version":1}` {
		t.Errorf("recorded %s %s", ev.Name, ev.Fields)
	}
}

type meter struct {
	keys   []textmeter.Key
	counts []textmeter.Counts
}

func (m *meter) Count(k textmeter.Key, c textmeter.Counts) {
	m.keys, m.counts = append(m.keys, k), append(m.counts, c)
}

// Verifies: SEC-161, SEC-092.
//
// Events have the category consent is asked for, and no long number leaves in
// an attribute.
func TestEventsAreCategorisedAndBlanked_SEC_161(t *testing.T) {
	t.Parallel()
	w, e := setup(t)
	r := e.Session(Session{})
	want := map[string]string{
		"session_start": necessary, "error": necessary, "fatal_error": necessary, "control_applied": necessary,
		"experiment_exposure": experiments, "flag_evaluated": experiments, "screen_view": usage,
	}
	for name := range want {
		r.Emit(t.Context(), textrt.Event{Name: name, Attributes: map[string]string{
			"a": "call +251911234567 or 0911234567", "b": "123456",
		}})
	}
	if err := e.Flush(t.Context()); err != nil {
		t.Fatal(err)
	}

	got := map[string]string{}
	for _, b := range w.batches {
		for _, ev := range b.Events {
			got[ev.Name] = ev.Category
			if fields := string(ev.Fields); strings.Contains(fields, "911234567") || !strings.Contains(fields, "123456") {
				t.Errorf("%s has %s", ev.Name, fields)
			}
		}
	}
	for name, category := range want {
		if got[name] != category {
			t.Errorf("%s is %q, want %q", name, got[name], category)
		}
	}
}

// Verifies: USSD-038.
//
// The dev tools see a fatal error by its code and a run with the outcome of
// each step, and nothing of a person who is not known.
func TestTheDevStreamShowsRunsAndErrors_USSD_038(t *testing.T) {
	t.Parallel()
	s := &sink{}
	e := exporter(t, s, &seq{})
	e.Session(Session{}).log("nobody", "")
	r := e.Session(Session{ID: "s1", UserHash: "h"})
	statuses := map[textrt.TraceStatus]pluxv1.DevRunStatus{
		textrt.TraceOK:            pluxv1.DevRunStatus_DEV_RUN_STATUS_SUCCEEDED,
		textrt.TraceFailed:        pluxv1.DevRunStatus_DEV_RUN_STATUS_FAILED,
		textrt.TraceCancelled:     pluxv1.DevRunStatus_DEV_RUN_STATUS_CANCELLED,
		textrt.TraceWaiting:       pluxv1.DevRunStatus_DEV_RUN_STATUS_RUNNING,
		textrt.TraceStatus("odd"): pluxv1.DevRunStatus_DEV_RUN_STATUS_UNSPECIFIED,
	}
	for in := range statuses {
		r.Action(textrt.RunTrace{RunID: "r", Status: in, Steps: []textrt.StepTrace{{Status: in, ErrorKind: "timeout"}}})
	}
	r.Emit(t.Context(), textrt.Event{Name: "fatal_error", Plugin: "p", Page: "g", Attributes: map[string]string{"code": "PLX-9", "text": "secret words"}})
	if err := e.Flush(t.Context()); err != nil {
		t.Fatal(err)
	}

	var seen []pluxv1.DevRunStatus
	var fatal *pluxv1.ErrorEvent
	for _, raw := range s.devEvents {
		d := &pluxv1.DevEvent{}
		if err := proto.Unmarshal(raw.Event, d); err != nil {
			t.Fatal(err)
		}
		if d.DeviceId != "ussd:s1" || strings.Contains(string(raw.Event), "secret words") {
			t.Errorf("a dev event of %q: %s", d.DeviceId, d)
		}
		if a := d.GetActionTrace(); a != nil {
			seen = append(seen, a.Status)
			if a.Error != nil || a.Steps[0].Status != a.Status || a.Steps[0].Error.Reason != "timeout" {
				t.Errorf("a run %s", a)
			}
		}
		if d.GetError() != nil {
			fatal = d.GetError()
		}
	}
	for _, want := range statuses {
		if !slices.Contains(seen, want) {
			t.Errorf("no run %s", want)
		}
	}
	if fatal == nil || !fatal.Fatal || fatal.Error.Code != "PLX-9" || fatal.NodePath != "p:g" {
		t.Errorf("the error is %s", fatal)
	}
}
