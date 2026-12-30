// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"math"
	"slices"
	"strconv"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
)

// run is one run of a graph.
type run struct {
	number  int64
	trigger string
	// page is the page the run belongs to and ends with, unless it is
	// detached (ACT-004); nil for one of the app or a plugin.
	page     *pageInstance
	detached bool
	// secret says that the run was started by a sensitive event: its trace
	// has no values.
	secret bool
	// env is what the graph sees, the run's variables included.
	env    evalEnv
	vars   *scopeState
	frames []*frame
	// undo is what is written back when the run fails, and forms those it
	// has submitted (ACT-007, STA-020).
	undo  []change
	forms []formRef
	// question or wait is what the run waits for.
	question *question
	wait     *pageWait
	handles  *handledFailure
	// executed counts the steps; elapsed is the time the run took before
	// resumed, which is zero while it waits: a person's time is not counted.
	executed         int64
	elapsed          time.Duration
	started, resumed time.Time
	trace            []StepTrace
	traced           int64
}

// pageWait waits until a page that a step has opened is closed.
type pageWait struct {
	// page is nil when the runtime's own page was opened instead.
	page *pageInstance
	over bool
	// value is what the page returned.
	value     pxl.Value
	sensitive bool
}

// change is a value of a state entry before it was changed.
type change struct {
	scope     *scopeState
	path      string
	value     pxl.Value
	sensitive bool
}

// formRef is a form of an open page or component.
type formRef struct {
	scope *scopeState
	form  *formModel
}

// frameKind says what a frame is a part of.
type frameKind string

const (
	frameGraph frameKind = "graph"
	frameFlow  frameKind = "flow"
	frameItem  frameKind = "item"
	frameLane  frameKind = "lane"
)

// frame is a path of steps: a graph's own, that of a flow it calls, the body
// of a forEach for one item or a lane of a parallel.
type frame struct {
	kind  frameKind
	graph *graphModel
	// env has the roots that do not change along the path; event and steps
	// come on top of it.
	env       evalEnv
	event     pxl.Value
	sensitive bool
	// params are those of a flow; item and index those of a loop's body.
	params, item             pxl.Value
	paramsSecret, itemSecret bool
	index                    int64
	records                  *stepRecords
	// step is the step that runs or is next, -1 at the end of the path.
	step int
	exec *execution
}

// execution is the step a frame is at, from its first attempt to its end.
type execution struct {
	attempts int
	// again says that the last attempt failed and another one follows.
	again   bool
	key     string
	started time.Duration
	// input and sensitive are what the handler was given; a question goes on
	// with the same.
	input     pxl.Map
	sensitive map[string]bool
	undo      []change
	applied   bool
	body      *stepBody
}

// stepBody is what a step that runs other steps has still to do.
type stepBody struct {
	start     int
	items     pxl.List
	index     int64
	sensitive bool
	lanes     []int
	flow      *frame
}

// stepRecords are the outputs and errors of a graph's steps, the root
// `steps`. The body of a loop and a lane share those of their graph.
type stepRecords struct {
	values    pxl.Map
	sensitive map[string]bool
}

func newRecords(g *graphModel) *stepRecords {
	none := pxl.Map{"output": nil, "error": nil}
	out := &stepRecords{values: make(pxl.Map, len(g.steps)), sensitive: map[string]bool{}}
	for _, s := range g.steps {
		out.values[s.id] = none
	}
	return out
}

func (s *stepRecords) set(id string, output pxl.Value, sensitive bool, e *runFailure) {
	record := pxl.Map{"output": output, "error": nil}
	if e != nil {
		record["error"] = e.value()
	}
	s.values[id] = record
	if sensitive {
		s.sensitive[id] = true
	} else {
		delete(s.sensitive, id)
	}
}

func graphFrame(g *graphModel, env evalEnv, event pxl.Value, sensitive bool) *frame {
	f := &frame{kind: frameGraph, graph: g, env: env, event: event, sensitive: sensitive, records: newRecords(g)}
	if len(g.steps) == 0 {
		f.step = -1
	}
	return f
}

func flowFrame(g *graphModel, env evalEnv, params pxl.Value, secret bool) *frame {
	f := graphFrame(g, env.withSensitive("params", params, whole(secret)), nil, false)
	f.kind, f.params, f.paramsSecret = frameFlow, params, secret
	return f
}

