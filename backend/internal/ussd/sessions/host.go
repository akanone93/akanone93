// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"encoding/json"
	"errors"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// Profiles keeps the language and the consent of a person (USSD-018,
// CHN-021).
type Profiles interface {
	// Load returns the zero Profile for a person who was never asked.
	Load(ctx context.Context, s Step) (textrt.Profile, error)
	Save(ctx context.Context, s Step, p textrt.Profile) error
}

// Upstream reaches the customers' APIs and functions through the gateway
// (CHN-019, CHN-025).
type Upstream interface {
	Call(ctx context.Context, s Step, c textrt.Call) (textrt.Response, error)
	Invoke(ctx context.Context, s Step, i textrt.Invocation) (json.RawMessage, error)
}

// Messages sends SMS (CHN-027).
type Messages interface {
	// SendTemplate sends a template of a plugin.
	SendTemplate(ctx context.Context, s Step, m textrt.TemplateSMS) error
	// SendText sends the caller a text of the session itself, such as a
	// result that took too long. The same key is one message.
	SendText(ctx context.Context, s Step, text, key string) error
}

// Telemetry takes the events of the sessions (CHN-022).
type Telemetry interface {
	Emit(ctx context.Context, s Step, e textrt.Event)
}

// Parts are what a session reaches outside itself. Only NewID is required: a
// call to a part that is not there is refused with PLX-8033, so a process
// without it still shows every page that does not need it.
type Parts struct {
	Profiles  Profiles
	Upstream  Upstream
	Messages  Messages
	Telemetry Telemetry
	// Stores returns the user-data store of the person (CHN-015).
	Stores func(ctx context.Context, s Step) (textrt.Store, error)
	// NewID returns an identifier for a new record.
	NewID func() string
}

func (p Parts) check() error {
	if p.NewID == nil {
		return errors.New("sessions: a source of identifiers is required")
	}
	return nil
}

// notAvailable is the refusal of a part this process does not have.
func notAvailable(what string) error {
	return plxerr.New(plxerr.PreconditionFailed, "this server does not offer %s to text sessions", what)
}

// hosts makes the host of each step from the parts.
type hosts struct {
	parts Parts
	now   func() time.Time
}

// Host returns the host of one step.
func (h hosts) Host(ctx context.Context, s textchan.Scope) (textrt.Host, error) {
	c, ok := callerOf(ctx)
	if !ok {
		return nil, errors.New("sessions: a step without its caller")
	}
	step := c.step
	step.Scope = s
	return &host{parts: h.parts, step: step, now: h.now, profile: c.profile}, nil
}

// host is what one step reaches.
type host struct {
	parts   Parts
	step    Step
	now     func() time.Time
	profile *profile
}

var (
	_ textrt.Host        = (*host)(nil)
	_ textrt.ProfileHost = (*host)(nil)
)

// Profile returns what the person chose before.
func (h *host) Profile() textrt.ProfileStore { return h.profile }

// Call passes a request on to the gateway.
func (h *host) Call(ctx context.Context, c textrt.Call) (textrt.Response, error) {
	if h.parts.Upstream == nil {
		return textrt.Response{}, notAvailable("calls")
	}
	return h.parts.Upstream.Call(ctx, h.step, c) //nolint:wrapcheck // a domain error
}

// Invoke passes a call of a function on.
func (h *host) Invoke(ctx context.Context, i textrt.Invocation) (json.RawMessage, error) {
	if h.parts.Upstream == nil {
		return nil, notAvailable("functions")
	}
	return h.parts.Upstream.Invoke(ctx, h.step, i) //nolint:wrapcheck // a domain error
}

// Store returns the user data of the person.
func (h *host) Store() textrt.Store { return &store{host: h} }

// SendSMS sends a template.
func (h *host) SendSMS(ctx context.Context, m textrt.TemplateSMS) error {
	if h.parts.Messages == nil {
		return notAvailable("SMS")
	}
	return h.parts.Messages.SendTemplate(ctx, h.step, m) //nolint:wrapcheck // a domain error
}

// VerifyPIN is refused: this process knows no institution.
func (*host) VerifyPIN(context.Context, string) (textrt.Identity, error) {
	return textrt.Identity{}, notAvailable("sign-in")
}

// Approve is refused as VerifyPIN is.
func (*host) Approve(context.Context, textrt.Transaction, string) (textrt.Approval, error) {
	return textrt.Approval{}, notAvailable("approvals")
}

// Emit records an event.
func (h *host) Emit(ctx context.Context, e textrt.Event) {
	if h.parts.Telemetry != nil {
		h.parts.Telemetry.Emit(ctx, h.step, e)
	}
}

// Now is the clock of the session.
func (h *host) Now() time.Time { return h.now() }

// NewID returns an identifier.
func (h *host) NewID() string { return h.parts.NewID() }

// store opens the user data of the person when a page first asks for it:
// most steps never do.
type store struct {
	host *host
	open textrt.Store
}

func (s *store) opened(ctx context.Context) (textrt.Store, error) {
	if s.open != nil {
		return s.open, nil
	}
	if s.host.parts.Stores == nil {
		return nil, notAvailable("user data")
	}
	open, err := s.host.parts.Stores(ctx, s.host.step)
	if err != nil {
		return nil, err
	}
	s.open = open
	return open, nil
}

// Get returns a record.
func (s *store) Get(ctx context.Context, collection, key string) (textrt.Record, error) {
	open, err := s.opened(ctx)
	if err != nil {
		return textrt.Record{}, err
	}
	return open.Get(ctx, collection, key) //nolint:wrapcheck // a domain error
}

// Put writes a record.
func (s *store) Put(ctx context.Context, collection string, r textrt.Record) (int64, error) {
	open, err := s.opened(ctx)
	if err != nil {
		return 0, err
	}
	return open.Put(ctx, collection, r) //nolint:wrapcheck // a domain error
}

// Delete removes a record.
func (s *store) Delete(ctx context.Context, collection, key string, version int64) error {
	open, err := s.opened(ctx)
	if err != nil {
		return err
	}
	return open.Delete(ctx, collection, key, version) //nolint:wrapcheck // a domain error
}

// List returns records in the order of their keys.
func (s *store) List(ctx context.Context, collection, after string, limit int) ([]textrt.Record, error) {
	open, err := s.opened(ctx)
	if err != nil {
		return nil, err
	}
	return open.List(ctx, collection, after, limit) //nolint:wrapcheck // a domain error
}

// results sends what a person learns after their session (USSD-019,
// CHN-020).
type results struct {
	parts Parts
}

// Send sends the text of a screen to the caller.
func (r results) Send(ctx context.Context, result textchan.Result) error {
	c, ok := callerOf(ctx)
	if !ok || c.step.Number == "" {
		return errors.New("sessions: the number of the person is not known")
	}
	step := c.step
	step.Organization, step.App, step.Environment = result.Organization, result.App, result.Environment
	if r.parts.Messages == nil {
		return notAvailable("SMS")
	}
	var lines []string
	for _, line := range append([]string{result.Screen.Title, result.Screen.Error}, blocks(result)...) {
		if line = strings.TrimSpace(line); line != "" {
			lines = append(lines, line)
		}
	}
	return r.parts.Messages.SendText(ctx, step, strings.Join(lines, "\n"), "session-"+r.parts.NewID()) //nolint:wrapcheck // a domain error
}

func blocks(result textchan.Result) []string {
	out := make([]string, 0, len(result.Screen.Body))
	for _, b := range result.Screen.Body {
		out = append(out, b.Text)
	}
	return out
}
