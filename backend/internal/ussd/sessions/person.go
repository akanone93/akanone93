// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"sync"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// Step is one step of a session, for the parts that serve it.
type Step struct {
	textchan.Scope

	// Number is the caller in E.164, from the operator. It is empty when the
	// gateway did not repeat it. It is personal data: a part passes it to the
	// operator or the institution and writes it nowhere.
	Number string
	// Adapter is the connection the session came through and Network the
	// operator's network, if it names one.
	Adapter, Network string
	// Region is the country of the short code, or empty.
	Region string
}

// String keeps the person out of every formatted value (SEC-092).
func (Step) String() string { return "a step of a text session" }

// GoString keeps the same out of %#v.
func (s Step) GoString() string { return s.String() }

// caller is who the event is from. It travels in the context, beside the
// engine, which knows the person by their hash only: what the engine keeps
// must not hold a number.
type caller struct {
	step Step
	hash string
	// profile is read once for a dial.
	profile *profile
}

type callerKey struct{}

// callerOf returns the caller of the event that is being answered. The runs
// that outlive it still have it.
func callerOf(ctx context.Context) (*caller, bool) {
	c, ok := ctx.Value(callerKey{}).(*caller)
	return c, ok
}

// Region returns the country of the short code of the session that ctx
// belongs to, for the rollouts of its app; empty when it is not known.
func Region(ctx context.Context) string {
	if c, ok := callerOf(ctx); ok {
		return c.step.Region
	}
	return ""
}

// person names the caller by the hash their app has for them (USSD-038).
func (v *visit) person(ctx context.Context, known *entry) (context.Context, *caller, error) {
	app := known.App
	c := &caller{step: Step{
		Scope:  textchan.Scope{Organization: app.Organization, App: app.App, Environment: app.Environment},
		Number: v.event.MSISDN, Adapter: v.event.Adapter, Network: v.event.Network, Region: v.connection.Region,
	}}
	if c.step.Number == "" {
		c.step.Number = known.Number
	}
	if c.step.Number != "" {
		hash, err := v.handler.o.Keys.NumberHash(ctx, app.Organization, app.App, c.step.Number)
		if err != nil {
			return ctx, nil, err //nolint:wrapcheck // logged by its code
		}
		c.hash, c.step.Person = hash, hash
	}
	c.profile = &profile{store: v.handler.o.Parts.Profiles, step: c.step}
	return context.WithValue(ctx, callerKey{}, c), c, nil
}

// profile is what the caller chose before, as the step sees it.
type profile struct {
	store Profiles
	step  Step

	mu     sync.Mutex
	loaded bool
	value  textrt.Profile
	err    error
}

// load reads the profile the first time it is asked for. Without a store, and
// for a caller without a number, nobody has chosen anything.
func (p *profile) load(ctx context.Context) (textrt.Profile, error) {
	if p.store == nil || p.step.Person == "" {
		return textrt.Profile{}, nil
	}
	p.mu.Lock()
	defer p.mu.Unlock()
	if !p.loaded {
		p.value, p.err = p.store.Load(ctx, p.step)
		p.loaded = true
	}
	return p.value, p.err
}

// Load returns the profile for the runtime.
func (p *profile) Load(ctx context.Context) (textrt.Profile, error) { return p.load(ctx) }

// Save keeps what the person has chosen now.
func (p *profile) Save(ctx context.Context, next textrt.Profile) error {
	if p.store == nil || p.step.Person == "" {
		return nil
	}
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.loaded && p.err == nil && p.value == next {
		return nil
	}
	if err := p.store.Save(ctx, p.step, next); err != nil {
		return err //nolint:wrapcheck // the store names itself
	}
	p.value, p.err, p.loaded = next, nil, true
	return nil
}
