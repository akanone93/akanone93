// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package people opens the identity of the person of a text session: it puts
// what an app has registered, its auth delegate, the institution's keys and
// the exceptions in force, together with the rules of the release the session
// runs on (USSD-020 to USSD-028).
//
// It decides nothing about a person. That is package identity/session, and
// what it returns is good for one step.
package people

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	channels "github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

// Registry is what the apps have registered; registry.Reader implements it.
type Registry interface {
	AuthDelegate(ctx context.Context, app, environment string) (d registry.ServiceDelegate, ok bool, err error)
	StorageDelegate(ctx context.Context, app, environment string) (d registry.ServiceDelegate, ok bool, err error)
	SealingKey(ctx context.Context, app, environment string) (registry.SealingKey, error)
	Exceptions(ctx context.Context, app, environment string) ([]registry.ActiveException, error)
}

// Keys are the keys of the apps and the secrets of their delegates;
// release.ChannelKeys implements it.
type Keys interface {
	SessionKey(ctx context.Context, organization, app string) (key []byte, id string, err error)
	OpenKey(ctx context.Context, organization, app, id string) ([]byte, error)
	ConnectionSecrets(ctx context.Context, kind runtimepb.ConnectionKind, id string) (secrets map[string]string, version int64, err error)
}

// Options is what People works with. All but InApp, Policy, Now and Log are
// required.
type Options struct {
	Registry Registry
	Keys     Keys
	// Functions reaches the delegates that are Plux Functions. The api role
	// runs them, so the runtime needs no way to the function runner.
	Functions *upstream.Client
	// SIM asks the operator behind a connection when a SIM changed.
	SIM func(ctx context.Context, adapterID, msisdn string) (adapter.SIMSwap, error)
	// Cache is shared by all instances of the deployment: it has the counters
	// of wrong PINs and of the day.
	Cache   session.Cache
	Auditor session.Auditor
	// InApp asks for the approval in the registered app; nil has none.
	InApp session.InApp
	// Policy says which addresses a delegate may have.
	Policy httpx.Policy
	// ProofKey is the thumbprint of the key the runtime proves its calls with.
	ProofKey string
	// Limits hold for a step that brings none.
	Limits limits.Set
	Now    func() time.Time
	Log    *slog.Logger
}

// People implements sessions.People. It is safe for concurrent use.
type People struct {
	o Options

	mu sync.Mutex
	// lines are the delegates that were dialled, by their identifiers.
	lines map[string]line
}

var _ sessions.People = (*People)(nil)

// line is the connection to a delegate. It is made anew when the delegate or
// its secret has changed, or a limit it was made with.
type line struct {
	version   int64
	bounds    bounds
	transport delegate.Transport
}

// bounds are the limits a connection is made with.
type bounds struct{ timeout, reply int64 }

// boundsOf returns the limits registry.Dial and registry.DialStorage take.
func boundsOf(kind runtimepb.ConnectionKind, set limits.Set) bounds {
	if kind == runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE {
		return bounds{timeout: set.Get(limits.UserDataDelegateTimeout), reply: set.Get(limits.UserDataDelegateResponseBytes)}
	}
	return bounds{timeout: set.Get(limits.UssdAPIBudget), reply: set.Get(limits.UssdDelegateResponseBytes)}
}

// linesKept bounds the memory; one that was dropped is made again.
const linesKept = 1024

