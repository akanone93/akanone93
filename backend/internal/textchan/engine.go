// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan

import (
	"context"
	"crypto/rand"
	"crypto/subtle"
	"errors"
	"fmt"
	"log/slog"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

// pollEvery is how often a contact looks whether the one before it is done.
const pollEvery = 20 * time.Millisecond

// Options are what an engine works with. All but Now, Log and Registerer are
// required.
type Options struct {
	Channel  Channel
	Executor Executor
	Cache    Cache
	Keys     Keys
	Hosts    HostFactory
	Results  ResultSender
	// Limits are those of the installation. A contact may bring the lower ones
	// of its app.
	Limits limits.Set
	Now    func() time.Time
	Log    *slog.Logger
	// Registerer takes the metrics; the engines of several channels may
	// share it.
	Registerer prometheus.Registerer
}

// Engine keeps the sessions of one channel. It holds none itself: every
// contact finds the state in the shared cache, so any instance can answer it
// (CHN-012).
type Engine struct {
	channel  Channel
	executor Executor
	hosts    HostFactory
	results  ResultSender
	store    *store
	now      func() time.Time
	log      *slog.Logger
	metrics  *metrics
	busy     tracker
	// bounds are those of a contact that brings no limits.
	bounds bounds
}

// bounds are the limits of an app as the engine counts with them.
type bounds struct {
	responseBudget, apiBudget, runTimeout time.Duration
	// lifetime is how long a session waits for a reply.
	lifetime time.Duration
	// maxBytes is the size of a stored session, and maxScreens is how many
	// screens it may have.
	maxBytes, maxScreens int
}

func boundsOf(set limits.Set) bounds {
	duration := func(k limits.Key) time.Duration { return time.Duration(set.Get(k)) * time.Millisecond }
	return bounds{
		responseBudget: duration(limits.UssdResponseBudget),
		apiBudget:      duration(limits.UssdAPIBudget),
		runTimeout:     duration(limits.ActionRunTimeout),
		lifetime:       duration(limits.UssdSessionLifetime),
		maxBytes:       int(set.Get(limits.UssdSessionStateBytes)),
		maxScreens:     int(set.Get(limits.UssdScreensPerSession)),
	}
}

// within returns the bounds of a contact.
func (e *Engine) within(c Contact) bounds {
	if c.Limits.IsZero() {
		return e.bounds
	}
	return boundsOf(c.Limits)
}

// New returns an engine.
func New(o Options) (*Engine, error) {
	if o.Channel == nil || o.Executor == nil || o.Cache == nil || o.Keys == nil || o.Hosts == nil || o.Results == nil || o.Limits.IsZero() {
		return nil, errors.New("textchan: an engine needs a channel, an executor, a cache, keys, hosts, a result sender and limits")
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	if o.Log == nil {
		o.Log = slog.New(slog.DiscardHandler)
	}
	if o.Registerer == nil {
		o.Registerer = prometheus.NewRegistry()
	}
	m, err := newMetrics(o.Registerer, o.Channel.Key())
	if err != nil {
		return nil, err
	}
	return &Engine{
		channel:  o.Channel,
		executor: o.Executor,
		hosts:    o.Hosts,
		results:  o.Results,
		store:    &store{cache: o.Cache, keys: o.Keys, channel: o.Channel.Key(), now: o.Now},
		now:      o.Now,
		log:      o.Log.With("channel", o.Channel.Key()),
		metrics:  m,
		bounds:   boundsOf(o.Limits),
	}, nil
}

// Handle answers one delivery of a gateway.
//
// For Begin and Step the text can always be shown, also next to an error:
// it is then the engine's own notice and ends the session. The error says
// what became of the session: PLX-4500 it is not known, PLX-4501 its state
// cannot be reached, PLX-4503 a newer one replaced it, PLX-4511 there was no
// time to answer. A run that fails is no error here; the engine logs it and
// the text says so. End and Abort have no text.
func (e *Engine) Handle(ctx context.Context, c Contact) (Text, error) {
	e.busy.add()
	defer e.busy.done()
	// A gateway that hangs up delivers again. The step is finished all the
	// same, so that the second delivery finds its text (CHN-014).
	ctx = context.WithoutCancel(ctx)
	switch c.Kind {
	case Begin, Step:
		started := e.now()
		defer func() { e.metrics.step.Observe(e.now().Sub(started).Seconds()) }()
		return e.answer(ctx, c)
	case End, Abort:
		return Text{}, e.end(ctx, c)
	}
	return e.notice(NoticeError, c.Start.Locale, c.Budget), fmt.Errorf("textchan: contact kind %d is not known", c.Kind)
}

// Occupied reports whether the person of a contact is in a session with the
// app, which one that begins now would end (CHN-031).
func (e *Engine) Occupied(ctx context.Context, c Contact) (bool, error) {
	p, err := e.store.place(ctx, c, e.within(c))
	if err != nil || p.person == "" {
		return false, err
	}
	other, found, err := e.store.held(ctx, p)
	if err != nil || !found {
		return false, err
	}
	r, _, err := e.store.load(ctx, other)
	return r != nil && r.State == live, err
}

// Drain waits until no step is running and every detached run has reported,
// or until ctx ends. The caller stops the deliveries first.
func (e *Engine) Drain(ctx context.Context) error { return e.busy.wait(ctx) }

// job is a contact that holds the claim of its session.
type job struct {
	contact Contact
	place   place
	// before is the session as the last step left it, nil for a new one, and
	// raw the bytes it was read from.
	before *record
	raw    []byte
	// token is the claim's; keepClaim leaves it to end by itself.
	token     []byte
	keepClaim bool
}

// locale is the language to speak to the person before the run has said one.
func (j *job) locale() string {
	if j.before != nil {
		return j.before.Locale
	}
	return j.contact.Start.Locale
}

// interrupted is what the last step left to tell.
func (j *job) interrupted() string {
	if j.before != nil {
		return j.before.Interrupted
	}
	return ""
}

// next is the record the job's step leaves, before its result is known.
func (j *job) next(now time.Time) *record {
	r := &record{Version: 1, StartedAt: now, Person: j.contact.Person, Locale: j.contact.Start.Locale}
	if j.before != nil {
		*r = *j.before
		r.Version++
	}
	r.SteppedAt = now
	r.Input = nil
	if j.contact.Sequence != 0 {
		r.Sequence = j.contact.Sequence
	} else if j.contact.Kind == Step {
		r.Input = j.place.input(j.contact.Sent)
	}
	return r
}

// answer handles Begin and Step.
func (e *Engine) answer(base context.Context, c Contact) (Text, error) {
	within := e.within(c)
	budget := within.responseBudget + within.apiBudget
	if !c.Deadline.IsZero() {
		budget = min(budget, c.Deadline.Sub(e.now()))
	}
	if budget <= 0 {
		return e.notice(NoticeError, c.Start.Locale, c.Budget), plxerr.New(plxerr.ResponseBudgetExceeded, "the gateway's deadline had passed when the contact arrived")
	}
	// The run gets the budget less what it takes to close the session in
	// time when the run does not end.
	reserve := min(budget, within.responseBudget) / 4
	limit := time.NewTimer(budget - reserve)
	defer limit.Stop()
	ctx, cancel := context.WithTimeout(base, budget)
	defer cancel()

	j, text, err := e.take(ctx, c, within, limit.C, budget+reserve)
	if j == nil {
		return text, err
	}
	defer func() {
		if !j.keepClaim {
			e.store.release(ctx, j.place, j.token)
		}
	}()
	if c.Kind == Begin {
		e.metrics.begun.Inc()
		if err := e.replaceOther(ctx, base, j.place); err != nil {
			e.over(ctx, j.place, reasonUnavailable)
			return e.unavailable(c, err)
		}
	} else if j.before.Screens >= within.maxScreens {
		return e.close(ctx, base, j, NoticeExpired, reasonScreens, j.interrupted())
	}

	r := e.start(base, j)
	select {
	case out := <-r.done:
		r.stop()
		return e.settle(ctx, base, j, out)
	case <-limit.C:
	}
	e.log.WarnContext(ctx, "a text step exceeded its budget", "code", plxerr.ResponseBudgetExceeded.String(), "app", c.App, "bySMS", r.finishBySMS.Load())
	if r.finishBySMS.Load() {
		text, err := e.close(ctx, base, j, NoticeMessageFollows, reasonDetached, "")
		if isUnavailable(err) {
			// The session may still stand in the cache as it was before the
			// step. The run must not go on beside it.
			r.stop()
			e.abandon(base, j, r)
			return text, err
		}
		e.detach(base, j, r, reserve)
		return text, err
	}
	r.stop()
	select {
	case out := <-r.done:
		if out.err == nil {
			// It was done after all: to say that it failed would have the
			// person do it again.
			return e.settle(ctx, base, j, out)
		}
		return e.close(ctx, base, j, NoticeError, reasonBudget, out.interrupted)
	case <-time.After(reserve / 2):
		e.abandon(base, j, r)
		return e.close(ctx, base, j, NoticeError, reasonBudget, "")
	}
}

// take claims the session of a contact. Without a job the contact is
// answered already: it repeats an earlier one, or there is nothing to go on
// with. Such a contact claims nothing, so that a claim stands for a step
// that runs (see finish).
func (e *Engine) take(ctx context.Context, c Contact, within bounds, limit <-chan time.Time, ttl time.Duration) (*job, Text, error) {
	p, err := e.store.place(ctx, c, within)
	if err != nil {
		text, err := e.unavailable(c, err)
		return nil, text, err
	}
	token := []byte(rand.Text())
	for {
		if j, text, err := e.look(ctx, p, c); j == nil {
			return nil, text, err
		}
		held, err := e.store.claim(ctx, p, token, ttl)
		if err != nil {
			text, err := e.unavailable(c, err)
			return nil, text, err
		}
		if held {
			// The contact before may have come to its end between the two.
			j, text, err := e.look(ctx, p, c)
			if j == nil {
				e.store.release(ctx, p, token)
				return nil, text, err
			}
			j.token = token
			return j, Text{}, nil
		}
		select {
		case <-limit:
			return nil, e.notice(NoticeError, c.Start.Locale, c.Budget), plxerr.New(plxerr.ResponseBudgetExceeded, "an earlier contact of the session is still at work")
		case <-time.After(pollEvery):
		}
	}
}

// look reads the session of a contact and returns the job there is to do, or
// the answer when there is none.
func (e *Engine) look(ctx context.Context, p place, c Contact) (*job, Text, error) {
	before, raw, err := e.store.load(ctx, p)
	if err != nil {
		text, err := e.unavailable(c, err)
		return nil, text, err
	}
	if text, answered, err := e.settled(p, before, c); answered {
		return nil, text, err
	}
	if before != nil && c.Person == "" && before.Person != "" {
		// Some gateways name the person only once.
		c.Person = before.Person
		p = p.of(before.Person)
	}
	return &job{contact: c, place: p, before: before, raw: raw}, Text{}, nil
}

// settled answers a contact that runs nothing, and reports whether it is one
// (CHN-014).
func (e *Engine) settled(p place, r *record, c Contact) (Text, bool, error) {
	if r == nil && c.Kind == Begin {
		return Text{}, false, nil
	}
	if r != nil && r.Person != "" && c.Person != "" && r.Person != c.Person {
		// A gateway that gives a session's ID to somebody else must not show
		// them what is in it.
		r = nil
	}
	if r == nil || r.State == stopped || r.State == replaced {
		text, err := e.gone(r, c)
		return text, true, err
	}
	if c.Kind == Begin || e.repeated(p, r, c) {
		return r.Text, true, nil
	}
	if r.State == ended {
		text, err := e.gone(r, c)
		return text, true, err
	}
	return Text{}, false, nil
}

// gone answers a contact of a session that is over.
func (e *Engine) gone(r *record, c Contact) (Text, error) {
	locale := c.Start.Locale
	if r != nil && r.Locale != "" {
		locale = r.Locale
	}
	if r != nil && r.State == replaced {
		return e.notice(NoticeReplaced, locale, c.Budget), plxerr.New(plxerr.TextSessionReplaced, "the person began another session")
	}
	return e.notice(NoticeExpired, locale, c.Budget), plxerr.New(plxerr.TextSessionUnknown, "the session is over or was never begun")
}

// repeated reports whether a step was answered before. An older number than
// the last is a late delivery of a step that is long done.
func (e *Engine) repeated(p place, r *record, c Contact) bool {
	if c.Sequence != 0 {
		return c.Sequence <= r.Sequence
	}
	return r.Input != nil && subtle.ConstantTimeCompare(r.Input, p.input(c.Sent)) == 1 &&
		e.now().Sub(r.SteppedAt) < repeatWindow
}

// settle stores the result of a run and returns its text.
func (e *Engine) settle(ctx, base context.Context, j *job, out outcome) (Text, error) {
	if out.err != nil {
		kind := NoticeError
		if code, ok := plxerr.CodeOf(out.err); ok && code == plxerr.TextReleaseUnavailable {
			kind = NoticeUnavailable
		}
		e.logFailure(ctx, "a text step failed", j.contact.App, out.err)
		return e.close(ctx, base, j, kind, reasonFailed, out.interrupted)
	}
	// A flow that came to its end has nothing unfinished, whatever became of
	// its last text.
	goesOn := out.next.State == live
	text, end, err := e.conclude(ctx, j, out.next, reasonCompleted)
	if end == endedElsewhere && goesOn {
		e.tell(base, j.place, j.contact.Person, out.next.Locale, out.interrupted)
	}
	return text, err
}

// close ends the session of a job with a notice and has the person told what
// was left unfinished.
func (e *Engine) close(ctx, base context.Context, j *job, kind NoticeKind, reason, interrupted string) (Text, error) {
	next := j.next(e.now())
	next.close(e.notice(kind, next.Locale, j.contact.Budget))
	text, end, err := e.conclude(ctx, j, next, reason)
	if end != notEnded {
		e.tell(base, j.place, next.Person, next.Locale, interrupted)
	}
	return text, err
}

// close turns the record into what is kept of a session that is over: its
// last text, for a repeated delivery.
func (r *record) close(text Text) {
	r.State, r.Text, r.Part, r.Invalid = ended, text, text.Part, false
	r.Interrupted, r.snapshot = "", nil
}

// ending says what storing a step did to the session.
type ending uint8

const (
	// notEnded leaves it live, by this step or by another that came first.
	notEnded ending = iota
	// endedHere ended it with this step.
	endedHere
	// endedElsewhere found it ended by another contact or by a failure of
	// the cache.
	endedElsewhere
)

// conclude stores what a step made of the session and returns what the
// person sees: the text of the step or, when another contact changed the
// session meanwhile, the text of that one.
func (e *Engine) conclude(ctx context.Context, j *job, next *record, reason string) (Text, ending, error) {
	fail := func(err error) (Text, ending, error) {
		// A write that failed may have happened. Neither state may be
		// continued; if it cannot be removed either, the claim stands in the
		// way of a repeated delivery for as long as it lasts.
		j.keepClaim = e.store.discard(ctx, j.place) != nil
		e.over(ctx, j.place, reasonUnavailable)
		text, err := e.unavailable(j.contact, err)
		return text, endedElsewhere, err
	}
	if next.State == live {
		if err := e.store.keep(ctx, j.place); err != nil {
			return fail(err)
		}
	}
	won, err := e.store.save(ctx, j.place, j.raw, next)
	if errors.Is(err, errTooLarge) {
		next.close(e.notice(NoticeUnavailable, next.Locale, j.contact.Budget))
		if won, saveErr := e.store.save(ctx, j.place, j.raw, next); saveErr != nil || !won {
			return fail(err)
		}
		e.logFailure(ctx, "a text session outgrew its state", j.contact.App, err)
		e.over(ctx, j.place, reasonUnavailable)
		return next.Text, endedElsewhere, err
	}
	if err != nil {
		return fail(err)
	}
	if won {
		if next.State == live {
			return next.Text, notEnded, nil
		}
		e.over(ctx, j.place, reason)
		return next.Text, endedHere, nil
	}
	winner, _, err := e.store.load(ctx, j.place)
	switch {
	case err != nil:
		return fail(err)
	case winner == nil || winner.State == stopped || winner.State == replaced:
		text, err := e.gone(winner, j.contact)
		return text, endedElsewhere, err
	case winner.State == ended:
		return winner.Text, endedElsewhere, nil
	}
	return winner.Text, notEnded, nil
}

// over records that a session has ended.
func (e *Engine) over(ctx context.Context, p place, reason string) {
	e.metrics.ended.WithLabelValues(reason).Inc()
	e.store.forget(ctx, p)
}

// end handles End and Abort. A session that is not known has nothing to end:
// gateways also report the end of sessions the engine closed.
func (e *Engine) end(base context.Context, c Contact) error {
	within := e.within(c)
	ctx, cancel := context.WithTimeout(base, within.responseBudget)
	defer cancel()
	p, err := e.store.place(ctx, c, within)
	if err != nil {
		return err
	}
	reason := reasonEnded
	if c.Kind == Abort {
		reason = reasonAborted
	}
	return e.finish(ctx, base, p, reason)
}

// replaceOther makes the session at p the person's only one and ends the one
// before it (CHN-031).
func (e *Engine) replaceOther(ctx, base context.Context, p place) error {
	if p.person == "" {
		return nil
	}
	other, found, err := e.store.takeOver(ctx, p)
	if err != nil || !found {
		return err
	}
	return e.finish(ctx, base, other, reasonReplaced)
}

// finish ends a session from outside its steps: it is removed, or marked
// when the person is to learn on the next reply that a newer one replaced
// it. A step that is running then loses its write, and tells the person
// itself what it left unfinished; otherwise it is told here (USSD-019).
func (e *Engine) finish(ctx, base context.Context, p place, reason string) error {
	for {
		// A step may write between the reading and the ending. Then what it
		// left is to be ended.
		if done, err := e.tryFinish(ctx, base, p, reason); done || err != nil {
			return err
		}
	}
}

// tryFinish ends the session as it stands, and reports whether it still did.
func (e *Engine) tryFinish(ctx, base context.Context, p place, reason string) (bool, error) {
	r, raw, err := e.store.load(ctx, p)
	if err != nil {
		return false, err
	}
	running, err := e.store.claimed(ctx, p)
	if err != nil {
		return false, err
	}
	if r == nil {
		if !running {
			return true, nil
		}
		// It is just beginning and has no record yet. The mark takes its
		// place, so that the beginning loses its write.
		done, err := e.store.save(ctx, p, raw, e.mark(nil, reason))
		if done {
			e.over(ctx, p, reason)
		}
		return done, err
	}
	var done bool
	switch {
	case reason != reasonReplaced:
		done, err = e.store.remove(ctx, p, raw)
	case r.State == live:
		done, err = e.store.save(ctx, p, raw, e.mark(r, reason))
	default:
		return true, nil
	}
	if done && r.State == live {
		if p.person == "" && r.Person != "" {
			p = p.of(r.Person)
		}
		e.over(ctx, p, reason)
		if !running {
			e.tell(base, p, r.Person, r.Locale, r.Interrupted)
		}
	}
	return done, err
}

// mark is the record of a session that was ended from outside. It has no
// text: only the contact that finds it knows how much room there is for one.
func (e *Engine) mark(r *record, reason string) *record {
	next := &record{StartedAt: e.now()}
	if r != nil {
		*next = *r
	}
	next.close(Text{})
	next.Version++
	next.SteppedAt = e.now()
	next.State = stopped
	if reason == reasonReplaced {
		next.State = replaced
	}
	return next
}

// unavailable answers a contact whose state cannot be reached. Nothing of the
// session is known then, not even its language.
func (e *Engine) unavailable(c Contact, err error) (Text, error) {
	return e.notice(NoticeUnavailable, c.Start.Locale, c.Budget), err
}

func isUnavailable(err error) bool {
	code, ok := plxerr.CodeOf(err)
	return ok && code == plxerr.TextSessionStateUnavailable
}

// notice renders one of the engine's own texts as the last of a session.
func (e *Engine) notice(kind NoticeKind, locale string, b Budget) Text {
	text := Notice(kind, locale)
	t, err := e.channel.Render(message(text, locale), 0, b)
	if err != nil {
		t = Text{Body: text}
	}
	t.Part, t.More, t.End = 0, false, true
	return t
}

// message is a screen with one text and nothing to answer.
func message(text, locale string) screen.Screen {
	return screen.Screen{Body: []screen.Block{{Kind: screen.BlockText, Text: text}}, Locale: locale, End: true}
}

// logFailure logs an error without its words, which may quote what the
// person typed: its code, or the type of its cause when it has none
// (SEC-092).
func (e *Engine) logFailure(ctx context.Context, what, app string, err error) {
	if code, ok := plxerr.CodeOf(err); ok {
		e.log.ErrorContext(ctx, what, "app", app, "code", code.String())
		return
	}
	var p *panicError
	if errors.As(err, &p) {
		e.log.ErrorContext(ctx, what, "app", app, "panic", p.kind, "at", p.frames)
		return
	}
	for cause := errors.Unwrap(err); cause != nil; cause = errors.Unwrap(err) {
		err = cause
	}
	e.log.ErrorContext(ctx, what, "app", app, "type", fmt.Sprintf("%T", err))
}
