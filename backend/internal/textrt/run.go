// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// runnerOptions are what a runner takes from outside, so that a test can
// give exact values.
type runnerOptions struct {
	// id tells the session from every other one: the keys that make a
	// repeated call recognisable begin with it (CHN-014). The host makes one
	// when it is empty.
	id string
	// random gives the jitter of a retry, in [0, 1).
	random func() float64
	// sleep waits, and ends early with an error when ctx ends.
	sleep func(ctx context.Context, d time.Duration) error
	// tracer takes the trace of every run; nil records none. values keeps
	// the inputs and outputs that are not sensitive in it: without it every
	// value is redacted, as in a release build of the runtime (SCH-012).
	tracer Tracer
	values bool
}

// runMode says what the graphs of a runner may do.
type runMode uint8

const (
	modeSession runMode = iota
	// modeGuard decides about a route: it changes nothing and reaches
	// nothing outside.
	modeGuard
	// modeCheck validates a field: it does not navigate and cannot wait.
	modeCheck
)

// graphRunner runs action graphs as the device's engine does (ACT-001 to
// ACT-007, CHN-009). It has no goroutines: a run is a stack of frames that
// can be written down between any two steps, and the runs are a stack too.
// The one on top goes on until it ends or waits for the person; one that is
// started by a step of another, as a trigger is, runs before the other's
// next step.
type graphRunner struct {
	session *Session
	o       runnerOptions
	mode    runMode
	count   *counters
	stack   []*run
	// loaded names the scopes whose data sources were asked for: "app" and
	// the IDs of plugins.
	loaded map[string]bool
	// throttled is when a throttled handler may run again, in milliseconds.
	throttled map[string]int64
	// last is how the last run ended, for the one graph of a guard or a
	// validator.
	last pathEnd
}

// counters are shared with the runners of guards and validators.
type counters struct {
	id string
	// runs numbers the runs of the session, and steps counts the steps since
	// the person's last reply.
	runs, steps int64
}

var _ runner = (*graphRunner)(nil)

// newRunner makes the runner of a session. A session that comes from a
// snapshot goes on with resume.
func newRunner(s *Session, o runnerOptions) *graphRunner {
	if o.id == "" {
		o.id = s.host.NewID()
	}
	if o.random == nil {
		o.random = func() float64 { return 1 }
	}
	if o.sleep == nil {
		o.sleep = sleep
	}
	return &graphRunner{
		session: s, o: o, count: &counters{id: o.id}, loaded: map[string]bool{}, throttled: map[string]int64{},
	}
}

// sleep waits on the real clock.
func sleep(ctx context.Context, d time.Duration) error {
	t := time.NewTimer(d)
	defer t.Stop()
	select {
	case <-t.C:
		return nil
	case <-ctx.Done():
		return fmt.Errorf("textrt: the wait ended early: %w", ctx.Err())
	}
}

// pending is a handler that is about to run.
type pending struct {
	handler *handlerModel
	env     evalEnv
	page    *pageInstance
	event   pxl.Value
	// sensitive says that the event is, or was computed from, a sensitive
	// value.
	sensitive bool
	trigger   string
	handles   *handledFailure
}

// runKey tells the runs of one handler at one place: the policies of
// ACT-003 are between those.
type runKey struct {
	graph     *graphModel
	page      *pageInstance
	component *scopeState
}

func (p pending) key() runKey { return runKey{p.handler.graph, p.page, p.env.component} }

// open goes to a page (CHN-008).
func (r *graphRunner) open(ctx context.Context, p *pageModel, params pxl.Map, sensitive map[string]bool) error {
	if r.asked() != nil {
		return plxerr.New(plxerr.NavigationRefused, "a question waits for its answer")
	}
	r.begin()
	_, err := r.goTo(ctx, destination{page: p, params: params, sensitive: sensitive})
	r.drive(ctx)
	return err
}