// New returns the people of a deployment.
func New(o Options) (*People, error) {
	if o.Registry == nil || o.Keys == nil || o.Functions == nil || o.SIM == nil || o.Cache == nil || o.Auditor == nil || o.ProofKey == "" || o.Limits.IsZero() {
		return nil, errors.New("people: a registry, keys, the way to functions, the operators, a cache, an auditor, a proof key and limits are required")
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	if o.Log == nil {
		o.Log = slog.New(slog.DiscardHandler)
	}
	return &People{o: o, lines: map[string]line{}}, nil
}

// Open returns the person of a step, under the rules of the release that
// serves the session.
func (p *People) Open(ctx context.Context, s sessions.Step, c session.Challenges) (*session.Identity, error) {
	if s.Serving == nil {
		return nil, errors.New("people: a step without its release")
	}
	seal, err := p.sealer(ctx, s)
	if err != nil {
		return nil, err
	}
	calls, err := p.delegate(ctx, s)
	if err != nil {
		return nil, err
	}
	d := session.Deps{
		Delegate: calls, Registry: registered{from: p.o.Registry, serving: s.Serving}, SIM: operator{ask: p.o.SIM, adapter: s.Adapter},
		Cache: p.o.Cache, Auditor: p.o.Auditor, Challenges: c, InApp: p.o.InApp, Sealer: seal, Settings: values{s.Serving.Settings},
		ProofKey: p.o.ProofKey, IdentifyWait: wait(p.limits(s)), Now: p.o.Now, Logger: p.o.Log,
	}
	out, err := session.New(d, session.Scope{
		Organization: s.Organization, App: s.App, Environment: s.Environment, EnvironmentKey: s.Serving.Environment, Session: s.Session,
		MSISDN: s.Number, NumberHash: s.Person, Channel: channels.ChannelUSSD, Network: s.Network, Start: s.Start,
	})
	if err != nil {
		return nil, fmt.Errorf("people: %w", err)
	}
	return out, nil
}

// identifyShare is the part of the budget of the customers' APIs that the
// question who calls may take. The first page needs the rest.
const identifyShare = 3

// wait is how long the first screen waits for the institution.
func wait(set limits.Set) time.Duration {
	return time.Duration(set.Get(limits.UssdAPIBudget)) * time.Millisecond / identifyShare
}

// limits are those in force for the app of a step (LIM-002).
func (p *People) limits(s sessions.Step) limits.Set {
	if s.Limits.IsZero() {
		return p.o.Limits
	}
	return s.Limits
}

// delegate returns the auth delegate of the app of a step. An app without one
// knows nobody, and still has its rules and its exceptions.
func (p *People) delegate(ctx context.Context, s sessions.Step) (session.Delegate, error) {
	d, ok, err := p.o.Registry.AuthDelegate(ctx, s.App, s.Environment)
	if err != nil {
		return nil, fmt.Errorf("people: read the auth delegate: %w", err)
	}
	if !ok {
		return nobody{why: "the app has no auth delegate in service"}, nil
	}
	transport, err := p.reach(ctx, s, d, runtimepb.ConnectionKind_CONNECTION_KIND_AUTH_DELEGATE)
	if err != nil {
		// The person is told that the institution does not answer; what is
		// wrong with the connection is for the operator of the server.
		p.o.Log.WarnContext(ctx, "an auth delegate cannot be called", "delegate", d.ID, "error", err.Error())
		return nobody{why: "the auth delegate cannot be called"}, nil
	}
	out, err := delegate.New(delegate.Config{
		Transport:        transport,
		MaxTokenLifetime: time.Duration(values{s.Serving.Settings}.Get(settings.UssdSessionTokenLifetime).Int()) * time.Second,
		MaxReplyBytes:    p.limits(s).Get(limits.UssdDelegateResponseBytes),
	})
	if err != nil {
		return nil, fmt.Errorf("people: %w", err)
	}
	return out, nil
}

// Storage returns the storage delegate of the app of a step, where its
// institution keeps the user data (CHN-017). PLX-5600 when it has none that can
// be called.
func (p *People) Storage(ctx context.Context, s sessions.Step) (userdata.Delegate, error) {
	d, ok, err := p.o.Registry.StorageDelegate(ctx, s.App, s.Environment)
	if err != nil {
		return userdata.Delegate{}, fmt.Errorf("people: read the storage delegate: %w", err)
	}
	if !ok || s.Serving == nil {
		return userdata.Delegate{}, plxerr.New(plxerr.UserDataDelegateFailed, "the app has no storage delegate in service that this server can call")
	}
	transport, err := p.reach(ctx, s, d, runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE)
	if err != nil {
		return userdata.Delegate{}, plxerr.Wrap(plxerr.UserDataDelegateFailed, err, "the storage delegate cannot be called")
	}
	return userdata.Delegate{EnvironmentID: s.Environment, App: s.App, Environment: s.Serving.Environment, Transport: transport}, nil
}

// reach returns the way to a delegate, whichever kind it is. A function has no
// connection to keep: the api role finds it anew at each call.
func (p *People) reach(ctx context.Context, s sessions.Step, d registry.ServiceDelegate, kind runtimepb.ConnectionKind) (delegate.Transport, error) {
	switch d.Transport {
	case registry.TransportHTTPS:
		return p.line(ctx, d, kind, p.limits(s))
	case registry.TransportFunction:
		host, err := p.o.Functions.Session(upstream.Session{
			ID: s.Session, AppID: s.App, EnvironmentID: s.Environment, Channel: channels.ChannelUSSD, Limits: p.limits(s),
		})
		if err != nil {
			return nil, fmt.Errorf("people: %w", err)
		}
		if kind == runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE {
			return host.StorageDelegate(), nil
		}
		return host.AuthDelegate(), nil
	default:
		return nil, errors.New("people: a delegate of an unknown kind")
	}
}

// line returns the connection to a delegate that is an endpoint. No error of it
// holds a secret.
func (p *People) line(ctx context.Context, d registry.ServiceDelegate, kind runtimepb.ConnectionKind, set limits.Set) (delegate.Transport, error) {
	p.mu.Lock()
	known, ok := p.lines[d.ID]
	p.mu.Unlock()
	in := boundsOf(kind, set)
	if ok && known.version == d.Version && known.bounds == in {
		return known.transport, nil
	}
	var clientKey string
	if d.ClientCertificate != "" {
		secrets, _, err := p.o.Keys.ConnectionSecrets(ctx, kind, d.ID)
		if err != nil {
			return nil, fmt.Errorf("people: fetch the secret of the delegate: %w", err)
		}
		clientKey = secrets[registry.SecretClientKey]
	}
	dial := registry.Dial
	if kind == runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE {
		dial = registry.DialStorage
	}
	transport, err := dial(d.Endpoint, d.ServerRoots, d.ClientCertificate, clientKey, registry.PolicyFor(p.o.Policy, d.AllowPrivate), set)
	if err != nil {
		return nil, fmt.Errorf("people: %w", err)
	}
	p.mu.Lock()
	defer p.mu.Unlock()
	if len(p.lines) >= linesKept {
		clear(p.lines)
	}
	p.lines[d.ID] = line{version: d.Version, bounds: in, transport: transport}
	return transport, nil
}

// nobody is the delegate of an app that has none that can be called.
type nobody struct{ why string }

func (n nobody) refuse() error { return plxerr.New(plxerr.AuthDelegateFailed, "%s", n.why) }

// Identify knows nobody, which is no failure: the pages that need no sign-in
// are open to everybody.
func (nobody) Identify(context.Context, delegate.Caller) (delegate.Identified, error) {
	return delegate.Identified{}, nil
}

// Verify is refused.
func (n nobody) Verify(context.Context, delegate.Caller, delegate.Verification) (delegate.Verified, error) {
	return delegate.Verified{}, n.refuse()
}

// SetConsent is refused.
func (n nobody) SetConsent(context.Context, delegate.Caller, bool) error { return n.refuse() }

// operator asks the operator a session came through.
type operator struct {
	ask     func(ctx context.Context, adapterID, msisdn string) (adapter.SIMSwap, error)
	adapter string
}

// SIMSwap asks when the SIM of a number changed. A connection that cannot be
// asked is an operator that does not say, and not a question that failed.
func (o operator) SIMSwap(ctx context.Context, msisdn string) (adapter.SIMSwap, error) {
	out, err := o.ask(ctx, o.adapter, msisdn)
	if code, _ := plxerr.CodeOf(err); code == plxerr.AdapterCapabilityMissing {
		return adapter.SIMSwap{}, nil
	}
	return out, err
}

// values are the security settings of a release.
type values struct{ from release.Settings }

// Get returns a setting. One the registry lacks is the zero Value, which the
// rules of an identity refuse.
func (v values) Get(k settings.Key) settings.Value {
	out, _ := v.from.Get(k)
	return out
}

// registered is the registry as an identity asks it.
type registered struct {
	from    Registry
	serving *release.Serving
}

// SealingKey returns the institution's key for PINs.
func (r registered) SealingKey(ctx context.Context, a session.App) (session.SealingKey, error) {
	k, err := r.from.SealingKey(ctx, a.App, a.Environment)
	if err != nil {
		return session.SealingKey{}, err //nolint:wrapcheck // a domain error
	}
	return session.SealingKey{ID: k.ID, Key: k.Key}, nil
}

// Exceptions returns the exceptions in force.
func (r registered) Exceptions(ctx context.Context, a session.App) ([]session.Exception, error) {
	all, err := r.from.Exceptions(ctx, a.App, a.Environment)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	out := make([]session.Exception, len(all))
	for i, e := range all {
		factors := make([]session.Factor, len(e.Factors))
		for n, f := range e.Factors {
			factors[n] = session.Factor(f)
		}
		out[i] = session.Exception{
			ID: e.ID, Channel: string(e.Channel), Guards: e.Guards, Factors: factors,
			AcceptUnknownSIM: e.AcceptUnknownSIMSwap, ExpiresAt: e.ExpiresAt,
		}
	}
	return out, nil
}

// RiskLimits returns the limits of the release the session runs on.
func (r registered) RiskLimits(context.Context, session.App) ([]session.RiskLimit, error) {
	all := r.serving.Release.RiskLimits()
	out := make([]session.RiskLimit, len(all))
	for i, l := range all {
		out[i] = riskLimit(l)
	}
	return out, nil
}

func riskLimit(l textrt.RiskLimit) session.RiskLimit {
	return session.RiskLimit{
		DataSource: l.DataSource, Operation: l.Operation, Currency: l.Currency, MaxAmount: l.MaxAmount, PerDay: l.PerDay,
		MaxAmountUnverifiedSIM: l.MaxAmountUnverifiedSIM, InAppApproval: l.InAppApproval,
	}
}
