// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"reflect"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Verifies: ACT-030, ACT-031.
func TestARunIsTraced_ACT_030(t *testing.T) {
	t.Parallel()
	g := graphs{buttons: map[string]string{
		"go": steps(step("a", "kvGet", `{"key": "x"}`, `"next": "b"`), step("b", "kvGet", `{"key": {"$expr": "app.token"}}`, `"next": "c"`),
			step("c", "kvGet", `{"key": "x"}`, `"next": "d"`), step("d", "biometricAuth", `{"reason": "?"}`, `"next": "e"`),
			step("e", "stop", `{"error": "no"}`)),
	}}
	st := newStage(t, g)
	st.traces = nil
	st.script["x"] = func(context.Context, *actionCall) (actionResult, error) {
		st.host.now = st.host.now.Add(20 * time.Millisecond)
		return actionResult{output: "out"}, nil
	}
	// The compiler lists the inputs whose schema says that they are sensitive.
	handlerOf(t, st.s.top().model.nodes, "go").graph.steps[2].redact = []uint32{1}
	start := st.host.now
	st.press("go")
	st.host.now = st.host.now.Add(time.Hour)
	st.r.answer(t.Context(), answer{choice: 1})
	if len(st.traces) != 2 {
		t.Fatalf("%d records", len(st.traces))
	}
	first, last := st.traces[0], st.traces[1]
	key := func(v pxl.Value) map[string]pxl.Value { return map[string]pxl.Value{"key": v} }
	ms := time.Millisecond
	want := []StepTrace{
		{ID: "a", Action: "kvGet", Duration: 20 * ms, Status: TraceOK, Attempts: 1, Inputs: key("x"), Output: "out"},
		{ID: "b", Action: "kvGet", Start: 20 * ms, Status: TraceOK, Attempts: 1, Inputs: key(Redacted), Output: Redacted},
		{ID: "c", Action: "kvGet", Start: 20 * ms, Duration: 20 * ms, Status: TraceOK, Attempts: 1, Inputs: key(Redacted), Output: Redacted},
	}
	if !reflect.DeepEqual(first.Steps, want) {
		t.Errorf("the steps are\n%+v, want\n%+v", first.Steps, want)
	}
	if first.Status != TraceWaiting || first.RunID != last.RunID || first.Trigger != triggerEvent || first.Route != "home" || first.Plugin != "notes" || !first.StartedAt.Equal(start) {
		t.Errorf("the first record is %+v", first)
	}
	if last.Status != TraceFailed || last.StepsExecuted != 5 || last.FailingStep != "e" || last.ErrorKind != "custom" ||
		last.ErrorCode != plxerr.ActionCustomError.String() || last.Duration != 40*ms || len(last.Steps) != 2 {
		t.Errorf("the last record is %+v", last)
	}
	if s := last.Steps[1]; s.Status != TraceFailed || s.ErrorCode != plxerr.ActionCustomError.String() || s.Output != nil {
		t.Errorf("the failed step is %+v", s)
	}
}

// Verifies: ACT-030, ACT-031, LIM-001.
func TestTracesAreBounded_ACT_031(t *testing.T) {
	t.Parallel()
	g := graphs{buttons: map[string]string{
		"go": steps(step("a", "forEach", `{"items": [1, 2, 3]}`, `"branches": {"body": "b"}`), step("b", "kvGet", `{"key": "x"}`)),
	}}
	st := newStage(t, g, withLimits(t, map[limits.Key]int64{limits.ActionTraceSteps: 2}), func(_ *Options, o *runnerOptions) { o.values = false })
	st.traces = nil
	st.press("go")
	last := st.traces[0]
	if len(last.Steps) != 2 || last.StepsExecuted != 4 {
		t.Errorf("%d steps of %d", len(last.Steps), last.StepsExecuted)
	}
	if s := last.Steps[0]; s.Inputs["key"] != Redacted || s.Output != Redacted {
		t.Errorf("a trace without values holds %+v", s)
	}
	// A run that a sensitive value started has none either.
	st.r.o.values = true
	st.pressWith("go", "s3cret", true)
	if s := st.traces[1].Steps[0]; s.Inputs["key"] != Redacted {
		t.Errorf("the trace holds %+v", s)
	}
}
