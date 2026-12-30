// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package telemetry takes what happens in text sessions to the three places
// that want it: the analytics pipeline of devices, tagged with the channel
// (CHN-022); the counters that are metered (CHN-030); and, for the sessions
// of allowlisted test numbers, the dev tools (USSD-038).
//
// Nothing here makes a person wait. Events go into a buffer of a fixed size
// that a background loop writes in batches; when the buffer is full, or a
// write fails, events are dropped and counted.
//
// Nothing a person typed and no phone number gets through: the caller names a
// person only by the keyed hash of the number, the inputs and outputs of
// action steps are left out altogether, screens are named and never quoted,
// and a run of digits long enough to be a number is blanked in the attributes
// of the app's own events (ANL-003, SEC-092).
package telemetry

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"regexp"
	"sync/atomic"
	"time"

	"google.golang.org/protobuf/proto"

	"github.com/nightCode42/plux3/backend/internal/analytics"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/textmeter"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// Channel is the tag of the events of USSD sessions.
const Channel = "ussd"

// The consent categories (SEC-161).
const (
	necessary   = "necessary"
	usage       = "analytics"
	experiments = "experiments"
)

// The events of Appendix G.2 that are more than a row of the analytics here.
const (
	eventSessionStart   = "session_start"
	eventSessionEnd     = "session_end"
	eventError          = "error"
	eventFatalError     = "fatal_error"
	eventControlApplied = "control_applied"
)

const (
	queueSize     = 4096
	batchSize     = 256
	flushInterval = 2 * time.Second
)

// Session is the text session events belong to.
type Session struct {
	Organization, App, Environment string
	// ID is the engine's own name of the session, which shows nothing of the
	// gateway's.
	ID string
	// UserHash is the keyed hash of the person's number; empty when unknown.
	UserHash string
	Locale   string
	Release  int64
	// ConsentRequired says that the app asks for consent, and Consent what
	// the person has said by now (CHN-021).
	ConsentRequired bool
	Consent         func() bool
	// Paused says that the channel of the app was paused when the session
	// began: then nothing of it is recorded (CHN-024).
	Paused bool
}

// allowed says whether events of the category may carry anything.
func (s Session) allowed(category string) bool {
	return category == necessary || !s.ConsentRequired || (s.Consent != nil && s.Consent())
}

// Events is where analytics events are stored; an analytics.Store is one.
type Events interface {
	WriteEvents(ctx context.Context, b analytics.Batch) error
}

// Dev keeps the dev events of the sessions of test numbers.
type Dev interface {
	// IsTestNumber says whether the person is allowlisted now.
	IsTestNumber(ctx context.Context, organization, app, environment, userHash string) (bool, error)
	WriteDebug(ctx context.Context, organization, app, environment string, events []DebugEvent) error
}

// DebugEvent is one encoded plux.v1.DevEvent.
type DebugEvent struct {
	Time  time.Time
	Event []byte
}

// Counter takes what is metered; a textmeter.Meter is one.
type Counter interface {
	Count(k textmeter.Key, c textmeter.Counts)
}

// IDs makes the identifiers of events.
type IDs interface{ New() (string, error) }

// Options configure an Exporter.
type Options struct {
	Events  Events
	Dev     Dev
	Counter Counter
	IDs     IDs
	Now     func() time.Time
}

type item struct {
	session Session
	event   *analytics.Event
	// named says that the event may carry the person.
	named bool
	dev   *pluxv1.DevEvent
}

// Exporter buffers and writes.
type Exporter struct {
	o       Options
	queue   chan item
	dropped atomic.Int64
}

// New returns an exporter; Run writes what it is given.
func New(o Options) (*Exporter, error) {
	if o.Events == nil || o.Dev == nil || o.Counter == nil || o.IDs == nil || o.Now == nil {
		return nil, errors.New("telemetry: events, dev events, a counter, identifiers and a clock are required")
	}
	return &Exporter{o: o, queue: make(chan item, queueSize)}, nil
}

// Dropped is the number of events lost to a full buffer or a failed write.
func (e *Exporter) Dropped() int64 { return e.dropped.Load() }

func (e *Exporter) put(i item) {
	select {
	case e.queue <- i:
	default:
		e.dropped.Add(1)
	}
}

// Run writes batches until ctx ends, then what is left. failed is told of
// each write that did not succeed.
func (e *Exporter) Run(ctx context.Context, failed func(error)) {
	tick := time.NewTicker(flushInterval)
	defer tick.Stop()
	var batch []item
	write := func(ctx context.Context) {
		if err := e.write(ctx, batch); err != nil && failed != nil {
			failed(err)
		}
		batch = batch[:0]
	}
	for {
		select {
		case i := <-e.queue:
			if batch = append(batch, i); len(batch) >= batchSize {
				write(ctx)
			}
		case <-tick.C:
			write(ctx)
		case <-ctx.Done():
			last, cancel := context.WithTimeout(context.WithoutCancel(ctx), flushInterval)
			defer cancel()
			write(last)
			if err := e.Flush(last); err != nil && failed != nil {
				failed(err)
			}
			return
		}
	}
}

