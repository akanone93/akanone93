// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"os"

	"github.com/jackc/pgx/v5"
	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
	"github.com/nightCode42/plux3/backend/internal/ussd/operators"
	"github.com/nightCode42/plux3/backend/internal/ussd/profiles"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions/parts"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions/people"
	"github.com/nightCode42/plux3/backend/internal/ussd/upstream"
)

// ussdEngine is what answers the sessions of an enrolled server runtime: the
// connections to the operators, the releases of the apps and the sessions on
// them. It runs below the role: it starts before the first session and stops
// after the last.
type ussdEngine struct {
	watch     *runtimeWatch
	operators *operators.Set
	sessions  *sessions.Handler
	sender    *messaging.Sender
	pushes    *push.Sender
	releases  *release.Releases
	records   *ussdTelemetry

	background
}

// ussdBase is what every part of the engine is built from.
type ussdBase struct {
	db       *storage.DB
	runtime  *serverRuntime
	client   *release.Client
	keys     *release.ChannelKeys
	releases *release.Releases
	log      *audit.Log
	ids      interface{ New() (string, error) }
	limits   limits.Set
	metrics  prometheus.Registerer
	instance string
}

// buildUSSDEngine puts the engine of the runtime together. It uses the
// runtime's keys, so it fails when they cannot be used, and calls no other role.
func (s *Server) buildUSSDEngine(db *storage.DB, r *serverRuntime, routes *routing.Resolver, reg prometheus.Registerer) (*ussdEngine, error) {
	ctx, cancel := context.WithTimeout(context.Background(), runtimeKeysTimeout)
	defer cancel()
	b, err := s.ussdBase(db, r, reg)
	if err != nil {
		return nil, err
	}
	e := &ussdEngine{watch: &runtimeWatch{client: b.client, runtime: r, log: s.log.With("component", "ussd-runtime")}}
	if e.releases, err = s.ussdReleases(b); err != nil {
		return nil, err
	}
	b.releases = e.releases
	e.operators, err = operators.New(operators.Options{
		DB: db, Secrets: b.keys, Limits: b.limits, AllowSimulator: s.cfg.USSD.AllowSimulator,
		Instance: b.instance, Log: s.log.With("component", "ussd-operators"),
	})
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	if e.records, err = s.ussdRecords(b, s.analytics); err != nil {
		return nil, err
	}
	e.sender, err = messaging.NewSender(messaging.SenderOptions{
		DB: db, Keys: b.keys, Adapters: e.operators, Sent: e.records.smsSent, Log: s.log.With("component", "sms"),
	})
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	shared, ok := s.cache.(textchan.Cache)
	if !ok {
		return nil, errors.New("server: ussd: the cache cannot keep sessions")
	}
	with, err := s.ussdParts(ctx, b, e.operators, shared)
	if err != nil {
		return nil, err
	}
	with.Telemetry = e.records.exporter
	index, err := r.indexKey(ctx)
	if err != nil {
		return nil, err
	}
	e.sessions, err = sessions.New(sessions.Options{
		Routes: routes, Releases: e.releases, Cache: shared, Keys: b.keys, IndexKey: index, Parts: with, Limits: b.limits, LimitsOf: b.releases.Limits,
		Connection: e.operators.Connection, Reports: e.sender, Log: s.log.With("component", "ussd-sessions"), Registerer: reg,
	})
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	e.pushes, err = push.NewSender(push.SenderOptions{
		DB: db, Keys: b.keys, Consents: profiles.PushConsents{}, Adapters: e.operators, Sessions: e.sessions,
		Sent: e.records.pushSent, Log: s.log.With("component", "ussd-push"),
	})
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	return e, nil
}

// ussdBase opens the way to the api role and what comes from there.
func (s *Server) ussdBase(db *storage.DB, r *serverRuntime, reg prometheus.Registerer) (ussdBase, error) {
	ids := NewIDs()
	b := ussdBase{db: db, runtime: r, log: audit.NewLog(ids, nil), ids: ids, limits: s.limits, metrics: reg}
	var err error
	if b.client, err = release.NewClient(release.ClientOptions{
		HTTP: r.http, BaseURL: r.apiURL, RuntimeID: r.id, Prover: syncProver{r}, Limits: s.limits,
	}); err != nil {
		return ussdBase{}, fmt.Errorf("server: ussd: %w", err)
	}
	if b.keys, err = release.NewChannelKeys(b.client, r.keys); err != nil {
		return ussdBase{}, fmt.Errorf("server: ussd: %w", err)
	}
	if b.instance, err = os.Hostname(); err != nil || b.instance == "" {
		if b.instance, err = ids.New(); err != nil {
			return ussdBase{}, fmt.Errorf("server: ussd: %w", err)
		}
	}
	return b, nil
}