// inner is a path inside f's graph.
func (f *frame) inner(kind frameKind, start int) *frame {
	return &frame{kind: kind, graph: f.graph, env: f.env, event: f.event, sensitive: f.sensitive, records: f.records, step: start}
}

func (f *frame) itemFrame(start int, item pxl.Value, index int64, secret bool) *frame {
	out := f.inner(frameItem, start)
	out.item, out.index, out.itemSecret = item, index, secret
	out.env = f.env.withSensitive("item", item, whole(secret)).with("index", index)
	return out
}

// whole marks all of a value as sensitive.
func whole(sensitive bool) map[string]bool {
	if !sensitive {
		return nil
	}
	return map[string]bool{"": true}
}

func (f *frame) current() *stepModel { return f.graph.steps[f.step] }

// roots is what the inputs of the current step see.
func (f *frame) roots() evalEnv {
	return f.env.withSensitive("event", f.event, whole(f.sensitive)).withSensitive("steps", f.records.values, f.records.sensitive)
}

func (x *run) top() *frame { return x.frames[len(x.frames)-1] }

func (x *run) graph() *graphModel { return x.frames[0].graph }

func (x *run) key() runKey { return runKey{x.graph(), x.page, x.env.component} }

func (x *run) waits() bool { return x.question != nil || (x.wait != nil && !x.wait.over) }

func (x *run) clock(now time.Time) time.Duration {
	if x.resumed.IsZero() {
		return x.elapsed
	}
	return x.elapsed + now.Sub(x.resumed)
}

func (x *run) stop(now time.Time) { x.elapsed, x.resumed = x.clock(now), time.Time{} }

// openVariables starts the run's own scope (STA-001). As on a device only
// the graph that was started has one; a flow has none of its own.
func (x *run) openVariables(g *graphModel, saved *savedScope) error {
	x.env.run = nil
	if len(g.state) == 0 {
		return nil
	}
	vars, err := openScope(scopeRun, scopeDecl{state: g.state}, x.env, saved)
	x.vars, x.env.run = vars, vars
	return err
}

// branch finds a named successor, -1 for none.
func (s *stepModel) branch(name string) int {
	for _, b := range s.branches {
		if b.name == name {
			return b.step
		}
	}
	return -1
}

// onChannel is the step as the channel runs it, nil when it is passed over
// (CHN-006). It keeps the step's edges, retries and time.
func (s *stepModel) onChannel() *stepModel {
	switch {
	case s.channel == nil:
		return s
	case s.channel.hide:
		return nil
	case s.channel.action == 0:
		return s
	}
	out := *s
	out.action, out.input, out.redact = s.channel.action, s.channel.input, s.channel.redact
	return &out
}

// actionsByID finds an action by its permanent ID. The registry never
// changes, so it is indexed once.
var actionsByID = sync.OnceValue(func() map[uint32]*registry.Action {
	all := registry.Actions()
	out := make(map[uint32]*registry.Action, len(all))
	for i := range all {
		out[all[i].ID] = &all[i]
	}
	return out
})

// stepScope is what the handlers of this package know about the step they
// run for, besides the call.
type stepScope struct {
	runner *graphRunner
	run    *run
	// opened is set by a step that waits for the page it has opened.
	opened *pageWait
	// fired are the handlers the step has started; they run after it.
	fired []pending
	// note says in the trace what the channel did differently.
	note string
}

type stepScopeKey struct{}

// stepOf gives the scope of the step a handler runs for.
func stepOf(ctx context.Context) (*stepScope, error) {
	at, ok := ctx.Value(stepScopeKey{}).(*stepScope)
	if !ok {
		return nil, fail(plxerr.ActionsNotAvailable, "the action runs in a graph only")
	}
	return at, nil
}

// pathEnd is how a path of steps ended.
type pathEnd struct {
	kind endKind
	// value is the result of `stop`.
	value     pxl.Value
	sensitive bool
	err       *runFailure
	step      string
	// fatal is a bound: it ends the run whatever onError says (ACT-005).
	fatal bool
}

type endKind uint8

