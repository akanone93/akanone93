// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package session protects what a person does in one text session (USSD-020 to
// USSD-026, CHN-021, ADR-0126, ADR-0127).
//
// A text channel has no device to trust. What stands in for one is the number
// the operator passes and the PIN the institution verifies, and this package is
// where both are put to use: it asks the institution who calls, seals each PIN
// and counts it before anybody checks it, keeps the end-user token to its
// session and runtime, and lets a sensitive action through only when the SIM
// did not just change, the app's risk limits allow it and, where the security
// configuration asks for one, an approved exception covers it.
//
// It fails closed. Without the shared cache no PIN is checked and no sensitive
// action runs, because neither could be counted; an answer that cannot be
// audited is no answer. Only the identification at the start gives way: a menu
// opens for somebody unknown.
//
// The gateway checks again what it can check itself, such as the token's
// signature, the institution's approval and the exceptions. Nothing here is a
// promise the gateway takes on trust.
//
// The number, the PIN and the token leave the package only on the way to the
// institution, the operator and the gateway: no error, log line, cache entry or
// audit record holds one, and the types that do print nothing of it.
//
// An Identity belongs to one step of one session and is safe for concurrent use.
package session

import (
	"context"
	"crypto/ecdh"
	"errors"
	"log/slog"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// Delegate is the institution's auth delegate; *delegate.Client is one.
type Delegate interface {
	Identify(ctx context.Context, from delegate.Caller) (delegate.Identified, error)
	Verify(ctx context.Context, from delegate.Caller, v delegate.Verification) (delegate.Verified, error)
	SetConsent(ctx context.Context, from delegate.Caller, granted bool) error
}

// App names an app in an environment.
type App struct{ Organization, App, Environment string }

// SealingKey is the institution's current public key for PINs.
type SealingKey struct {
	ID  string
	Key *ecdh.PublicKey
}

// Registry reads what an app has registered. Its errors hold no secret.
type Registry interface {
	SealingKey(ctx context.Context, app App) (SealingKey, error)
	// Exceptions returns the approved exceptions that are not revoked.
	Exceptions(ctx context.Context, app App) ([]Exception, error)
	RiskLimits(ctx context.Context, app App) ([]RiskLimit, error)
}

// SIM answers when the SIM of a number last changed. An adapter.Adapter is one;
// an error of any kind counts as no answer.
type SIM interface {
	SIMSwap(ctx context.Context, msisdn string) (adapter.SIMSwap, error)
}

// Cache is what the counters need of the shared cache. They must be the same
// for every instance, or parallel sessions would each get attempts of their own.
type Cache interface {
	Get(ctx context.Context, key string) ([]byte, bool, error)
	Delete(ctx context.Context, key string) error
	cache.Swapper
}

// Challenges opens the challenge an approval is good for, once, at the gateway
// (SEC-028).
type Challenges interface {
	Challenge(ctx context.Context, t textrt.Transaction) (id string, err error)
}

// InApp tells whether the person has approved an action in the registered app at
// AL2 (USSD-028).
type InApp interface {
	Approved(ctx context.Context, a Action) (bool, error)
}

// Sealer closes and opens a session's own state with the session key of the app
// (CHN-012), so that the token never lies in the cache in clear.
type Sealer interface {
	Seal(plain []byte) ([]byte, error)
	Open(sealed []byte) ([]byte, error)
}

// Values are the security settings in force; seccfg.Values are.
type Values interface {
	Get(k settings.Key) settings.Value
}

// Deps are what an Identity works with. Everything but InApp is required.
type Deps struct {
	Delegate   Delegate
	Registry   Registry
	SIM        SIM
	Cache      Cache
	Auditor    Auditor
	Challenges Challenges
	// InApp is nil where the channel has no approval in the registered app;
	// what needs one is then refused.
	InApp    InApp
	Sealer   Sealer
	Settings Values
	// ProofKey is the RFC 7638 thumbprint of the key this runtime signs its
	// gateway calls with. Tokens are bound to it (USSD-022).
	ProofKey string
	// IdentifyWait is how long the first screen may wait for the institution. It
	// is a part of ussd.apiBudget (LIM-001).
	IdentifyWait time.Duration
	Now          func() time.Time
	Logger       *slog.Logger
}

func (d Deps) check() error {
	for _, part := range []struct {
		name    string
		missing bool
	}{
		{"delegate", d.Delegate == nil},
		{"registry", d.Registry == nil},
		{"SIM", d.SIM == nil},
		{"cache", d.Cache == nil},
		{"auditor", d.Auditor == nil},
		{"challenges", d.Challenges == nil},
		{"sealer", d.Sealer == nil},
		{"settings", d.Settings == nil},
		{"proof key", d.ProofKey == ""},
		{"wait for the institution", d.IdentifyWait <= 0},
		{"clock", d.Now == nil},
		{"logger", d.Logger == nil},
	} {
		if part.missing {
			return errors.New("session: no " + part.name)
		}
	}
	return nil
}

// Scope is whose session it is. The number comes from an authenticated gateway
// connection, never from the person (USSD-020).
type Scope struct {
	hidden

	Organization, App, Environment string
	// EnvironmentKey is the environment's key, such as `production`: what the
	// institution knows it by. Environment is the identifier Plux uses.
	EnvironmentKey string
	// Session is the engine's own name of the session.
	Session string
	// MSISDN is the number in E.164, and NumberHash its keyed hash for this app,
	// which is all that is counted, logged and audited (USSD-038).
	MSISDN, NumberHash string
	Channel            string
	// Locale is the session's language and Network the operator's code; either
	// may be empty.
	Locale, Network string
	// Start is the word of the institution's own gateway that the number has
	// dialled, or empty.
	Start string
}

func (s Scope) check() error {
	for _, v := range []string{s.Organization, s.App, s.Environment, s.EnvironmentKey, s.Session, s.MSISDN, s.NumberHash, s.Channel} {
		if v == "" {
			return errors.New("session: the scope is not complete")
		}
	}
	return nil
}

func (s Scope) app() App {
	return App{Organization: s.Organization, App: s.App, Environment: s.Environment}
}

// Identity is what is known and allowed of the person in one session.
type Identity struct {
	hidden

	deps Deps
	// scope and state are pointers because fmt does not call the methods of a
	// value in an unexported field; it prints the address here.
	scope *Scope
	rules rules
	pins  counter
	days  counter

	// mu guards what follows. It is not held while anybody is asked.
	mu    sync.Mutex
	state *state
	// user is the user context. It is in the runtime's own snapshot after the
	// first step, so it is not in the state.
	user *userContext
	// inApp says that an action of this step was approved in the app.
	inApp bool
	// reserved has the day's counter of each action that was let through.
	reserved map[string]reservation
}

// New returns the identity of a session that begins. Restore continues one.
func New(d Deps, s Scope) (*Identity, error) {
	if err := d.check(); err != nil {
		return nil, err
	}
	if err := s.check(); err != nil {
		return nil, err
	}
	r, err := rulesOf(d.Settings)
	if err != nil {
		return nil, err
	}
	return &Identity{
		deps: d, scope: &s, rules: r, pins: counter{d.Cache}, days: counter{d.Cache},
		state: &state{}, user: &userContext{}, reserved: map[string]reservation{},
	}, nil
}

// rules are the settings this package applies.
type rules struct {
	attempts              int64
	lockout, token, block time.Duration
	unknown               string
	exceptionOnly         bool
	inApp                 bool
}

// The values of the enum settings (schema/security/settings.json).
const (
	unknownAllow, unknownLimits, unknownDeny = "allow", "limits", "deny"
	channelAllowed, channelExceptionOnly     = "allowed", "exceptionOnly"
	inAppRequired                            = "required"
)

// rulesOf reads the settings. A value it does not know is an error: guessing
// could only loosen one.
func rulesOf(v Values) (rules, error) {
	seconds := func(k settings.Key) time.Duration { return time.Duration(v.Get(k).Int()) * time.Second }
	r := rules{
		attempts: v.Get(settings.UssdPinMaxAttempts).Int(),
		lockout:  seconds(settings.UssdPinLockoutSeconds),
		token:    seconds(settings.UssdSessionTokenLifetime),
		block:    time.Duration(v.Get(settings.UssdSimSwapBlockHours).Int()) * time.Hour,
		unknown:  v.Get(settings.UssdSimSwapUnknown).Text(),
		inApp:    v.Get(settings.UssdInAppApproval).Text() == inAppRequired,
	}
	channel := v.Get(settings.UssdChannel).Text()
	r.exceptionOnly = channel == channelExceptionOnly
	known := r.unknown == unknownAllow || r.unknown == unknownLimits || r.unknown == unknownDeny
	if r.attempts <= 0 || r.lockout <= 0 || r.token <= 0 || r.block <= 0 || !known || (channel != channelAllowed && !r.exceptionOnly) {
		return rules{}, errors.New("session: the security settings of the channel are not complete")
	}
	return r, nil
}

func (i *Identity) caller() delegate.Caller {
	return delegate.Caller{
		App: i.scope.App, Environment: i.scope.EnvironmentKey, Channel: i.scope.Channel, Session: i.scope.Session,
		MSISDN: i.scope.MSISDN, Locale: i.scope.Locale, Network: i.scope.Network, Start: i.scope.Start,
	}
}

// cleanupTime is how long what must not be left undone may take after the
// person's own time is over.
const cleanupTime = 2 * time.Second

// detached is the context of what has to happen also when the person is gone:
// recording a failure, and giving back what was reserved.
func detached(ctx context.Context) (context.Context, context.CancelFunc) {
	return context.WithTimeout(context.WithoutCancel(ctx), cleanupTime)
}