// Flush writes what waits in the buffer.
func (e *Exporter) Flush(ctx context.Context) error {
	var batch []item
	for {
		select {
		case i := <-e.queue:
			batch = append(batch, i)
		default:
			return e.write(ctx, batch)
		}
	}
}

type app struct{ organization, app, environment string }

type group struct {
	app
	userHash, locale string
}

type person struct {
	app
	userHash string
}

// write stores a batch. What fails is dropped: holding it would only make
// the buffer overflow later.
func (e *Exporter) write(ctx context.Context, batch []item) error {
	events := map[group][]analytics.Event{}
	debug := map[person][]*pluxv1.DevEvent{}
	for _, i := range batch {
		s := i.session
		at := app{s.Organization, s.App, s.Environment}
		if i.event != nil {
			g := group{app: at}
			if i.named {
				g.userHash, g.locale = s.UserHash, s.Locale
			}
			events[g] = append(events[g], *i.event)
		}
		if i.dev != nil {
			p := person{at, s.UserHash}
			debug[p] = append(debug[p], i.dev)
		}
	}
	var failures []error
	for g, list := range events {
		err := e.o.Events.WriteEvents(ctx, analytics.Batch{
			OrganizationID: g.organization, AppID: g.app.app, EnvironmentID: g.environment,
			Channel: Channel, UserHash: g.userHash, Locale: g.locale, Events: list,
		})
		if err != nil {
			e.dropped.Add(int64(len(list)))
			failures = append(failures, fmt.Errorf("telemetry: write events: %w", err))
		}
	}
	for p, list := range debug {
		if err := e.writeDebug(ctx, p, list); err != nil {
			e.dropped.Add(int64(len(list)))
			failures = append(failures, err)
		}
	}
	return errors.Join(failures...)
}

// writeDebug stores the dev events of a person if they are a test number.
func (e *Exporter) writeDebug(ctx context.Context, p person, list []*pluxv1.DevEvent) error {
	ok, err := e.o.Dev.IsTestNumber(ctx, p.organization, p.app.app, p.environment, p.userHash)
	if err != nil || !ok {
		if err != nil {
			return fmt.Errorf("telemetry: read the test numbers: %w", err)
		}
		return nil
	}
	out := make([]DebugEvent, 0, len(list))
	for _, d := range list {
		data, err := proto.Marshal(d)
		if err != nil {
			return fmt.Errorf("telemetry: encode a dev event: %w", err)
		}
		out = append(out, DebugEvent{Time: time.UnixMicro(d.TimeUnixMicros).UTC(), Event: data})
	}
	if err := e.o.Dev.WriteDebug(ctx, p.organization, p.app.app, p.environment, out); err != nil {
		return fmt.Errorf("telemetry: write dev events: %w", err)
	}
	return nil
}

// Recorder records one session. It holds no state of its own, so a host that
// is made for each step makes one for each.
type Recorder struct {
	e *Exporter
	s Session
}

// Session returns the recorder of a session.
func (e *Exporter) Session(s Session) *Recorder { return &Recorder{e: e, s: s} }

// count meters, and reports whether the session is recorded at all.
func (r *Recorder) count(c textmeter.Counts) bool {
	if r.s.Paused {
		return false
	}
	if c != (textmeter.Counts{}) {
		r.e.o.Counter.Count(textmeter.Key{Organization: r.s.Organization, App: r.s.App, Environment: r.s.Environment, Channel: Channel}, c)
	}
	return true
}

// record queues an analytics event, if consent allows it. Operational events
// without consent are sent without anything about the person.
func (r *Recorder) record(name, category, plugin, route string, fields map[string]any) {
	if !r.s.allowed(category) {
		return
	}
	id, err := r.e.o.IDs.New()
	if err != nil {
		r.e.dropped.Add(1)
		return
	}
	data, err := json.Marshal(fields)
	if err != nil {
		r.e.dropped.Add(1)
		return
	}
	r.e.put(item{session: r.s, named: r.s.allowed(usage), event: &analytics.Event{
		ID: id, Name: name, Time: r.e.o.Now().UTC(), ReleaseSequence: r.s.Release, PluginKey: plugin,
		Route: route, Category: category, Fields: data,
	}})
}

// debug queues a dev event; whether the person is a test number is decided
// when it is written.
func (r *Recorder) debug(d *pluxv1.DevEvent) {
	if r.s.UserHash == "" {
		return
	}
	d.DeviceId = Channel + ":" + r.s.ID
	d.TimeUnixMicros = r.e.o.Now().UnixMicro()
	r.e.put(item{session: r.s, dev: d})
}

func (r *Recorder) log(message, path string) {
	r.debug(&pluxv1.DevEvent{Payload: &pluxv1.DevEvent_Log{Log: &pluxv1.LogEvent{
		Level: pluxv1.DevLogLevel_DEV_LOG_LEVEL_INFO, Source: Channel, Message: message, NodePath: path,
	}}})
}

