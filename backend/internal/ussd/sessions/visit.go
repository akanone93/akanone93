// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"bytes"
	"context"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// visit is one event on its way to an answer.
type visit struct {
	handler    *Handler
	event      adapter.Event
	connection Connection
	// limits are those in force for what the session has open, and budget is
	// the room they leave on a screen.
	limits limits.Set
	budget textchan.Budget
	// name is the key of the session in the index.
	name string
	// code is the short code for the metrics.
	code string
	// fresh says that the event begins a session with an app.
	fresh bool
}

// within puts the event under the limits of the app the session has open, or
// under the installation's while there is none (LIM-002).
func (v *visit) within(known *entry) {
	h := v.handler
	v.limits = h.o.Limits
	if known != nil && known.Menu == nil {
		v.limits = h.o.LimitsOf(known.App.Organization, known.App.App, known.App.Environment)
	}
	v.budget = budgetOf(v.limits, v.connection.Limits)
	if known != nil {
		v.budget = known.Pushed.below(v.budget)
	}
}

// answer returns the text of the event and what became of it.
func (v *visit) answer(ctx context.Context) (textchan.Text, string) {
	e := &v.event
	v.name = v.handler.index.name(e.Adapter, e.Session)
	known, err := v.handler.index.load(ctx, v.name)
	v.within(known)
	if err != nil {
		return v.fail(ctx, "", err)
	}
	if known != nil {
		v.code = known.Code
	}
	switch e.Kind {
	case adapter.EventBegin:
		return v.begin(ctx, known)
	case adapter.EventContinue:
		if known == nil && e.History != "" && e.ShortCode != "" {
			// A gateway that sends the whole history reports a dial with
			// extra digits as a reply (adapter.Event).
			e.Kind, e.SubCode = adapter.EventBegin, e.History
			return v.begin(ctx, nil)
		}
		return v.step(ctx, known)
	case adapter.EventEnd, adapter.EventAbort:
		v.end(ctx, known)
		return textchan.Text{}, outcomeClosed
	}
	return v.refuse(textchan.Notice(textchan.NoticeError, ""), ""), outcomeFailed
}

// begin opens what was dialled. A dial that is known was delivered twice,
// unless the person has answered since or it is another dial: then the
// gateway has used the identifier again, and what it named before is over.
func (v *visit) begin(ctx context.Context, known *entry) (textchan.Text, string) {
	h, e := v.handler, v.event
	dial := h.index.mac("dial", e.ShortCode, e.SubCode)
	if known != nil && (known.Stepped || known.Answered != nil || !bytes.Equal(known.Dial, dial)) {
		v.end(ctx, known)
		known, v.code = nil, unknownCode
		v.within(nil)
	}
	room, err := h.guard.request(ctx, e.Adapter, e.ShortCode)
	if known == nil && (err != nil || !room || h.guard.full()) {
		return v.turnAway(ctx, err)
	}
	target, err := h.o.Routes.Resolve(ctx, routing.Dial{Adapter: e.Adapter, Code: e.ShortCode, SubCode: e.SubCode})
	if code, _ := plxerr.CodeOf(err); code == plxerr.ShortCodeUnavailable || code == plxerr.ShortCodeProviderMissing {
		return v.refuse(notice(noticeUnknownCode, ""), ""), outcomeUnknownCode
	}
	if err != nil {
		return v.fail(ctx, "", err)
	}
	h.metrics.codes.Store(e.ShortCode, nil)
	v.code = e.ShortCode
	if target.Kind == routing.KindProof {
		return v.refuse(notice(noticeProven, ""), ""), outcomeProven
	}
	shown, target := v.entered(target)
	if known == nil {
		known, err = v.enter(ctx, &entry{App: target.App, Menu: shown, Code: e.ShortCode, Dial: dial, Number: e.MSISDN, Start: e.Start, Began: h.o.Now(), Seed: h.o.Parts.NewID()})
		if err != nil {
			return v.fail(ctx, "", err)
		}
	}
	if known.Menu != nil {
		return v.show(ctx, known.Menu)
	}
	if known.App != target.App {
		// The route changed between the two deliveries.
		target = routing.Target{Kind: routing.KindApp, App: known.App}
	}
	return v.open(ctx, known, target)
}

// turnAway ends a new session there is no room for, or whose place in the
// crowd is not known.
func (v *visit) turnAway(ctx context.Context, err error) (textchan.Text, string) {
	v.code = v.handler.metrics.label(v.event.ShortCode)
	if err != nil {
		return v.fail(ctx, "", err)
	}
	return v.refuse(notice(noticeBusy, ""), ""), outcomeOverloaded
}