const (
	endDone endKind = iota
	endStopped
	endFailed
	endCancelled
)

// move runs the step a run is at, or leaves a path that is at its end.
func (r *graphRunner) move(ctx context.Context, x *run) {
	f := x.top()
	if f.step < 0 {
		r.leave(ctx, x, pathEnd{})
		return
	}
	if !x.detached && !r.present(x.page) {
		// The run has closed its own page: nothing after that step runs, and a
		// run that has no more steps has ended well (ACT-004).
		r.cancel(x)
		return
	}
	step := f.current()
	if err := r.bound(x); err != nil {
		if f.exec != nil {
			revert(f.exec.undo)
			f.exec = nil
		}
		r.leave(ctx, x, pathEnd{kind: endFailed, err: err, step: step.id, fatal: true})
		return
	}
	if f.exec == nil {
		f.exec = &execution{attempts: 1, key: r.stepKey(x, step), started: x.clock(r.session.host.Now())}
	}
	f.exec.again = false
	st := step.onChannel()
	if st == nil {
		r.traceStep(x, f, step, actionResult{}, nil, "the step is hidden on the channel")
		f.exec = nil
		f.step = step.after("")
		return
	}
	res, at, err := r.attempt(ctx, x, f, st)
	r.took(ctx, x, f, res, at, err)
	if at != nil {
		r.now(at.fired)
	}
}

// bound counts a step against the bounds of the run (ACT-005) and of the
// reply (`ussd.stepsPerKeypress`).
func (r *graphRunner) bound(x *run) *runFailure {
	set := r.session.rel.limits
	perRun, perReply := set.Get(limits.ActionStepsPerRun), set.Get(limits.UssdStepsPerKeypress)
	switch {
	case x.executed >= perRun:
		return fail(plxerr.ActionStepLimitExceeded, "the run executed more than %d steps", perRun)
	case r.count.steps >= perReply:
		return fail(plxerr.ActionStepLimitExceeded, "one reply executed more than %d steps", perReply)
	case x.clock(r.session.host.Now()) >= duration(set.Get(limits.ActionRunTimeout)):
		return fail(plxerr.ActionTimeout, "the run took longer than %d ms", set.Get(limits.ActionRunTimeout))
	}
	x.executed++
	r.count.steps++
	return nil
}

func duration(ms int64) time.Duration { return time.Duration(ms) * time.Millisecond }

// stepKey names one execution of a step: the same after a restart from the
// same snapshot, and another one for every other step (CHN-014).
func (r *graphRunner) stepKey(x *run, step *stepModel) string {
	b := make([]byte, 0, len(r.count.id)+len(step.id)+2*20+3)
	b = append(append(b, r.count.id...), 0)
	b = append(strconv.AppendInt(b, x.number, 10), 0)
	b = append(strconv.AppendInt(b, x.executed, 10), 0)
	sum := sha256.Sum256(append(b, step.id...))
	return hex.EncodeToString(sum[:16])
}

// handler finds what runs an action on the channel. A blocked action is
// refused; a silent one has no handler, for it succeeds without doing
// anything (CHN-004).
func (r *graphRunner) handler(st *stepModel) (*registry.Action, actionHandler, error) {
	action, ok := actionsByID()[st.action]
	if !ok {
		return &registry.Action{Name: strconv.FormatUint(uint64(st.action), 10)}, actionHandler{},
			fail(plxerr.ActionsNotAvailable, "this runtime does not know action %d", st.action)
	}
	switch action.On(registry.ChannelUSSD).Class {
	case registry.ClassBlocked:
		return action, actionHandler{}, fail(plxerr.ChannelElementRefused, "action %s does not run on the channel", action.Name)
	case registry.ClassSilent:
		return action, actionHandler{}, nil
	}
	if err := r.mode.admits(action); err != nil {
		return action, actionHandler{}, err
	}
	h, ok := r.session.handlers[action.Name]
	if !ok || h.run == nil {
		return action, actionHandler{}, fail(plxerr.ActionsNotAvailable, "this runtime does not run action %s", action.Name)
	}
	return action, h, nil
}