// End records that the session ended after a time. The runtime itself says so
// only when the person chooses to leave, so the caller tells of every end.
func (r *Recorder) End(after time.Duration) {
	if r.count(textmeter.Counts{}) {
		r.record(eventSessionEnd, necessary, "", "", map[string]any{"duration_ms": after.Milliseconds()})
		r.log("session ended", "")
	}
}

// Screen meters a screen shown to the person and names it in the dev tools. The
// analytics count views of pages, which the runtime reports (Emit): a page may
// take several screens.
func (r *Recorder) Screen(plugin, route string) {
	if r.count(textmeter.Counts{Screens: 1}) {
		r.log("screen shown", plugin+":"+route)
	}
}

// Push meters a push prompt.
func (r *Recorder) Push() { r.count(textmeter.Counts{Pushes: 1}) }

// SMS meters the segments of a message.
func (r *Recorder) SMS(segments int) { r.count(textmeter.Counts{Segments: int64(segments)}) }

// Action shows a run of actions in the dev tools (ACT-030). It is a
// textrt.Tracer; the analytics get the runtime's own event of the run (Emit).
func (r *Recorder) Action(t textrt.RunTrace) {
	if !r.count(textmeter.Counts{}) {
		return
	}
	trace := &pluxv1.ActionTraceEvent{
		RunId: t.RunID, Graph: t.GraphID, Trigger: t.Trigger, NodePath: t.Plugin + ":" + t.Route, Status: status(t.Status),
		StartUnixMicros: t.StartedAt.UnixMicro(), EndUnixMicros: t.StartedAt.Add(t.Duration).UnixMicro(),
		Error: devError(t.ErrorCode, t.ErrorKind),
	}
	for _, s := range t.Steps {
		trace.Steps = append(trace.Steps, &pluxv1.ActionStepTrace{
			StepId: s.ID, Action: s.Action, Status: status(s.Status),
			StartUnixMicros: t.StartedAt.Add(s.Start).UnixMicro(), DurationMicros: s.Duration.Microseconds(),
			Error: devError(s.ErrorCode, s.ErrorKind),
		})
	}
	r.debug(&pluxv1.DevEvent{Payload: &pluxv1.DevEvent_ActionTrace{ActionTrace: trace}})
}

// ControlApplied records that kill switches and flags were applied, as a
// device does (CHN-024).
func (r *Recorder) ControlApplied(version int64, outcome string) {
	if r.count(textmeter.Counts{}) {
		r.record(eventControlApplied, necessary, "", "", map[string]any{"version": version, "outcome": outcome})
	}
}

// longNumber is a run of digits that could be a phone or account number.
var longNumber = regexp.MustCompile(`\+?[0-9]{7,}`)

// Emit takes an event of the runtime, as textrt.Host.Emit gives it: already
// without sensitive values. The start of a session is metered, and an error is
// shown in the dev tools by its code; its text could quote a value.
func (r *Recorder) Emit(_ context.Context, ev textrt.Event) {
	var metered textmeter.Counts
	if ev.Name == eventSessionStart {
		metered.Sessions = 1
	}
	if !r.count(metered) {
		return
	}
	category := usage
	switch ev.Name {
	case eventSessionStart, eventError, eventFatalError, eventControlApplied:
		category = necessary
	case "experiment_exposure", "flag_evaluated":
		category = experiments
	}
	fields := map[string]any{}
	for k, v := range maps.All(ev.Attributes) {
		fields[k] = longNumber.ReplaceAllString(v, textrt.Redacted)
	}
	r.record(ev.Name, category, ev.Plugin, ev.Page, fields)
	switch ev.Name {
	case eventSessionStart:
		r.log("session started", "")
	case eventError, eventFatalError:
		r.debug(&pluxv1.DevEvent{Payload: &pluxv1.DevEvent_Error{Error: &pluxv1.ErrorEvent{
			Error: devError(ev.Attributes["code"], ""), NodePath: ev.Plugin + ":" + ev.Page, Fatal: ev.Name == eventFatalError,
		}}})
	}
}

func status(s textrt.TraceStatus) pluxv1.DevRunStatus {
	switch s {
	case textrt.TraceOK:
		return pluxv1.DevRunStatus_DEV_RUN_STATUS_SUCCEEDED
	case textrt.TraceFailed:
		return pluxv1.DevRunStatus_DEV_RUN_STATUS_FAILED
	case textrt.TraceCancelled:
		return pluxv1.DevRunStatus_DEV_RUN_STATUS_CANCELLED
	case textrt.TraceWaiting:
		return pluxv1.DevRunStatus_DEV_RUN_STATUS_RUNNING
	}
	return pluxv1.DevRunStatus_DEV_RUN_STATUS_UNSPECIFIED
}

func devError(code, kind string) *pluxv1.DevError {
	if code == "" && kind == "" {
		return nil
	}
	return &pluxv1.DevError{Code: code, Reason: kind}
}
