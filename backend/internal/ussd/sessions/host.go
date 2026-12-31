// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"encoding/json"
	"errors"
	"log/slog"
	"strconv"
	"strings"
	"sync/atomic"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrun"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/profiles"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/telemetry"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

// Profiles keeps the language and the consent of a person (USSD-018,
// CHN-021); profiles.Store implements it.
type Profiles interface {
	// Load returns the zero Profile for a person who was never asked.
	Load(ctx context.Context, at profiles.Scope) (textrt.Profile, error)
	Save(ctx context.Context, at profiles.Scope, p textrt.Profile) error
}

// People knows who calls and what the institution says about them (USSD-020).
type People interface {
	// Open returns the person of a step under the rules of its release.
	// Challenges opens the challenge of a transaction they approve.
	Open(ctx context.Context, s Step, c session.Challenges) (*session.Identity, error)
}

// Calls reach the customers' APIs and functions through the gateway for one
// session (CHN-019, CHN-025); upstream.Host implements it.
type Calls interface {
	Call(ctx context.Context, c textrt.Call) (textrt.Response, error)
	Invoke(ctx context.Context, i textrt.Invocation) (json.RawMessage, error)
	session.Challenges
	ContentChallenge(ctx context.Context, t textrt.Transaction) (id string, challenge []byte, err error)
}

// Messages sends SMS (CHN-027).
type Messages interface {
	// SendTemplate sends a template of a plugin.
	SendTemplate(ctx context.Context, s Step, m textrt.TemplateSMS) error
	// SendText sends the caller a text of the session itself, such as a
	// result that took too long. The same key is one message.
	SendText(ctx context.Context, s Step, text, key string) error
}

// Parts are what a session reaches outside itself. Only NewID is required: a
// call to a part that is not there is refused with PLX-8033, so a process
// without it still shows every page that does not need it.
type Parts struct {
	Profiles Profiles
	People   People
	// Upstream returns what makes the calls of a session.
	Upstream func(s upstream.Session) (Calls, error)
	Messages Messages
	// Telemetry takes the events of the sessions (CHN-022).
	Telemetry *telemetry.Exporter
	// Stores returns the user-data store of the person (CHN-015).
	Stores func(ctx context.Context, s Step) (textrt.Store, error)
	// Acted remembers that a person answered a screen of an app, for the pushes
	// that may then ask for their PIN (USSD-029); push.Service has it.
	Acted func(ctx context.Context, at push.Scope, number string) error
	// Endings knows whose running sessions the application has ended; nil when
	// none can be (USSD-020).
	Endings Endings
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
	index index
	now   func() time.Time
	log   *slog.Logger
}

// Host returns the host of one step.
func (h hosts) Host(ctx context.Context, s textchan.Scope) (textrt.Host, error) {
	c, ok := callerOf(ctx)
	if !ok {
		return nil, errors.New("sessions: a step without its caller")
	}
	c.within(s)
	return &host{hosts: h, caller: c}, nil
}

// host is what one step reaches.
type host struct {
	hosts

	caller *caller
	// ids counts the identifiers of the step.
	ids atomic.Int64
}

var (
	_ textrt.Host        = (*host)(nil)
	_ textrt.ProfileHost = (*host)(nil)
	_ textrt.SealingHost = (*host)(nil)
	_ textrun.Traced     = (*host)(nil)
)

// Profile returns what the person chose before.
func (h *host) Profile() textrt.ProfileStore { return h }

// calls returns what makes the calls of the session.
func (h *host) calls() (Calls, error) {
	if h.parts.Upstream == nil {
		return nil, notAvailable("calls")
	}
	s := h.caller.at()
	x := upstream.Session{ID: s.Session, AppID: s.App, EnvironmentID: s.Environment, Channel: registry.ChannelUSSD, Limits: s.Limits}
	if h.parts.People != nil {
		x.Evidence = h.evidence
	}
	return h.parts.Upstream(x)
}

// Call passes a request on to the gateway. A transaction the gateway refused
// did not happen, so it does not count for the person's day (USSD-025).
func (h *host) Call(ctx context.Context, c textrt.Call) (textrt.Response, error) {
	calls, err := h.calls()
	if err != nil {
		return textrt.Response{}, err
	}
	out, err := calls.Call(ctx, c)
	if code, refused := plxerr.CodeOf(err); refused && c.Approval != nil && refusal(code) {
		h.withdraw(ctx, c.Approval.ChallengeID)
	}
	return out, err //nolint:wrapcheck // a domain error
}

// Challenge opens the challenge of a transaction for the person's identity.
func (h *host) Challenge(ctx context.Context, t textrt.Transaction) (string, error) {
	calls, err := h.calls()
	if err != nil {
		return "", err
	}
	return calls.Challenge(ctx, t) //nolint:wrapcheck // a domain error
}

// Invoke passes a call of a function on.
func (h *host) Invoke(ctx context.Context, i textrt.Invocation) (json.RawMessage, error) {
	calls, err := h.calls()
	if err != nil {
		return nil, err
	}
	return calls.Invoke(ctx, i) //nolint:wrapcheck // a domain error
}

// Store returns the user data of the person.
func (h *host) Store() textrt.Store { return &store{host: h} }

// SendSMS sends a template.
func (h *host) SendSMS(ctx context.Context, m textrt.TemplateSMS) error {
	if h.parts.Messages == nil {
		return notAvailable("SMS")
	}
	return h.parts.Messages.SendTemplate(ctx, h.caller.at(), m) //nolint:wrapcheck // a domain error
}

// Now is the clock of the session.
func (h *host) Now() time.Time { return h.now() }

// NewID returns an identifier, the same ones in the same order when the step is
// run again.
func (h *host) NewID() string {
	s := h.caller.at()
	return h.index.identifier(h.caller.entry.Seed, s.Session, s.Step, strconv.FormatInt(h.ids.Add(1), 10))
}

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
	step, err := s.host.owner(ctx)
	if err != nil {
		return nil, err
	}
	open, err := s.host.parts.Stores(ctx, step)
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
	if !ok {
		return errors.New("sessions: a result without its caller")
	}
	step := c.at()
	if step.Number == "" {
		return errors.New("sessions: the number of the person is not known")
	}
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
