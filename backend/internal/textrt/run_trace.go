// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"slices"
	"strconv"
	"time"

	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Redacted stands in a trace for a value that is not recorded.
const Redacted = "[redacted]"

// TraceStatus says how a run or a step ended.
type TraceStatus string

// The statuses of a trace.
const (
	TraceOK        TraceStatus = "ok"
	TraceFailed    TraceStatus = "failed"
	TraceCancelled TraceStatus = "cancelled"
	// TraceWaiting is a run that waits for the person: the rest of it is
	// another record with the same RunID.
	TraceWaiting TraceStatus = "waiting"
)

// Tracer takes the traces of runs. It must not keep the session waiting.
type Tracer func(RunTrace)

// RunTrace is the record of a run (ACT-030), with the fields a device
// records.
type RunTrace struct {
	RunID   string
	GraphID string
	// Trigger is what started the run: event, guard, lifecycle, watch, data,
	// error or validator.
	Trigger string
	// Route is the page that owns the run and Plugin its plugin; both are
	// empty for the app's runs.
	Route, Plugin string
	StartedAt     time.Time
	// Duration leaves out the time the person took.
	Duration time.Duration
	Status   TraceStatus
	// Steps are those since the last record of the run, at most
	// `action.traceSteps` in all; StepsExecuted counts every step.
	Steps         []StepTrace
	StepsExecuted int64
	FailingStep   string
	ErrorKind     string
	ErrorCode     string
}

// StepTrace is the record of a step.
type StepTrace struct {
	ID, Action string
	// Start is the time from the start of the run.
	Start, Duration time.Duration
	Status          TraceStatus
	Attempts        int
	// Inputs and Output hold Redacted where the value is not recorded.
	Inputs    map[string]pxl.Value
	Output    pxl.Value
	ErrorKind string
	ErrorCode string
	// Note says what the channel did differently from a device.
	Note string
}

// traceStep records a step that has ended. A sensitive input is redacted
// (ACT-031), and with one so is the output.
func (r *graphRunner) traceStep(x *run, f *frame, st *stepModel, res actionResult, e *runFailure, note string) {
	if r.o.tracer == nil || x.traced >= r.session.rel.limits.Get(limits.ActionTraceSteps) {
		return
	}
	x.traced++
	t := StepTrace{
		ID: st.id, Action: strconv.FormatUint(uint64(st.action), 10), Start: f.exec.started,
		Duration: x.clock(r.session.host.Now()) - f.exec.started, Status: TraceOK, Attempts: f.exec.attempts, Output: Redacted, Note: note,
	}
	if a, ok := actionsByID()[st.action]; ok {
		t.Action = a.Name
	}
	values := r.o.values && !x.secret
	t.Inputs = make(map[string]pxl.Value, len(f.exec.input))
	for name, v := range f.exec.input {
		if !values || f.exec.sensitive[name] || st.redacts(name) {
			v = Redacted
		}
		t.Inputs[name] = v
	}
	if values && !res.sensitive && len(f.exec.sensitive) == 0 && len(st.redact) == 0 {
		t.Output = res.output
	}
	if e != nil {
		t.Status, t.ErrorKind, t.ErrorCode = TraceFailed, kindName(e.kind), e.code.String()
		t.Output = nil
	}
	x.trace = append(x.trace, t)
}

// traceRun gives the record of a run that ended or waits.
func (r *graphRunner) traceRun(x *run, end pathEnd, status TraceStatus) {
	if r.o.tracer == nil {
		return
	}
	t := RunTrace{
		RunID: r.count.id + "-" + strconv.FormatInt(x.number, 10), GraphID: x.graph().id, Trigger: x.trigger,
		StartedAt: x.started, Duration: x.clock(r.session.host.Now()), Status: status, Steps: slices.Clip(x.trace),
		StepsExecuted: x.executed, FailingStep: end.step,
	}
	x.trace = nil
	if p := r.pluginOf(x); p != nil {
		t.Plugin = p.key
	}
	if x.page != nil {
		t.Route = x.page.model.route
	}
	if end.err != nil {
		t.ErrorKind, t.ErrorCode = kindName(end.err.kind), end.err.code.String()
	}
	r.o.tracer(t)
}
