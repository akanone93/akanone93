// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"errors"
	"time"
	"unicode/utf16"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/gsm7"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// actedEvery is how often a session tells that its person does something. The
// time that is known is never later than the true one, so a PIN is asked a
// little too short a time after it and never too long.
const actedEvery = 15 * time.Second

// pushed is what a session that the network began has to remember (USSD-029).
type pushed struct {
	// Session is what the engine knows the session by.
	Session string `json:"session"`
	// Heading stands above the first screen, so every screen of the session
	// leaves room for it: a reply is read against the screen as it was drawn.
	Heading string `json:"heading"`
	// PINUntil is until when the session may ask for a PIN; zero is never.
	PINUntil time.Time `json:"pinUntil,omitzero"`
}

// below is the room under the heading. A nil pushed takes none.
func (p *pushed) below(b textchan.Budget) textchan.Budget {
	if p == nil {
		return b
	}
	heading := p.Heading + "\n"
	out := textchan.Budget{Chars: map[string]int{}, Items: b.Items}
	out.Chars[encodingUCS2] = b.Chars[encodingUCS2] - len(utf16.Encode([]rune(heading)))
	if units, ok := gsm7.Units(heading); ok {
		out.Chars[encodingGSM7] = b.Chars[encodingGSM7] - units
	} else {
		// The heading takes the whole screen to the other encoding.
		out.Chars[encodingGSM7] = out.Chars[encodingUCS2]
	}
	return out
}

// mayAsk is false for a screen that asks for a PIN after the time for it.
func (p *pushed) mayAsk(who *caller, now time.Time) bool {
	return !who.asked.Load() || now.Before(p.PINUntil)
}

// observed is a run that tells the caller of the step about its screens.
type observed struct {
	textchan.Run

	caller *caller
}

// Screen returns what the person sees now.
func (o observed) Screen() screen.Screen {
	s := o.Run.Screen()
	var at textrt.Place
	if x, ok := o.Run.(interface{ Place() textrt.Place }); ok {
		at = x.Place()
	}
	o.caller.seen.Store(&at)
	o.caller.asked.Store(s.Prompt != nil && s.Prompt.Kind == screen.PromptSecret)
	return s
}

// observe returns the run a step opened, observed.
func observe(ctx context.Context, run textchan.Run, err error) (textchan.Run, error) {
	c, ok := callerOf(ctx)
	if err != nil || !ok {
		return run, err //nolint:wrapcheck // the executor names itself
	}
	return observed{Run: run, caller: c}, nil
}

// Resume goes on with a session.
func (x opening) Resume(ctx context.Context, app, environment string, snapshot []byte, h textrt.Host) (textchan.Run, error) {
	run, err := x.Executor.Resume(ctx, app, environment, snapshot, h)
	return observe(ctx, run, err)
}

var (
	// errOccupied says that the person is in a session, which a push must not
	// end. The operator has nothing, so the push is tried again.
	errOccupied = errors.New("sessions: the person of the push is in a session with the app")
	// errNoRoom says that this process has too much to do for new sessions.
	errNoRoom = errors.New("sessions: there is no room for a new session")
	// errNoScreen says that the page did not open.
	errNoScreen = errors.New("sessions: the page of the push did not open")
)

var _ push.Sessions = (*Handler)(nil)

