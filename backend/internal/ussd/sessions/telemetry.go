// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"encoding/hex"
	"sync"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/telemetry"
)

const (
	// eventSessionEnd is the runtime's event of a person who chose to leave.
	// Most sessions end otherwise, so the handler reports every end itself.
	eventSessionEnd = "session_end"
	// controlApplied is what a device says when it took a control document.
	controlApplied = "applied"
	// recordedSize is how much of a hash names a session in the telemetry.
	recordedSize = 16
)

// recorded is what the telemetry calls the session. It shows nothing of the
// gateway's identifier, and is the same on every instance.
func (v *visit) recorded(known *entry) string {
	return hex.EncodeToString(v.handler.index.mac("recorded", v.session(known))[:recordedSize])
}

// recorder records what happens to the caller (CHN-022, CHN-030, USSD-038); nil
// without telemetry. Only what is necessary is recorded of a person who has not
// agreed, whether or not the app asks (SEC-161).
func (c *caller) recorder(x *telemetry.Exporter) *telemetry.Recorder {
	if x == nil {
		return nil
	}
	s, chosen := c.at(), c.choices()
	out := telemetry.Session{
		Organization: s.Organization, App: s.App, Environment: s.Environment, ID: c.recorded, UserHash: s.Person, Locale: chosen.Locale,
		ConsentRequired: true, Consent: func() bool { return c.choices().Consent == textrt.ConsentGranted },
	}
	if s.Serving != nil {
		out.Release = s.Serving.Sequence
	}
	return x.Session(out)
}

// choices are the language and the consent of the caller, as far as the session
// has come to know them.
func (c *caller) choices() textrt.Profile {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.entry.Chosen
}

// chose takes over what the caller has chosen now.
func (c *caller) chose(p textrt.Profile) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.entry.Chosen = p
}

// save keeps what is known of the caller for the next step.
func (c *caller) save(ctx context.Context, x index) error {
	c.mu.Lock()
	defer c.mu.Unlock()
	return x.save(ctx, c.name, c.entry)
}

// held are the events of a session that nobody has seen yet: a push the
// operator does not take is no session.
type held struct {
	mu      sync.Mutex
	waiting bool
	events  []textrt.Event
}

// hold makes the events wait.
func (w *held) hold() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.waiting = true
}

// takes keeps an event if they are to wait.
func (w *held) takes(e textrt.Event) bool {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.waiting {
		w.events = append(w.events, e)
	}
	return w.waiting
}

// release returns the events that waited, and lets the next ones pass.
func (w *held) release() []textrt.Event {
	w.mu.Lock()
	defer w.mu.Unlock()
	out := w.events
	w.waiting, w.events = false, nil
	return out
}

// Emit records an event of the runtime.
func (h *host) Emit(ctx context.Context, e textrt.Event) {
	r := h.caller.recorder(h.parts.Telemetry)
	if r == nil || e.Name == eventSessionEnd || h.caller.held.takes(e) {
		return
	}
	r.Emit(ctx, e)
}

// Trace shows a run of actions to those who follow a test number
// (textrun.Traced).
func (h *host) Trace(t textrt.RunTrace) {
	if r := h.caller.recorder(h.parts.Telemetry); r != nil {
		r.Action(t)
	}
}

// record tells the telemetry what the event came to. A delivery that was
// answered before has nothing to tell.
func (v *visit) record(ctx context.Context, who *caller, text textchan.Text, err error) {
	h, at := v.handler, who.seen.Load()
	r := who.recorder(h.o.Parts.Telemetry)
	if r == nil || at == nil && err == nil {
		return
	}
	for _, e := range who.held.release() {
		r.Emit(ctx, e)
	}
	if at != nil {
		r.Screen(at.Plugin, at.Route)
		s := who.at()
		app := routing.AppRef{Organization: s.Organization, App: s.App, Environment: s.Environment}
		if version, news := h.controls.applied(app, s.Serving); news {
			r.ControlApplied(version, controlApplied)
		}
	}
	if text.End && v.ended(who) {
		if err := who.save(ctx, h.index); err != nil {
			h.logFailure(ctx, "the end of a session could not be kept", v.event, err)
		}
	}
}

// ended tells the telemetry that the session is over, and whether it had not
// been told before.
func (v *visit) ended(who *caller) bool {
	r := who.recorder(v.handler.o.Parts.Telemetry)
	if r == nil || !who.over() {
		return false
	}
	r.End(v.handler.o.Now().Sub(who.entry.Began))
	return true
}

// over marks the session as over, and reports whether it was not.
func (c *caller) over() bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	was := c.entry.Over
	c.entry.Over = true
	return !was
}

// controls are the control documents this process has told of, by app. It is
// one for each app that is served.
type controls struct {
	mu   sync.Mutex
	last map[routing.AppRef]uint64
}

// applied returns the version of the control document a session runs under, and
// whether it is the first one here that does (CHN-024).
func (c *controls) applied(app routing.AppRef, s *release.Serving) (version int64, news bool) {
	if s == nil || s.Control.Version() == 0 {
		return 0, false
	}
	c.mu.Lock()
	defer c.mu.Unlock()
	if s.Control.Version() <= c.last[app] {
		return 0, false
	}
	c.last[app] = s.Control.Version()
	return int64(s.Control.Version()), true //nolint:gosec // G115: the verifier compared it with the header's int64
}