// admits says whether a guard or a validator may use an action. A device
// gives a guard no state, no navigation and no data (ADR-0040), so that a
// guard that needs them fails, which refuses the page.
func (m runMode) admits(a *registry.Action) error {
	has := func(effects ...string) bool {
		return slices.ContainsFunc(effects, func(e string) bool { return slices.Contains(a.Effects, e) })
	}
	switch {
	case m == modeSession:
		return nil
	case has("navigation"):
		return fail(plxerr.NavigationRefused, "action %s cannot run in a guard or a validator", a.Name)
	case m == modeCheck:
		if a.Name == "validateForm" || a.Name == "submitForm" || a.Name == "logout" {
			return fail(plxerr.ActionsNotAvailable, "action %s cannot run in a validator", a.Name)
		}
		return nil
	case has("state"):
		return fail(plxerr.StateWriteRefused, "a guard has no state to write")
	case has("network", "storage", "security", "device", "telemetry"):
		return fail(plxerr.ActionsNotAvailable, "action %s cannot run in a guard", a.Name)
	case a.Name == actionCallFlow:
		return fail(plxerr.FlowNotFound, "a guard calls no flows")
	default:
		return nil
	}
}

// attempt runs the action of a step once.
func (r *graphRunner) attempt(ctx context.Context, x *run, f *frame, st *stepModel) (actionResult, *stepScope, error) {
	action, h, err := r.handler(st)
	if err != nil {
		return actionResult{}, nil, err
	}
	if h.run == nil {
		return actionResult{}, &stepScope{note: "the action is silent on the channel"}, nil
	}
	call := r.callOf(x, f, st, action)
	if err := f.exec.inputs(call, !f.graph.personalEvent || f.sensitive); err != nil {
		return actionResult{}, nil, err
	}
	if err := f.exec.optimistic(call); err != nil {
		return actionResult{}, nil, err
	}
	if begin, ok := structural[action.Name]; ok {
		body, err := begin(r, x, f, call)
		f.exec.body = body
		return actionResult{}, nil, err
	}
	return r.bounded(ctx, x, st, func(ctx context.Context) (actionResult, error) { return h.run(ctx, call) })
}

// callOf makes the call of a step. Its inputs are those of the execution,
// which are not there yet before the first attempt.
func (r *graphRunner) callOf(x *run, f *frame, st *stepModel, action *registry.Action) *actionCall {
	return &actionCall{
		session: r.session, action: action, step: st, env: f.roots(), plugin: r.owner(x, f.graph),
		input: f.exec.input, sensitive: f.exec.sensitive, key: f.exec.key,
		raw: func(name string) *valueModel {
			in, ok := action.Input(name)
			if !ok {
				return nil
			}
			return propOf(st.input, in.ID)
		},
	}
}

// owner is the plugin a graph acts as. A graph of a component that the app
// shares acts as the plugin whose page shows it.
func (r *graphRunner) owner(x *run, g *graphModel) *pluginModel {
	if p, ok := r.session.rel.plugin(g.owner.key); ok && g.owner.key != "" {
		return p
	}
	return r.pluginOf(x)
}

// inputs evaluates the inputs of a step. The condition of dbQuery is
// evaluated once per record by its handler (DB-006). strict says that what the
// compiler keeps out of records is sensitive as well. It is not where the
// reason may be a typed value that is no secret: only what reads a sensitive
// value at run time is then.
func (x *execution) inputs(c *actionCall, strict bool) error {
	c.input, c.sensitive = make(pxl.Map, len(c.step.input)), map[string]bool{}
	for i := range c.action.Inputs {
		in := &c.action.Inputs[i]
		v := propOf(c.step.input, in.ID)
		if v == nil {
			continue
		}
		if c.env.readsSensitive(v) || (strict && slices.Contains(c.step.redact, in.ID)) {
			c.sensitive[in.Name] = true
		}
		if c.action.Name == "dbQuery" && in.Name == "where" {
			continue
		}
		value, err := eval(v, c.env)
		if err != nil {
			return fail(plxerr.ActionValueInvalid, "input %s of step %s: %s", in.Name, c.step.id, failureOf(err).message)
		}
		c.input[in.Name] = value
	}
	x.input, x.sensitive = c.input, c.sensitive
	return nil
}

