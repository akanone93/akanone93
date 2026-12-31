// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrun"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/render"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// Routes finds what a dial opens; routing.Resolver implements it.
type Routes interface {
	Resolve(ctx context.Context, d routing.Dial) (routing.Target, error)
	Settings(ctx context.Context, app routing.AppRef) (routing.Settings, error)
}

// Keys are the keys of the apps; release.ChannelKeys implements it.
type Keys interface {
	textchan.Keys
	// NumberHash is the pseudonym of a number in an app (USSD-038).
	NumberHash(ctx context.Context, organization, app, number string) (string, error)
}

// Connection is what a session needs to know of the connection it came
// through.
type Connection struct {
	// Limits are what the operator's profile lowers the budgets to.
	Limits adapter.Limits
	// Region is the country the connection is for, or empty.
	Region string
	// Own is set for the institution's own gateway.
	Own OwnGateway
}

// OwnGateway says that a connection leads to a gateway of the institution that
// takes secrets itself (ADR-0146).
type OwnGateway struct {
	Secrets bool
	// Purpose and Application tie a challenge to one use and one application,
	// where the application computes it again (docs/reference/confirmation.md).
	Purpose, Application string
}

// Reports takes the operators' word on sent messages; messaging.Sender
// implements it.
type Reports interface {
	Report(ctx context.Context, adapterID string, r adapter.DeliveryReport) error
}

// Options is what a Handler works with. All but LimitsOf, MaxRunning, Connection,
// Reports, Now, Log and Registerer are required.
type Options struct {
	Routes Routes
	// Releases are what the apps serve; release.Releases implements it.
	Releases textrun.Releases
	// Cache is shared by all instances of the deployment.
	Cache textchan.Cache
	Keys  Keys
	// IndexKey names the sessions in the cache, 32 bytes that all instances
	// of the deployment have and nobody else: the identifier a gateway gives
	// a session can be the caller's number.
	IndexKey []byte
	Parts    Parts
	// Limits are those of the installation. They hold until the app of a
	// session is known.
	Limits limits.Set
	// LimitsOf returns the limits in force for an app, which its administrators
	// may have lowered (LIM-002). It is asked with every event, so it must not
	// block; release.Releases has it. Nil when no app has limits of its own.
	LimitsOf func(organization, app, environment string) limits.Set
	// MaxRunning is how many events this process answers at once before it
	// turns new sessions away. Zero is what one short code may bring in the
	// response budget.
	MaxRunning int
	// Connection describes a running connection by its identifier; nil when
	// none lowers a budget.
	Connection func(id string) Connection
	// Reports takes delivery reports; nil refuses them.
	Reports Reports
	Now     func() time.Time
	// Log receives no personal data.
	Log        *slog.Logger
	Registerer prometheus.Registerer
}

// Handler answers the events of every adapter. It is safe for concurrent use
// and keeps no session.
type Handler struct {
	o       Options
	engine  *textchan.Engine
	channel textchan.Channel
	index   index
	guard   *guard
	metrics *metrics
	log     *slog.Logger
	// controls are the switches this process has reported.
	controls controls
}

var _ adapter.Handler = (*Handler)(nil)

