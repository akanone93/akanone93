// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan

import (
	"context"
	"fmt"
	"runtime"
	"strings"
	"sync/atomic"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// running is the work of one step. It has a goroutine of its own, because it
// may outlive the reply to the gateway; nothing else touches the Run.
type running struct {
	done chan outcome
	// stop cancels the run, and timeout ends with the time a run may take.
	stop    context.CancelFunc
	timeout <-chan struct{}
	// finishBySMS is the app's choice, once the run is open.
	finishBySMS atomic.Bool
}

// outcome is what a step came to.
type outcome struct {
	// next is the session after the step, nil when the step failed.
	next *record
	// screen is what the person would see, for a run that reports later.
	screen screen.Screen
	// interrupted is what to tell the person if the session ends here.
	interrupted string
	err         error
}

// panicError stands for a panic of the executor. It has the type of the
// value and the functions it came through, and nothing that was passed to
// them.
type panicError struct{ kind, frames string }

// Error says that the executor panicked.
func (p *panicError) Error() string { return "textchan: the executor panicked with a " + p.kind }

// start runs the step of a job. The run ends with its own time, not with the
// request or its budget (CHN-020).
func (e *Engine) start(base context.Context, j *job) *running {
	ctx, stop := context.WithTimeout(base, j.place.bounds.runTimeout)
	r := &running{done: make(chan outcome, 1), stop: stop, timeout: ctx.Done()}
	e.busy.goes(func() { r.done <- e.perform(ctx, j, r) })
	return r
}

// perform opens the run, applies the contact to it and draws the next text.
func (e *Engine) perform(ctx context.Context, j *job, r *running) (out outcome) {
	var run Run
	defer func() {
		if v := recover(); v != nil {
			out = outcome{err: &panicError{kind: fmt.Sprintf("%T", v), frames: callers()}}
		}
		out.interrupted = unfinished(run, j.interrupted())
		if out.next != nil && out.next.State == live {
			out.next.Interrupted = out.interrupted
		}
	}()
	next := j.next(e.now())
	run, err := e.open(ctx, j, next)
	if err != nil {
		return outcome{err: err}
	}
	r.finishBySMS.Store(run.Settings().FinishBySMS)
	moved := j.contact.Kind == Begin
	if !moved {
		s := shown(run, next)
		switch in := e.parse(s, next.Part, j.contact); {
		case in.Reply != nil:
			if err := run.Reply(ctx, *in.Reply); err != nil {
				return outcome{err: err}
			}
			moved, next.Part, next.Invalid = true, 0, false
		case in.Invalid:
			next.Invalid = true
		default:
			next.Part = in.Part
		}
	}
	out.screen = shown(run, next)
	if next.Text, err = e.render(out.screen, next.Part, j.contact.Budget); err != nil {
		return outcome{err: err}
	}
	next.Part = next.Text.Part
	next.Release = run.Release()
	next.Screens++
	if out.screen.Locale != "" {
		next.Locale = out.screen.Locale
	}
	switch {
	case next.Text.End:
		next.State, next.snapshot, next.Interrupted = ended, nil, ""
	case moved:
		if next.snapshot, err = run.Snapshot(); err != nil {
			return outcome{err: err}
		}
	}
	out.next = next
	return out
}

// parse reads the reply to a screen. A page of a secret is written and taken by
// the institution's own gateway, so only a key that leaves it arrives here
// besides a sealed secret.
func (e *Engine) parse(s screen.Screen, part int, c Contact) Input {
	switch {
	case c.Sealed != nil && s.Secret != nil:
		return Input{Reply: &screen.Reply{Kind: screen.ReplySecret, Sealed: c.Sealed}}
	case c.Sealed != nil:
		return Input{Part: part, Invalid: true}
	case s.Secret == nil:
		return e.channel.Parse(s, part, c.Budget, c.Sent)
	}
	in := e.channel.Parse(screen.Screen{Locale: s.Locale, CanBack: s.CanBack, CanHome: s.CanHome}, 0, c.Budget, c.Sent)
	if in.Reply == nil || in.Reply.Kind != screen.ReplyBack && in.Reply.Kind != screen.ReplyHome {
		return Input{Invalid: true}
	}
	return in
}

// render draws a part of a screen. The pages of a secret go out as they are.
func (e *Engine) render(s screen.Screen, part int, b Budget) (Text, error) {
	if s.Secret != nil {
		return Text{Body: strings.Join(s.Secret.Pages, "\n"), Secret: s.Secret}, nil
	}
	return e.channel.Render(s, part, b) //nolint:wrapcheck // the channel names itself
}

// open starts the run of a new session or resumes the one of an open one, on
// the release the session is pinned to (CHN-013).
func (e *Engine) open(ctx context.Context, j *job, next *record) (Run, error) {
	c := j.contact
	h, err := e.hosts.Host(ctx, Scope{
		Organization: c.Organization, App: c.App, Environment: c.Environment,
		Person: next.Person, Session: j.place.session, Step: next.Version,
	})
	if err != nil {
		return nil, fmt.Errorf("textchan: make the host of the step: %w", err)
	}
	if c.Kind == Begin {
		run, err := e.executor.Start(ctx, c.App, c.Environment, c.Start, h)
		if err != nil {
			return nil, fmt.Errorf("textchan: start the run: %w", err)
		}
		return run, nil
	}
	run, err := e.executor.Resume(ctx, c.App, c.Environment, next.snapshot, h)
	if err != nil {
		return nil, fmt.Errorf("textchan: resume the run: %w", err)
	}
	if got := run.Release(); got != next.Release {
		return nil, plxerr.New(plxerr.TextReleaseUnavailable, "the run resumed on release %d and is pinned to %d", got, next.Release)
	}
	return run, nil
}

// shown is the screen as the person has it: under the notice of a reply that
// was not understood, until one is.
func shown(run Run, r *record) screen.Screen {
	s := run.Screen()
	if r.Invalid {
		s.Error = Notice(NoticeInvalid, s.Locale)
	}
	return s
}

// unfinished asks the run what to tell the person if the session ends here.
// A run that did not open or that panics answers with what the step before
// left.
func unfinished(run Run, before string) (text string) {
	if run == nil {
		return before
	}
	defer func() {
		if recover() != nil {
			text = before
		}
	}()
	return run.Interrupted()
}

// callers names the functions a panic came through, without their arguments.
func callers() string {
	pcs := make([]uintptr, 24)
	// Skip runtime.Callers, callers, the deferred function and the runtime's
	// own frame of the panic.
	frames := runtime.CallersFrames(pcs[:runtime.Callers(4, pcs)])
	var at string
	for {
		f, more := frames.Next()
		at += fmt.Sprintf("%s:%d ", f.Function, f.Line)
		if !more {
			return at
		}
	}
}

// detach lets the run go on after its session has closed. The person was
// told that a message follows, so one is sent in every case.
func (e *Engine) detach(base context.Context, j *job, r *running, grace time.Duration) {
	e.metrics.detached.Inc()
	who, locale, before := j.place.recipient(j.contact.Person), j.locale(), j.interrupted()
	e.busy.goes(func() {
		defer e.metrics.detached.Dec()
		defer r.stop()
		var out outcome
		select {
		case out = <-r.done:
		case <-r.timeout:
			select {
			case out = <-r.done:
			case <-time.After(grace):
				out = outcome{err: context.DeadlineExceeded, interrupted: before}
			}
		}
		who.Screen = out.screen
		if out.err != nil {
			e.logFailure(base, "a detached run failed", who.App, out.err)
			text := out.interrupted
			if text == "" {
				text = Notice(NoticeError, locale)
			}
			who.Screen = message(text, locale)
		}
		e.send(base, who)
	})
}

// abandon waits for a run that was cancelled and has the person told what it
// left unfinished.
func (e *Engine) abandon(base context.Context, j *job, r *running) {
	p, person, locale := j.place, j.contact.Person, j.locale()
	e.busy.goes(func() {
		out := <-r.done
		e.tell(base, p, person, locale, out.interrupted)
	})
}

// tell sends the person what an interrupted flow left unfinished; there is
// nothing to send when text is empty (USSD-019).
func (e *Engine) tell(base context.Context, p place, person, locale, text string) {
	if text == "" {
		return
	}
	r := p.recipient(person)
	r.Screen = message(text, locale)
	e.busy.goes(func() { e.send(base, r) })
}

func (p place) recipient(person string) Result {
	return Result{Organization: p.organization, App: p.app, Environment: p.environment, Person: person}
}

// send hands a result over. The sender owns its delivery from there. Nobody
// waits on the line, so it takes the engine's time and not the app's.
func (e *Engine) send(base context.Context, r Result) {
	ctx, cancel := context.WithTimeout(base, e.bounds.responseBudget+e.bounds.apiBudget)
	defer cancel()
	if err := e.results.Send(ctx, r); err != nil {
		e.logFailure(ctx, "the result of a text session could not be sent", r.App, err)
	}
}