// fire runs the graph of a handler. What changed since the last run, such as
// a value the person typed, has its triggers run first; without a handler
// that is all it does.
func (r *graphRunner) fire(ctx context.Context, h *handlerModel, env evalEnv, event pxl.Value, sensitive bool) {
	if r.asked() != nil {
		return
	}
	r.begin()
	r.now([]pending{{handler: h, env: env, page: r.pageOf(env.page), event: event, sensitive: sensitive, trigger: triggerEvent}})
	r.drive(ctx)
}

// asked is the question of the run on top.
func (r *graphRunner) asked() *question {
	if len(r.stack) == 0 {
		return nil
	}
	return r.stack[len(r.stack)-1].question
}

// answer gives the reply to the question and goes on.
func (r *graphRunner) answer(ctx context.Context, a answer) {
	if r.asked() == nil {
		return
	}
	x := r.stack[len(r.stack)-1]
	q := *x.question
	x.question = nil
	r.begin()
	f := x.top()
	res, at, err := r.reply(ctx, x, f, q, a)
	r.took(ctx, x, f, res, at, err)
	r.drive(ctx)
}

func (r *graphRunner) reply(ctx context.Context, x *run, f *frame, q question, a answer) (actionResult, *stepScope, error) {
	st := f.current().onChannel()
	action, h, err := r.handler(st)
	if err != nil {
		return actionResult{}, nil, err
	}
	if h.answered == nil {
		return actionResult{}, nil, fail(plxerr.ActionValueInvalid, "action %s asks nothing", action.Name)
	}
	call := r.callOf(x, f, st, action)
	return r.bounded(ctx, x, st, func(ctx context.Context) (actionResult, error) { return h.answered(ctx, call, q, a) })
}

// begin starts the work of one reply.
func (r *graphRunner) begin() {
	r.count.steps = 0
	now := r.session.host.Now()
	for _, x := range r.stack {
		if !x.waits() {
			x.resumed = now
		}
	}
}

// drive runs until every run has ended or the one on top waits. A run that
// is under it and whose page is gone ends too, even a detached one: nothing
// brings the person back to it (ACT-004).
func (r *graphRunner) drive(ctx context.Context) {
	r.now(r.collect())
	for {
		for r.advance(ctx) {
		}
		gone := slices.IndexFunc(r.stack, func(x *run) bool { return !r.present(x.page) })
		if gone < 0 {
			break
		}
		r.cancel(r.stack[gone])
	}
	now := r.session.host.Now()
	for _, x := range r.stack {
		x.stop(now)
	}
}

// advance does one step of the run on top; false when there is nothing to do
// before the person replies.
func (r *graphRunner) advance(ctx context.Context) bool {
	if len(r.stack) == 0 {
		return false
	}
	top := r.stack[len(r.stack)-1]
	switch {
	case top.waits():
		return false
	case errors.Is(ctx.Err(), context.Canceled):
		r.cancel(top) // The session has ended (CHN-011).
	case top.wait != nil:
		w := top.wait
		top.wait = nil
		if top.resumed.IsZero() {
			top.resumed = r.session.host.Now()
		}
		r.complete(ctx, top, top.top(), actionResult{output: w.value, sensitive: w.sensitive}, nil)
	default:
		r.move(ctx, top)
	}
	if r.mode == modeSession {
		r.now(r.collect())
	}
	return true
}

// now puts handlers on top of the stack, the first one uppermost, and says
// how many run.
func (r *graphRunner) now(list []pending) int {
	fresh, queued := r.prepare(list)
	r.stack = append(r.stack, fresh...)
	return len(fresh) + queued
}

// later puts handlers under every run that is in progress, but above those
// that wait: the lifecycle events of pages come after the steps that follow
// the navigation, as on a device, where a page is built in the next frame.
func (r *graphRunner) later(list []pending) {
	fresh, _ := r.prepare(list)
	at := len(r.stack)
	for at > 0 && !r.stack[at-1].waits() {
		at--
	}
	r.stack = slices.Insert(r.stack, at, fresh...)
}