// New returns a handler.
func New(o Options) (*Handler, error) {
	if o.Routes == nil || o.Releases == nil || o.Cache == nil || o.Keys == nil || o.Limits.IsZero() || len(o.IndexKey) != indexKeySize {
		return nil, errors.New("sessions: routes, releases, a cache, keys, an index key and limits are required")
	}
	if err := o.Parts.check(); err != nil {
		return nil, err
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
	if o.Connection == nil {
		o.Connection = func(string) Connection { return Connection{} }
	}
	if o.LimitsOf == nil {
		o.LimitsOf = func(string, string, string) limits.Set { return o.Limits }
	}
	ussd, ok := registry.LookupChannel(registry.ChannelUSSD)
	if !ok {
		return nil, errors.New("sessions: the registry has no USSD channel")
	}
	x, err := newIndex(o.Cache, o.IndexKey)
	if err != nil {
		return nil, err
	}
	g := newGuard(o, x)
	m, err := newMetrics(o.Registerer, g)
	if err != nil {
		return nil, err
	}
	executor, err := newOpening(o)
	if err != nil {
		return nil, err
	}
	channel := render.New(ussd)
	engine, err := textchan.New(textchan.Options{
		Channel: channel, Executor: executor, Cache: o.Cache, Keys: o.Keys, Hosts: hosts{o.Parts, x, o.Now, o.Log},
		Results: results{o.Parts}, Limits: o.Limits, Now: o.Now, Log: o.Log, Registerer: o.Registerer,
	})
	if err != nil {
		return nil, fmt.Errorf("sessions: %w", err)
	}
	return &Handler{
		o: o, engine: engine, channel: channel, guard: g, metrics: m, log: o.Log, index: x, controls: controls{last: map[routing.AppRef]uint64{}},
	}, nil
}

// Drain waits until no step is running and every run that goes on without
// its person has reported. The caller stops the adapters first.
func (h *Handler) Drain(ctx context.Context) error {
	return h.engine.Drain(ctx) //nolint:wrapcheck // the engine names itself
}

// HandleUSSD answers an event. The person gets a screen also when something
// fails; what failed is logged by its code. There is no error, because an
// adapter would show its neutral text for one.
func (h *Handler) HandleUSSD(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
	started := h.o.Now()
	h.guard.running.Add(1)
	defer h.guard.running.Add(-1)
	v := &visit{handler: h, event: e, connection: h.o.Connection(e.Adapter), code: unknownCode}
	text, outcome := v.answer(ctx)
	h.metrics.count(e.Adapter, v.code, outcome)
	if e.Kind == adapter.EventBegin || e.Kind == adapter.EventContinue {
		h.metrics.answered.Observe(h.o.Now().Sub(started).Seconds())
	}
	reply := adapter.Reply{Text: text.Body, End: text.End}
	if text.Encoding == encodingUCS2 {
		reply.Encoding = adapter.EncodingUCS2
	}
	if s := text.Secret; s != nil {
		reply.Secret = &adapter.SecretPage{Content: s.Content, Language: s.Language, Release: s.Release, Challenge: s.Challenge, Nonce: s.Nonce, ID: s.ID}
	}
	return reply, nil
}

// HandleDelivery passes on what became of an SMS (USSD-030).
func (h *Handler) HandleDelivery(ctx context.Context, r adapter.DeliveryReport) error {
	if h.o.Reports == nil {
		return plxerr.New(plxerr.PreconditionFailed, "this process takes no delivery reports")
	}
	return h.o.Reports.Report(ctx, r.Adapter, r) //nolint:wrapcheck // a domain error
}

// The names of the encodings in the channel's registry entry.
const (
	encodingGSM7 = "gsm7"
	encodingUCS2 = "ucs2"
)

// budgetOf is the budget of a screen under the limits in force and those of an
// operator (USSD-016).
func budgetOf(set limits.Set, l adapter.Limits) textchan.Budget {
	lower := func(k limits.Key, own int) int {
		if most := int(set.Get(k)); own <= 0 || own > most {
			return most
		}
		return own
	}
	return textchan.Budget{
		Chars: map[string]int{
			encodingGSM7: lower(limits.UssdScreenCharsGsm, l.CharsGSM7),
			encodingUCS2: lower(limits.UssdScreenCharsUnicode, l.CharsUCS2),
		},
		Items: int(set.Get(limits.UssdMenuItemsPerScreen)),
	}
}

// logFailure logs a failure by its code, or by the type of its cause when it
// has none: the words of an error may quote what was typed (SEC-092).
func (h *Handler) logFailure(ctx context.Context, what string, e adapter.Event, err error) {
	h.log.WarnContext(ctx, what, "adapter", e.Adapter, "code", describe(err))
}

// describe names an error without its words.
func describe(err error) string {
	if code, ok := plxerr.CodeOf(err); ok {
		return code.String()
	}
	for cause := errors.Unwrap(err); cause != nil; cause = errors.Unwrap(err) {
		err = cause
	}
	return fmt.Sprintf("%T", err)
}