// enter keeps the entry of a new session. When another instance is answering
// the same dial, it returns the entry of that one, which has found out more.
func (v *visit) enter(ctx context.Context, next *entry) (*entry, error) {
	x := v.handler.index
	v.within(next)
	created, err := x.create(ctx, v.name, next, lifetimeOf(v.limits))
	if err != nil {
		return nil, err
	}
	if v.fresh = created; created {
		return next, nil
	}
	known, err := x.load(ctx, v.name)
	if err == nil && known == nil {
		err = plxerr.New(plxerr.TextSessionStateUnavailable, "the session ended while it was dialled again")
	}
	v.within(known)
	return known, err
}

// open begins the session with an app.
func (v *visit) open(ctx context.Context, next *entry, target routing.Target) (textchan.Text, string) {
	h := v.handler
	ctx, who, err := v.person(ctx, next)
	if err != nil {
		return v.fail(ctx, "", err)
	}
	profile, err := who.profile.load(ctx)
	if err != nil {
		// They are asked for their language again, which is no reason to
		// turn them away.
		h.logFailure(ctx, "the profile of a person could not be read", v.event, err)
	}
	who.chose(profile)
	if text, paused, err := v.paused(ctx, next.App, profile.Locale); err != nil || paused {
		h.index.remove(ctx, v.name)
		if err != nil {
			return v.fail(ctx, profile.Locale, err)
		}
		return text, outcomePaused
	}
	if text, refused, err := v.tooOften(ctx, who.at().Person, profile.Locale); err != nil || refused {
		h.index.remove(ctx, v.name)
		if err != nil {
			return v.fail(ctx, profile.Locale, err)
		}
		return text, outcomeLimited
	}
	c := v.contact(ctx, textchan.Begin, next, who)
	c.Start = textchan.StartOptions{Plugin: target.Plugin, Page: target.Route, Rest: target.Rest, Locale: profile.Locale, Subject: who.at().Person}
	return v.handle(ctx, c, who)
}

// step passes the person's answer on.
func (v *visit) step(ctx context.Context, known *entry) (textchan.Text, string) {
	h := v.handler
	if known == nil {
		return v.refuse(textchan.Notice(textchan.NoticeExpired, ""), ""), outcomeExpired
	}
	// Counted for the sessions that want to begin. This one goes on.
	_, _ = h.guard.request(ctx, v.event.Adapter, known.Code)
	if known.Menu != nil {
		return v.choose(ctx, known)
	}
	if v.repeated(known.Answered) {
		// The choice that opened the app, delivered twice.
		return v.open(ctx, known, routing.Target{Kind: routing.KindApp, App: known.App})
	}
	ctx, who, err := v.person(ctx, known)
	if err != nil {
		return v.fail(ctx, "", err)
	}
	if text, paused, err := v.paused(ctx, known.App, ""); err != nil || paused {
		if err != nil {
			return v.fail(ctx, "", err)
		}
		v.end(ctx, known)
		return text, outcomePaused
	}
	if gone, err := v.endedByApplication(ctx, known); err != nil || gone {
		if err != nil {
			return v.fail(ctx, "", err)
		}
		locale := who.language(ctx)
		v.end(ctx, known)
		return v.refuse(textchan.Notice(textchan.NoticeExpired, locale), locale), outcomeExpired
	}
	known.Stepped, known.Answered = true, nil
	v.acted(ctx, known, who)
	if err := h.index.save(ctx, v.name, known, lifetimeOf(v.limits)); err != nil {
		return v.fail(ctx, "", err)
	}
	c := v.contact(ctx, textchan.Step, known, who)
	c.Sent = v.event.Text
	text, outcome := v.handle(ctx, c, who)
	if known.Pushed != nil && !known.Pushed.mayAsk(who, h.o.Now()) {
		locale := who.language(ctx)
		v.end(ctx, known)
		return v.refuse(notice(noticeNoPIN, locale), locale), outcomeLimited
	}
	return text, outcome
}

// Endings knows whose sessions the application of the institution has ended;
// ending.Marks implements it.
type Endings interface {
	// Person names the person for the sessions of an environment.
	Person(ctx context.Context, organization, app, environment, number string) (string, error)
	// Ended reports whether what began at that time is over.
	Ended(ctx context.Context, person string, began time.Time) (bool, error)
}