// optimistic applies the state changes a step declares, once for all its
// attempts, and remembers what they replace (ACT-007).
func (x *execution) optimistic(c *actionCall) error {
	changes, ok := c.input["optimistic"].(pxl.Map)
	if !ok || x.applied {
		return nil
	}
	for _, path := range sortedKeys(changes) {
		was, err := c.env.remember(path)
		if err == nil {
			x.undo = append(x.undo, was)
			err = c.env.write(path, changes[path], c.sensitive["optimistic"])
		}
		if err != nil {
			revert(x.undo)
			x.undo = nil
			return err
		}
	}
	x.applied = true
	return nil
}

// bounded runs a handler within the time of a step, its own bound and what
// is left of the run's (ACT-005).
func (r *graphRunner) bounded(ctx context.Context, x *run, st *stepModel, do func(context.Context) (actionResult, error)) (actionResult, *stepScope, error) {
	set := r.session.rel.limits
	limit := min(duration(set.Get(limits.ActionStepTimeout)), duration(set.Get(limits.ActionRunTimeout))-x.clock(r.session.host.Now()))
	if st.timeout > 0 {
		limit = min(limit, st.timeout)
	}
	at := &stepScope{runner: r, run: x}
	inner, cancel := context.WithTimeout(context.WithValue(ctx, stepScopeKey{}, at), limit)
	defer cancel()
	res, err := do(inner)
	if err == nil {
		return res, at, nil
	}
	if e := failureOf(err); e.kind == fbs.ErrorKindTimeout {
		return res, at, e
	}
	if errors.Is(inner.Err(), context.DeadlineExceeded) || errors.Is(err, context.DeadlineExceeded) {
		return res, at, fail(plxerr.ActionTimeout, "step %s took longer than %d ms", st.id, limit.Milliseconds())
	}
	return res, at, err
}

// took goes on after an attempt: with the steps the action runs, with a
// wait, or with the end of the step.
func (r *graphRunner) took(ctx context.Context, x *run, f *frame, res actionResult, at *stepScope, err error) {
	note := ""
	if at != nil {
		note = at.note
	}
	asks := err == nil && res.ask != nil
	opened := err == nil && at != nil && at.opened != nil
	switch {
	case err == nil && f.exec.body != nil:
		r.part(ctx, x, f)
	case asks && r.mode != modeSession:
		r.done(ctx, x, f, res, fail(plxerr.ActionsNotAvailable, "a guard or a validator cannot ask"), note)
	case (asks || opened) && !r.present(x.page):
		// The page the answer would be for is gone (ACT-004).
		r.cancel(x)
	case asks:
		x.question = res.ask
		r.park(x)
	case opened:
		x.wait = at.opened
		r.park(x)
	default:
		r.done(ctx, x, f, res, err, note)
	}
}

// park stops the clock of a run that waits, and gives what its trace has so
// far: the rest may run elsewhere.
func (r *graphRunner) park(x *run) {
	x.stop(r.session.host.Now())
	r.traceRun(x, pathEnd{}, TraceWaiting)
}

// complete ends the current step.
func (r *graphRunner) complete(ctx context.Context, x *run, f *frame, res actionResult, err error) {
	r.done(ctx, x, f, res, err, "")
}

// done records how the current step ended and finds the next one. A failed
// step is tried again by its policy first (ACT-006).
func (r *graphRunner) done(ctx context.Context, x *run, f *frame, res actionResult, err error, note string) {
	step := f.current()
	st := step.onChannel()
	if err == nil {
		r.traceStep(x, f, st, res, nil, note)
		f.exec = nil // What it changed ahead stays.
		if res.stop {
			r.leave(ctx, x, pathEnd{kind: endStopped, value: res.output, sensitive: res.sensitive})
			return
		}
		f.records.set(step.id, res.output, res.sensitive, nil)
		f.step = step.after(res.branch)
		return
	}
	e := failureOf(err)
	if step.retry.takes(e.kind, f.exec.attempts) && r.o.sleep(ctx, step.retry.wait(f.exec.attempts, r.o.random)) == nil {
		f.exec.attempts++
		f.exec.again, f.exec.body = true, nil
		return
	}
	r.traceStep(x, f, st, res, e, note)
	revert(f.exec.undo)
	f.exec = nil
	f.records.set(step.id, nil, false, e)
	if step.onError >= 0 {
		f.step = step.onError
		return
	}
	r.leave(ctx, x, pathEnd{kind: endFailed, err: e, step: step.id})
}