// prepare gives the runs of handlers in the order of the stack, the first
// one last, and how many joined the queue of a run in progress.
func (r *graphRunner) prepare(list []pending) (fresh []*run, queued int) {
	for _, p := range list {
		if p.handler == nil || p.handler.graph == nil {
			continue
		}
		if r.session.graphOff(p.handler.graph) {
			r.switchedOff(p)
			continue
		}
		place, ok := r.policy(p, len(fresh))
		if !ok {
			continue
		}
		x := r.newRun(p)
		if place < 0 {
			fresh = append(fresh, x)
			continue
		}
		r.stack = slices.Insert(r.stack, place, x)
		queued++
	}
	slices.Reverse(fresh)
	return fresh, queued
}

// policy applies the concurrency policy of a handler (ACT-003). Only one
// input is handled at a time, so it matters for a handler that is fired by
// its own run, or while its run waits. The place is where a queued run goes,
// -1 for the top.
func (r *graphRunner) policy(p pending, more int) (int, bool) {
	limit := int(r.session.rel.limits.Get(limits.ActionQueueLength))
	if len(r.stack)+more >= limit {
		r.session.report(plxerr.New(plxerr.ActionQueueFull, "%s of graph %s is dropped: %d runs wait already", p.trigger, p.handler.graph.id, limit))
		return -1, false
	}
	running := slices.IndexFunc(r.stack, func(x *run) bool { return x.key() == p.key() })
	switch p.handler.concurrency {
	case fbs.ConcurrencyDrop:
		return -1, running < 0
	case fbs.ConcurrencyRestart, fbs.ConcurrencyDebounce:
		for running >= 0 {
			r.cancel(r.stack[running])
			running = slices.IndexFunc(r.stack, func(x *run) bool { return x.key() == p.key() })
		}
		return -1, true
	case fbs.ConcurrencyQueue:
		return running, true
	case fbs.ConcurrencyThrottle:
		now, key := r.session.host.Now(), r.throttleKey(p)
		if now.UnixMilli() < r.throttled[key] {
			return -1, false
		}
		r.throttled[key] = now.Add(p.handler.interval).UnixMilli()
		return -1, true
	default:
		return -1, true
	}
}

func (r *graphRunner) throttleKey(p pending) string {
	where, _ := r.scopeName(innermost(p.env))
	return p.handler.graph.id + "@" + where
}

func (r *graphRunner) newRun(p pending) *run {
	r.count.runs++
	x := &run{
		number: r.count.runs, trigger: p.trigger, page: p.page, env: p.env, detached: p.handler.detached,
		secret: p.sensitive, handles: p.handles, started: r.session.host.Now(),
	}
	x.resumed = x.started
	if err := x.openVariables(p.handler.graph, nil); err != nil {
		r.session.report(err)
	}
	x.frames = []*frame{graphFrame(p.handler.graph, x.env, p.event, p.sensitive)}
	return x
}

// alone runs one graph to its end apart from the others: a guard or a
// validator, which cannot wait.
func (r *graphRunner) alone(ctx context.Context, mode runMode, p pending) pathEnd {
	if r.session.graphOff(p.handler.graph) {
		r.switchedOff(p)
		return pathEnd{kind: endFailed, err: graphOffFailure(p.handler.graph)}
	}
	in := &graphRunner{session: r.session, o: r.o, mode: mode, count: r.count, loaded: r.loaded, throttled: r.throttled}
	in.stack = []*run{in.newRun(p)}
	for in.advance(ctx) {
	}
	return in.last
}

// pageOf finds the open page a scope belongs to.
func (r *graphRunner) pageOf(s *scopeState) *pageInstance {
	for _, p := range r.session.pages {
		if s != nil && p.state == s {
			return p
		}
	}
	return nil
}

// present says whether a page is still open; a run of the app or a plugin
// has none.
func (r *graphRunner) present(p *pageInstance) bool {
	return p == nil || slices.Contains(r.session.pages, p)
}