// endedByApplication reports whether the application has ended this session.
func (v *visit) endedByApplication(ctx context.Context, known *entry) (bool, error) {
	endings := v.handler.o.Parts.Endings
	if endings == nil || known.Number == "" {
		return false, nil
	}
	if known.Ending == "" {
		var err error
		at := known.App
		if known.Ending, err = endings.Person(ctx, at.Organization, at.App, at.Environment, known.Number); err != nil {
			return false, plxerr.Wrap(plxerr.TextSessionStateUnavailable, err, "whether the session was ended is not known")
		}
	}
	return endings.Ended(ctx, known.Ending, known.Began) //nolint:wrapcheck // a domain error
}

// end closes a session that is over for the gateway. Nobody waits for an
// answer, so a failure is only logged.
func (v *visit) end(ctx context.Context, known *entry) {
	if known == nil {
		return
	}
	h := v.handler
	if known.Menu != nil {
		h.index.remove(ctx, v.name)
		return
	}
	kind := textchan.End
	if v.event.Kind == adapter.EventAbort {
		kind = textchan.Abort
	}
	ctx, who, err := v.person(ctx, known)
	if err == nil {
		_, err = h.engine.Handle(ctx, v.contact(ctx, kind, known, who))
		v.ended(who)
	}
	if err != nil {
		h.logFailure(ctx, "a session could not be ended", v.event, err)
	}
	h.index.remove(ctx, v.name)
}

// session is the name the engine has for the session: the gateway's, or the one
// a push began with before the gateway had given it one.
func (v *visit) session(known *entry) string {
	name := v.event.Session
	if known.Pushed != nil {
		name = known.Pushed.Session
	}
	return v.event.Adapter + "/" + name
}

// contact is the event as the engine takes it.
func (v *visit) contact(ctx context.Context, kind textchan.Kind, known *entry, who *caller) textchan.Contact {
	c := textchan.Contact{
		Kind: kind, Session: v.session(known),
		Organization: known.App.Organization, App: known.App.App, Environment: known.App.Environment,
		Person: who.at().Person, Sequence: v.event.Sequence, Budget: v.budget, Limits: v.limits,
	}
	if s := v.event.Sealed; s != nil {
		c.Sealed = &screen.Sealed{Envelope: s.Envelope, Statement: s.Statement}
	}
	if deadline, ok := ctx.Deadline(); ok {
		c.Deadline = deadline
	}
	return c
}

// handle asks the engine. Its text can be shown whatever became of the
// session.
func (v *visit) handle(ctx context.Context, c textchan.Contact, who *caller) (textchan.Text, string) {
	text, err := v.handler.engine.Handle(ctx, c)
	v.record(ctx, who, text, err)
	if err != nil {
		v.handler.logFailure(ctx, "a session was not answered by its app", v.event, err)
		switch code, _ := plxerr.CodeOf(err); code {
		case plxerr.TextSessionUnknown, plxerr.TextSessionReplaced:
			return text, outcomeExpired
		case plxerr.TextSessionStateUnavailable:
			return text, outcomeUnavailable
		}
		return text, outcomeFailed
	}
	if text.End {
		return text, outcomeEnded
	}
	return text, outcomeScreen
}

// paused returns the screen of an app that is switched off on the channel
// (CHN-024).
func (v *visit) paused(ctx context.Context, app routing.AppRef, locale string) (textchan.Text, bool, error) {
	s, err := v.handler.o.Routes.Settings(ctx, app)
	if err != nil || !s.Paused {
		return textchan.Text{}, false, err //nolint:wrapcheck // logged by its code
	}
	if locale == "" {
		if who, ok := callerOf(ctx); ok {
			// The profile of a session that is running was not needed yet.
			locale = who.language(ctx)
		}
	}
	text, tag := localised(s.PausedMessage, locale)
	if text == "" {
		text, tag = notice(noticePaused, locale), locale
	}
	return v.refuse(text, tag), true, nil
}

// tooOften counts a session of a person and returns the screen of one they
// may not have (USSD-040). Without a number there is nobody to count for.
func (v *visit) tooOften(ctx context.Context, person, locale string) (textchan.Text, bool, error) {
	if !v.fresh || person == "" {
		return textchan.Text{}, false, nil
	}
	allowed, err := v.handler.guard.session(ctx, person, v.limits.Get(limits.UssdSessionsPerNumberPerHour))
	if err != nil || allowed {
		return textchan.Text{}, false, err
	}
	return v.refuse(notice(noticeTooOften, locale), locale), true, nil
}

// fail logs why there is no session and says that there is none.
func (v *visit) fail(ctx context.Context, locale string, err error) (textchan.Text, string) {
	v.handler.logFailure(ctx, "a session was refused", v.event, err)
	return v.refuse(textchan.Notice(textchan.NoticeUnavailable, locale), locale), outcomeUnavailable
}