// Open begins a session from the network's side (push.Sessions). The session
// begins under a name of its own; the entry under the operator's leads to it.
func (h *Handler) Open(ctx context.Context, o push.Opening, show func(ctx context.Context, first push.Screen) (string, error)) error {
	if h.guard.full() {
		return errNoRoom
	}
	name := "push-" + h.o.Parts.NewID()
	v := &visit{
		handler: h, connection: h.o.Connection(o.Adapter), code: o.ShortCode, name: h.index.name(o.Adapter, name),
		event: adapter.Event{Kind: adapter.EventBegin, Adapter: o.Adapter, Session: name, MSISDN: o.Number, ShortCode: o.ShortCode},
	}
	known := &entry{
		App: routing.AppRef{Organization: o.Organization, App: o.App, Environment: o.Environment}, Code: o.ShortCode, Dial: h.index.mac("push", name),
		Number: o.Number, Began: h.o.Now(), Seed: name, Pushed: &pushed{Session: name, Heading: o.Heading, PINUntil: o.PINUntil},
	}
	h.metrics.codes.Store(o.ShortCode, nil)
	v.budget = known.Pushed.below(h.lowered(v.connection.Limits))
	ctx, who, err := v.person(ctx, known)
	if err != nil {
		return err
	}
	defer h.index.remove(context.WithoutCancel(ctx), v.name)
	chosen, err := who.profile.load(ctx)
	if err != nil {
		return err //nolint:wrapcheck // the store names itself
	}
	who.chose(chosen)
	who.held.hold()
	c := v.contact(ctx, textchan.Begin, known, who)
	c.Start = textchan.StartOptions{Plugin: o.Plugin, Page: o.Page, Params: o.Params, Locale: chosen.Locale, Subject: who.at().Person}
	occupied, err := h.engine.Occupied(ctx, c)
	if err == nil && occupied {
		err = errOccupied
	}
	if err != nil {
		return err //nolint:wrapcheck // the engine names itself
	}
	text, err := h.engine.Handle(ctx, c)
	if err == nil && who.seen.Load() == nil {
		// What there is to show is the engine's word for a failure.
		err = errNoScreen
	}
	if err != nil {
		return err //nolint:wrapcheck // the engine names itself
	}
	return v.present(ctx, o, known, text, show)
}

// present shows the first screen and keeps the session under the name the
// operator gives it. A session nobody was shown is ended.
func (v *visit) present(ctx context.Context, o push.Opening, known *entry, text textchan.Text, show func(ctx context.Context, first push.Screen) (string, error)) error {
	h := v.handler
	who, _ := callerOf(ctx)
	session, err := show(ctx, push.Screen{Text: text.Body, AsksPIN: who.asked.Load(), End: text.End})
	kept := context.WithoutCancel(ctx)
	if err == nil {
		v.record(kept, who, text, nil)
	} else {
		// Nothing was told of its beginning, so nothing is of its end.
		who.over()
	}
	if err == nil && !text.End {
		var created bool
		if created, err = h.index.create(kept, h.index.name(o.Adapter, session), known); err == nil && !created {
			err = plxerr.New(plxerr.TextSessionStateUnavailable, "the operator gave the push the identifier of a session that is running")
		}
	}
	if err != nil {
		h.metrics.count(o.Adapter, v.code, outcomeFailed)
		v.end(kept, known)
		return err
	}
	h.metrics.count(o.Adapter, v.code, outcomePushed)
	return nil
}

// acted remembers for the pushes that the person did something. What they do
// in a session they did not dial does not count: a push must not prepare the
// next one to ask for their PIN.
func (v *visit) acted(ctx context.Context, known *entry, who *caller) {
	h := v.handler
	s := who.at()
	if h.o.Parts.Acted == nil || known.Pushed != nil || s.Number == "" || h.o.Now().Sub(known.ActedAt) < actedEvery {
		return
	}
	at := push.Scope{Organization: s.Organization, App: s.App, Environment: s.Environment}
	if err := h.o.Parts.Acted(ctx, at, s.Number); err != nil {
		h.logFailure(ctx, "the action of a person could not be remembered for the pushes", v.event, err)
		return
	}
	known.ActedAt = h.o.Now()
}

// mayTakePIN refuses the PIN of a session that may never ask for one. One that
// was asked in time may be answered a little later.
func (c *caller) mayTakePIN() error {
	if p := c.entry.Pushed; p != nil && p.PINUntil.IsZero() {
		return plxerr.New(plxerr.PushNotAllowed, "a session started by a push may not ask for the PIN")
	}
	return nil
}
