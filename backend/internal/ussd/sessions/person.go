// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"sync"
	"sync/atomic"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/profiles"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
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
	// Own is what the connection says of the institution's own gateway.
	Own OwnGateway
	// Start is that gateway's word that the number has dialled.
	Start string
	// User is the institution's identifier of the person, for the user-data
	// store; empty when it does not know them.
	User string
	// Limits are those in force for the app (LIM-002).
	Limits limits.Set
	// Serving is the release the step runs on; nil before it was found.
	Serving *release.Serving
}

// String keeps the person out of every formatted value (SEC-092).
func (Step) String() string { return "a step of a text session" }

// GoString keeps the same out of %#v.
func (s Step) GoString() string { return s.String() }

// caller is who the event is from. It travels in the context, beside the
// engine, which knows the person by their hash only: what the engine keeps
// must not hold a number.
type caller struct {
	// profile is read once for a dial.
	profile *profile

	mu   sync.Mutex
	step Step
	// identity is the person under the rules of a release, once somebody
	// asked for them.
	identity *session.Identity
	rules    *release.Serving
	// entry is the place of the session in the index, under name.
	entry *entry
	name  string

	// seen is the page of the screen the step came to, and asked says that it
	// asks for a PIN or another secret.
	seen  atomic.Pointer[textrt.Place]
	asked atomic.Bool

	// recorded is the name of the session in the telemetry.
	recorded string
	held     held
}

// at returns the step as it is now.
func (c *caller) at() Step {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.step
}

// language is the one the person chose, or empty.
func (c *caller) language(ctx context.Context) string {
	known, _ := c.profile.load(ctx)
	return known.Locale
}

// within puts in what the engine knows of the step.
func (c *caller) within(s textchan.Scope) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.step.Scope = s
}

type callerKey struct{}

// callerOf returns the caller of the event that is being answered. The runs
// that outlive it still have it.
func callerOf(ctx context.Context) (*caller, bool) {
	c, ok := ctx.Value(callerKey{}).(*caller)
	return c, ok
}

// Current returns the step ctx belongs to, for a part that is not handed it.
func Current(ctx context.Context) (Step, bool) {
	c, ok := callerOf(ctx)
	if !ok {
		return Step{}, false
	}
	return c.at(), true
}

// person names the caller by the hash their app has for them (USSD-038).
func (v *visit) person(ctx context.Context, known *entry) (context.Context, *caller, error) {
	app := known.App
	step := Step{
		Scope:  textchan.Scope{Organization: app.Organization, App: app.App, Environment: app.Environment},
		Number: v.event.MSISDN, Adapter: v.event.Adapter, Network: v.event.Network, Region: v.connection.Region,
		Limits: v.limits, Own: v.connection.Own, Start: known.Start,
	}
	if step.Number == "" {
		step.Number = known.Number
	}
	if step.Number != "" {
		hash, err := v.handler.o.Keys.NumberHash(ctx, app.Organization, app.App, step.Number)
		if err != nil {
			return ctx, nil, err //nolint:wrapcheck // logged by its code
		}
		step.Person = hash
	}
	c := &caller{step: step, entry: known, name: v.name, recorded: v.recorded(known), profile: &profile{store: v.handler.o.Parts.Profiles, at: profiles.Scope{
		Organization: app.Organization, App: app.App, Environment: app.Environment, Channel: registry.ChannelUSSD, Person: step.Person,
	}}}
	return context.WithValue(ctx, callerKey{}, c), c, nil
}

// profile is what the caller chose before, as the step sees it.
type profile struct {
	store Profiles
	at    profiles.Scope

	mu     sync.Mutex
	loaded bool
	value  textrt.Profile
	err    error
}

// load reads the profile the first time it is asked for. Without a store, and
// for a caller without a number, nobody has chosen anything.
func (p *profile) load(ctx context.Context) (textrt.Profile, error) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if !p.loaded && p.kept() {
		p.value, p.err = p.store.Load(ctx, p.at)
	}
	p.loaded = true
	return p.value, p.err
}

// kept says whether there is a place for what the person chooses.
func (p *profile) kept() bool { return p.store != nil && p.at.Person != "" }

// told takes over what the institution knows of the person's consent: it
// keeps their answer for every channel.
func (p *profile) told(c delegate.Consent) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if answer := consentOf(c); answer != textrt.ConsentUnknown {
		p.value.Consent, p.loaded = answer, true
	}
}

// save keeps what the person has chosen now. User is the institution's
// identifier of the person, or empty.
func (p *profile) save(ctx context.Context, next textrt.Profile, user string) error {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.loaded && p.err == nil && p.value == next {
		return nil
	}
	if p.kept() {
		at := p.at
		at.User = user
		if err := p.store.Save(ctx, at, next); err != nil {
			return err //nolint:wrapcheck // the store names itself
		}
	}
	p.value, p.err, p.loaded = next, nil, true
	return nil
}