// after is the successor of a step that succeeded. A branch that leads
// nowhere ends the path, as on a device.
func (s *stepModel) after(branch string) int {
	switch {
	case branch != "":
		return s.branch(branch)
	case s.onSuccess >= 0:
		return s.onSuccess
	default:
		return s.next
	}
}

// takes says whether a failed attempt is followed by another one.
func (p *retryModel) takes(kind fbs.ErrorKind, attempts int) bool {
	if p == nil || attempts > int(p.count) || kind == fbs.ErrorKindCancelled {
		return false
	}
	if len(p.on) == 0 {
		return kind == fbs.ErrorKindNetwork || kind == fbs.ErrorKindTimeout
	}
	return slices.Contains(p.on, kind)
}

// wait is the time before the next attempt: it doubles each time up to the
// longest one, and jitter takes up to half of it away.
func (p *retryModel) wait(attempts int, random func() float64) time.Duration {
	const mostDoublings = 30
	ms := float64(p.backoff.Milliseconds()) * math.Pow(2, float64(min(attempts-1, mostDoublings)))
	if p.maxBackoff > 0 {
		ms = min(ms, float64(p.maxBackoff.Milliseconds()))
	}
	if p.jitter {
		ms = ms/2 + ms/2*random()
	}
	return time.Duration(math.Round(ms)) * time.Millisecond
}

// part runs the next item, lane or flow of a step, or ends the step.
func (r *graphRunner) part(ctx context.Context, x *run, f *frame) {
	b := f.exec.body
	switch {
	case b.flow != nil:
		x.frames = append(x.frames, b.flow)
		b.flow = nil
	case len(b.items) > 0:
		item, index := b.items[0], b.index
		b.items, b.index = b.items[1:], b.index+1
		x.frames = append(x.frames, f.itemFrame(b.start, item, index, b.sensitive))
	case len(b.lanes) > 0:
		start := b.lanes[0]
		b.lanes = b.lanes[1:]
		x.frames = append(x.frames, f.inner(frameLane, start))
	default:
		r.complete(ctx, x, f, actionResult{}, nil)
	}
}

// leave ends the path on top. A failure is that of the step it was a part
// of; `stop` ends the flow or the run, and a bound the run.
func (r *graphRunner) leave(ctx context.Context, x *run, end pathEnd) {
	for {
		inner := x.top()
		x.frames = x.frames[:len(x.frames)-1]
		if len(x.frames) == 0 {
			x.frames = []*frame{inner}
			r.finish(x, end)
			return
		}
		f := x.top()
		switch {
		case end.kind == endDone:
			r.part(ctx, x, f)
			return
		case end.kind == endStopped && inner.kind == frameFlow:
			r.complete(ctx, x, f, actionResult{output: end.value, sensitive: end.sensitive}, nil)
			return
		case end.kind == endFailed && !end.fatal:
			r.complete(ctx, x, f, actionResult{}, end.err)
			return
		}
		revert(f.exec.undo)
		f.exec = nil
	}
}

// cancel ends a run where it is; nothing after its current step runs.
func (r *graphRunner) cancel(x *run) {
	for _, f := range slices.Backward(x.frames) {
		if f.exec != nil {
			revert(f.exec.undo)
			f.exec = nil
		}
	}
	x.question, x.wait = nil, nil
	r.finish(x, pathEnd{kind: endCancelled})
}

// finish takes a run off the stack and settles what depends on its end.
func (r *graphRunner) finish(x *run, end pathEnd) {
	r.stack = slices.DeleteFunc(r.stack, func(o *run) bool { return o == x })
	status := TraceOK
	switch end.kind {
	case endFailed:
		status = TraceFailed
	case endCancelled:
		status = TraceCancelled
	default:
	}
	if status != TraceOK {
		revert(x.undo)
	}
	for _, ref := range x.forms {
		ref.ended(status == TraceOK)
	}
	if x.vars != nil {
		x.vars.close()
	}
	r.traceRun(x, end, status)
	r.last = end
	if end.err != nil {
		r.failed(x, x.graph(), end)
	}
}