// ussdReleases are the releases of the apps the runtime serves.
func (s *Server) ussdReleases(b ussdBase) (*release.Releases, error) {
	roots, err := trustedRoots(s.cfg.USSD.TrustedRoots)
	if err != nil {
		return nil, err
	}
	out, err := release.New(release.Options{
		Client: b.client, Keys: b.runtime.keys, Limits: b.limits, Features: runtimeFeatures(),
		Roots: roots, RequireRoots: s.cfg.USSD.RequireTrustedRoots,
		Log: s.log.With("component", "ussd-releases"), Registerer: b.metrics,
	})
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	return out, nil
}

// ussdParts are what a session reaches outside itself. The user of the role
// cannot read what an organisation or an app has lowered; the limits in force
// for an app come from the api role, with its environments (LIM-002).
func (s *Server) ussdParts(ctx context.Context, b ussdBase, ops *operators.Set, shared textchan.Cache) (sessions.Parts, error) {
	fail := func(err error) (sessions.Parts, error) { return sessions.Parts{}, fmt.Errorf("server: ussd: %w", err) }
	remembered, err := profiles.New(b.db, b.keys, nil)
	if err != nil {
		return fail(err)
	}
	calls, err := upstream.NewClient(upstream.ClientOptions{
		HTTP: b.runtime.http, GatewayURL: b.runtime.gatewayURL, APIURL: b.runtime.apiURL, RuntimeID: b.runtime.id,
		Prover: sessionProver{b.runtime}, Limits: b.limits,
	})
	if err != nil {
		return fail(err)
	}
	persons, err := s.ussdPeople(ctx, b, ops, shared, calls)
	if err != nil {
		return sessions.Parts{}, err
	}
	ofApp := parts.Limits(b.limits)
	hosted, err := userdata.New(userdata.Options{DB: b.db, Keys: b.keys, Limits: ofApp})
	if err != nil {
		return fail(err)
	}
	stores, err := parts.Stores(hosted, persons.Storage, ofApp)
	if err != nil {
		return fail(err)
	}
	messages, err := messaging.New(messaging.Options{
		DB: b.db, Audit: b.log, IDs: b.ids, Counter: s.cache, Keys: b.keys, AnyRecipient: parts.AnyRecipient,
		Limits: func(_ context.Context, _ pgx.Tx, at messaging.Scope) (limits.Set, error) {
			return b.releases.Limits(at.Organization, at.App, at.Environment), nil
		},
	})
	if err != nil {
		return fail(err)
	}
	pushes, err := push.New(push.Options{
		DB: b.db, Audit: b.log, IDs: b.ids, Keys: b.keys, Consents: profiles.PushConsents{},
		Limits: func(_ context.Context, _ pgx.Tx, at push.Scope) (limits.Set, error) {
			return b.releases.Limits(at.Organization, at.App, at.Environment), nil
		},
	})
	if err != nil {
		return fail(err)
	}
	marks, err := ussdMarks(s.cache, b.keys.NumberHash, b.limits)
	if err != nil {
		return sessions.Parts{}, err
	}
	return sessions.Parts{
		Acted: pushes.Acted, Endings: marks, Profiles: remembered, People: persons, Messages: parts.NewMessages(messages), Stores: stores,
		Upstream: func(x upstream.Session) (sessions.Calls, error) {
			host, err := calls.Session(x)
			if err != nil {
				return nil, err //nolint:wrapcheck // it names what failed
			}
			return host, nil
		},
		NewID: func() string {
			id, err := b.ids.New()
			if err != nil {
				// Only the clock can fail it, and any unique text names a record.
				return rand.Text()
			}
			return id
		},
	}, nil
}

// ussdPeople knows who calls. An approval in the registered app (USSD-028) has
// no way to a session yet, so a transaction that needs one is refused.
func (s *Server) ussdPeople(ctx context.Context, b ussdBase, ops *operators.Set, shared textchan.Cache, calls *upstream.Client) (*people.People, error) {
	reader, err := registry.NewReader(b.db, nil)
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	proof, err := b.runtime.thumbprint(ctx)
	if err != nil {
		return nil, err
	}
	out, err := people.New(people.Options{
		Registry: reader, Keys: b.keys, Functions: calls, SIM: ops.SIMSwap, Cache: shared, Auditor: parts.NewAuditor(b.db, b.log),
		Policy: s.institutions, ProofKey: proof, Limits: b.limits, Log: s.log.With("component", "ussd-people"),
	})
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	return out, nil
}

// Name identifies the component.
func (*ussdEngine) Name() string { return "ussd-engine" }

// Start begins to follow the releases and to write what the sessions tell.
func (e *ussdEngine) Start(ctx context.Context) error {
	e.run(ctx, e.releases.Run, e.records.export, e.records.count)
	return nil
}

// Stop finishes what the last sessions began and withdraws what this instance
// says about its connections. The role has stopped before.
func (e *ussdEngine) Stop(ctx context.Context) error {
	return errors.Join(e.sessions.Drain(ctx), e.operators.Close(ctx), e.stop(ctx))
}
