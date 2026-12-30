// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrt

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"log/slog"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"time"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// The events of the runtime's vocabulary that a text channel emits
// (ANL-001, CHN-022), with the fields a device gives them.
const (
	eventSessionStart = "session_start"
	eventSessionEnd   = "session_end"
	eventError        = "error"
	eventScreenView   = "screen_view"
	eventActionRun    = "action_run"
	eventAPICall      = "api_call"
	eventL10nMissing  = "l10n_missing"
	eventExposure     = "experiment_exposure"
)

const (
	// maxAttributeText is the longest text telemetry ingestion takes; it
	// refuses the event otherwise.
	maxAttributeText = 256
	// maxTold bounds what the snapshot keeps of the events that are emitted
	// once per session.
	maxTold = 64
	// customProperty begins the name of a property of the app's own event.
	customProperty = "props."
	attrChannel    = "channel"
	attrDuration   = "duration_ms"
)

// attributeName is the form of an attribute's name, and secretWords mark one
// that is never sent, whatever its value was marked as (ANL-003).
var (
	attributeName = regexp.MustCompile(`^[a-z][A-Za-z0-9_]{0,63}$`)
	secretWords   = regexp.MustCompile(`(?i)password|passcode|secret|token|pin|otp|cvv|card|iban|ssn|email|phone`)
)

// necessary says whether an event is sent without the person's consent: it
// tells the operator that sessions work and nothing about the person
// (SEC-161).
func necessary(name string) bool {
	return slices.Contains([]string{eventSessionStart, eventSessionEnd, eventError}, name)
}

// emit gives an event to the host when the person allows it, tagged with the
// channel and without anything that may be sensitive.
func (c *Conversation) emit(ctx context.Context, e Event) {
	if !necessary(e.Name) && c.state.Consent != ConsentGranted {
		return
	}
	out := Event{Name: e.Name, Plugin: e.Plugin, Page: e.Page, Attributes: map[string]string{attrChannel: c.o.Channel}}
	room := int(c.s.rel.limits.Get(limits.TelemetryFieldsPerEvent))
	for _, name := range sortedKeys(e.Attributes) {
		own := strings.TrimPrefix(name, customProperty)
		if len(out.Attributes) >= room || !attributeName.MatchString(own) || secretWords.MatchString(own) {
			continue
		}
		out.Attributes[name] = clip(e.Attributes[name])
	}
	c.s.host.Emit(ctx, out)
}

// clip cuts a text at the last whole character that fits.
func clip(text string) string {
	if len(text) <= maxAttributeText {
		return text
	}
	end := maxAttributeText
	for end > 0 && !utf8.RuneStart(text[end]) {
		end--
	}
	return text[:end]
}

// tell emits what the session has noted since the last call, and logs its
// problems by their code: a message may name what a host was asked for.
func (c *Conversation) tell(ctx context.Context) {
	for _, e := range c.s.noted {
		switch {
		case e.Name == eventL10nMissing && !c.first("l10n "+e.Attributes["requested"]+" "+e.Attributes["key"]):
		case e.Name == eventExposure && !c.first("exposure "+e.Attributes["experiment"]):
		default:
			c.emit(ctx, e)
		}
	}
	c.s.noted = nil
	where := Event{}
	if top := c.s.top(); top != nil {
		where.Plugin, where.Page = top.model.plugin.key, top.model.route
	}
	for _, problem := range c.s.takeProblems() {
		code, ok := plxerr.CodeOf(problem)
		if !ok {
			code = plxerr.InternalServerError
		}
		c.o.Log.Log(ctx, c.s.levelOf(code), "textrt: a problem in a text session", "code", code.String(), "page", where.Page)
		if code == plxerr.TranslationFallback {
			continue // It has an event of its own.
		}
		sum := sha256.Sum256([]byte(code.String() + "\x00\x00" + where.Page))
		e := where
		e.Name = eventError
		e.Attributes = map[string]string{"code": code.String(), "fingerprint": hex.EncodeToString(sum[:8])}
		c.emit(ctx, e)
	}
}

// first says whether something happens for the first time in the session.
func (c *Conversation) first(what string) bool {
	key := short(what)
	if slices.Contains(c.state.Told, key) || len(c.state.Told) >= maxTold {
		return false
	}
	if c.state.Consent == ConsentGranted {
		c.state.Told = append(c.state.Told, key)
	}
	return true
}

// noteExposure notes that the person was shown the variant they were drawn
// into (ABT-002).
func (s *Session) noteExposure(experiment, variant string) {
	s.noted = append(s.noted, Event{Name: eventExposure, Attributes: map[string]string{"experiment": experiment, "variant": variant}})
}

// tellCall records how a request went: its timing and its status, never what
// it carried.
func (s *Session) tellCall(ctx context.Context, r *request, res Response, began time.Time, ok bool) {
	e := Event{Name: eventAPICall, Plugin: r.plugin, Attributes: map[string]string{
		"source": r.source.model.name, "kind": strings.ToLower(fbs.EnumNamesDataSourceKind[r.source.model.kind]),
		"status": strconv.Itoa(res.Status), "bytes": strconv.Itoa(len(res.Body)), attrDuration: milliseconds(s.host.Now().Sub(began)), "result": "error",
	}}
	if ok {
		e.Attributes["result"] = "ok"
	}
	if r.operation != "" {
		e.Attributes["operation"] = r.operation
	}
	if top := s.top(); top != nil {
		e.Page = top.model.route
	}
	s.emit(ctx, e)
}

// traced makes the event of a run that has ended.
func (c *Conversation) traced(t RunTrace) {
	if c.o.Tracer != nil {
		c.o.Tracer(t)
	}
	if t.Status == TraceWaiting {
		return
	}
	e := Event{Name: eventActionRun, Plugin: t.Plugin, Page: t.Route, Attributes: map[string]string{
		"graph_id": t.GraphID, "trigger": t.Trigger, attrDuration: milliseconds(t.Duration), "result": string(t.Status),
		"steps": strconv.FormatInt(t.StepsExecuted, 10),
	}}
	if t.FailingStep != "" {
		e.Attributes["failing_step"] = t.FailingStep
	}
	c.s.noted = append(c.s.noted, e)
}

func milliseconds(d time.Duration) string { return strconv.FormatInt(d.Milliseconds(), 10) }

// viewedPage records a page the first time it is on top after another one, with
// the route the person came from. How long it stays is not known here: most
// sessions end with the person hanging up.
func (c *Conversation) viewedPage() {
	top := c.s.top()
	if top == nil || c.s.handedOff != nil {
		c.state.Seen = ""
		return
	}
	seen := strconv.Itoa(len(c.s.pages)) + " " + top.model.id
	if seen == c.state.Seen {
		return
	}
	c.s.noted = append(c.s.noted, Event{
		Name: eventScreenView, Plugin: top.model.plugin.key, Page: top.model.route, Attributes: map[string]string{"source_route": c.state.From},
	})
	c.state.Seen, c.state.From = seen, top.model.route
}

// levelOf is how loud a problem is logged. A page that reads the data of a
// person nobody has named yet is refused each time it is shown: that is how an
// app looks before its sign-in, and no sign of a fault.
func (s *Session) levelOf(code plxerr.Code) slog.Level {
	if code == plxerr.DataUnauthorised && !s.authenticated {
		return slog.LevelDebug
	}
	return slog.LevelWarn
}
