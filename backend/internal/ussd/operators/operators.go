// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package operators keeps the connections to the operators that an instance of
// the ussd role runs as the database has them (USSD-002, USSD-010).
//
// The role asks a Set for its connections again and again. A connection whose
// version is the same stays as it is, sessions and all. One that has changed
// is built anew, with secrets fetched from the api role; while they cannot be
// had, the connection from before goes on.
package operators

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

const (
	// Poll is how often the role should ask a Set (USSD-010).
	Poll = 10 * time.Second
	// statusEvery is how often the status of a connection is written that has
	// not changed. A status older than two minutes counts as unknown.
	statusEvery = 45 * time.Second
	// statusKept is when the status of an instance that is gone is removed.
	statusKept = time.Hour
	// retryAfter is how long a version is left alone whose secrets were
	// delivered and of which nothing could be built. Every delivery is an
	// entry in the customer's audit log.
	retryAfter = time.Minute
)

// The problems of a connection that are not a code of Plux. A status holds
// one of them or a code and never a message (SEC-092).
const (
	problemNotConnected = "not-connected"
	problemNotBuilt     = "not-started"
	problemSimulator    = "simulator-off"
)

// Secrets fetches the secrets of a connection and the version they belong to;
// release.ChannelKeys implements it.
type Secrets interface {
	ConnectionSecrets(ctx context.Context, kind runtimepb.ConnectionKind, id string) (secrets map[string]string, version int64, err error)
}

// Options configures a Set.
type Options struct {
	// DB has the rights of the ussd role.
	DB      *storage.DB
	Secrets Secrets
	Limits  limits.Set
	// AllowSimulator runs connections of the kind simulator, which is for
	// installations without real customers.
	AllowSimulator bool
	// Policy says which addresses an installation lets a connection reach. The
	// private ones an operator has are added from its allowed networks.
	Policy httpx.Policy
	// Instance names this process in the status of its connections.
	Instance string
	Now      func() time.Time
	// Log receives no secret and no address.
	Log *slog.Logger
}

// Set is the connections this instance runs. It is safe for concurrent use.
type Set struct {
	o Options

	mu      sync.Mutex
	running map[string]*connection
}

var (
	_ ussd.Source        = (*Set)(nil)
	_ messaging.Adapters = (*Set)(nil)
	_ push.Adapters      = (*Set)(nil)
)

// connection is one of them. All but its status is fixed.
type connection struct {
	id      pgtype.UUID
	version int64
	kind    string
	// adapter is nil when it could not be built, and problem says why.
	adapter adapter.Adapter
	problem string
	// country is where the connection's callers are.
	country string
	own     sessions.OwnGateway
	// next is the version that could not take the place of this one, and
	// tried when it was tried.
	next  int64
	tried time.Time

	said   status
	saidAt time.Time
}

// status is what an instance says about a connection.
type status struct {
	ready   bool
	problem string
}

// New returns a Set that runs nothing yet.
func New(o Options) (*Set, error) {
	if o.DB == nil || o.Secrets == nil || o.Limits.IsZero() || o.Instance == "" {
		return nil, errors.New("operators: a database, secrets, limits and the name of the instance are required")
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	if o.Log == nil {
		o.Log = slog.New(slog.DiscardHandler)
	}
	return &Set{o: o, running: map[string]*connection{}}, nil
}

// Adapters returns the connections to run (ussd.Source) and writes the status
// of those that ran since the last call.
func (s *Set) Adapters(ctx context.Context) ([]ussd.Configured, error) {
	var rows []dbgen.ListEnabledUssdAdaptersRow
	if err := s.inScope(ctx, func(ctx context.Context, q *dbgen.Queries) (err error) {
		rows, err = q.ListEnabledUssdAdapters(ctx)
		return err //nolint:wrapcheck // wrapped below
	}); err != nil {
		return nil, fmt.Errorf("operators: read the connections: %w", err)
	}
	s.mu.Lock()
	before := s.running
	s.mu.Unlock()
	next := make(map[string]*connection, len(rows))
	var out []ussd.Configured
	for _, row := range rows {
		id := storage.ID(row.ID)
		c := s.connect(ctx, id, row, before[id])
		if c == nil {
			continue
		}
		next[id] = c
		if c.adapter != nil {
			out = append(out, ussd.Configured{ID: id, Kind: c.kind, Adapter: c.adapter})
		}
	}
	s.mu.Lock()
	s.running = next
	s.mu.Unlock()
	if err := s.report(ctx, next); err != nil {
		s.o.Log.WarnContext(ctx, "the status of the operators' connections could not be written", "cause", fmt.Sprintf("%T", errors.Unwrap(err)))
	}
	return out, nil
}

// connect returns the connection for a row: the one from before when nothing
// has changed, or nil when another runtime is to run it.
func (s *Set) connect(ctx context.Context, id string, row dbgen.ListEnabledUssdAdaptersRow, before *connection) *connection {
	now := s.o.Now()
	if before != nil {
		same := before.version == row.Version
		waits := (same || before.next == row.Version) && now.Sub(before.tried) < retryAfter
		if waits || same && before.adapter != nil {
			return before
		}
	}
	built, country, own, err := s.build(ctx, id, row)
	if err == nil {
		s.o.Log.InfoContext(ctx, "an operator's connection was set up", "adapter", id, "version", row.Version)
		return &connection{id: row.ID, version: row.Version, kind: row.Kind, adapter: built, country: country, own: own}
	}
	code, _ := plxerr.CodeOf(err)
	if code == plxerr.ServerRuntimeRefused && before == nil {
		// It belongs to an organisation this runtime does not serve, or the
		// runtime is not enrolled yet. The next call finds out.
		return nil
	}
	s.o.Log.WarnContext(ctx, "an operator's connection could not be set up", "adapter", id, "version", row.Version, "code", problemOf(err))
	failed := connection{id: row.ID, version: row.Version, kind: row.Kind, problem: problemOf(err)}
	if before != nil && before.adapter != nil {
		failed = *before
		failed.next = row.Version
	}
	if !errors.Is(err, errUndelivered) && !errors.Is(err, errSince) {
		failed.tried = now
	}
	return &failed
}

// problemOf names an error without its words.
func problemOf(err error) string {
	if errors.Is(err, errSimulator) {
		return problemSimulator
	}
	if code, ok := plxerr.CodeOf(err); ok {
		return code.String()
	}
	return problemNotBuilt
}

// status asks the connection how it is.
func (c *connection) status() status {
	if c.adapter == nil {
		return status{problem: c.problem}
	}
	if err := c.adapter.Ready(); err != nil {
		if code, ok := plxerr.CodeOf(err); ok {
			return status{problem: code.String()}
		}
		return status{problem: problemNotConnected}
	}
	return status{ready: true}
}

// report writes what has changed, and the rest often enough that it is
// believed (USSD-010).
func (s *Set) report(ctx context.Context, all map[string]*connection) error {
	now := s.o.Now()
	ids := make([]pgtype.UUID, 0, len(all))
	said := map[*connection]status{}
	for _, c := range all {
		ids = append(ids, c.id)
		if is := c.status(); is != c.said || now.Sub(c.saidAt) >= statusEvery {
			said[c] = is
		}
	}
	err := s.inScope(ctx, func(ctx context.Context, q *dbgen.Queries) error {
		for c, is := range said {
			if err := q.ReportUssdAdapterStatus(ctx, dbgen.ReportUssdAdapterStatusParams{
				AdapterID: c.id, Instance: s.o.Instance, Ready: is.ready, Problem: is.problem, At: storage.Timestamp(now),
			}); err != nil {
				return err //nolint:wrapcheck // wrapped below
			}
		}
		return q.ForgetUssdAdapterStatus(ctx, dbgen.ForgetUssdAdapterStatusParams{ //nolint:wrapcheck // wrapped below
			Instance: s.o.Instance, Running: ids, Before: storage.Timestamp(now.Add(-statusKept)),
		})
	})
	if err != nil {
		return fmt.Errorf("operators: write the status: %w", err)
	}
	for c, is := range said {
		c.said, c.saidAt = is, now
	}
	return nil
}

// Close withdraws the status of this instance, once the role has stopped.
func (s *Set) Close(ctx context.Context) error {
	s.mu.Lock()
	s.running = map[string]*connection{}
	s.mu.Unlock()
	return s.report(ctx, nil)
}

func (s *Set) inScope(ctx context.Context, f func(ctx context.Context, q *dbgen.Queries) error) error {
	return s.o.DB.InTx(ctx, storage.Tenant{Scope: storage.ScopeUSSD}, func(ctx context.Context, tx pgx.Tx) error { //nolint:wrapcheck // wrapped by the callers
		return f(ctx, dbgen.New(tx))
	})
}

// find returns a connection that is set up here.
func (s *Set) find(id string) (*connection, bool) {
	s.mu.Lock()
	defer s.mu.Unlock()
	c := s.running[id]
	return c, c != nil && c.adapter != nil
}

// Connection describes a connection to a session (sessions.Options).
func (s *Set) Connection(id string) sessions.Connection {
	c, ok := s.find(id)
	if !ok {
		return sessions.Connection{}
	}
	return sessions.Connection{Limits: c.adapter.Limits(), Region: c.country, Own: c.own}
}

// SendSMS sends through a connection (messaging.Adapters).
func (s *Set) SendSMS(ctx context.Context, id string, m adapter.SMS) (string, error) {
	c, ok := s.find(id)
	if !ok || c.adapter.Ready() != nil {
		return "", fmt.Errorf("operators: the connection is not ready: %w", messaging.ErrNotSent)
	}
	return c.adapter.SendSMS(ctx, m) //nolint:wrapcheck // the adapter's codes decide what becomes of the message
}

// Push starts a session through a connection (push.Adapters). Only a
// connection that was not asked is sure to have shown nothing: what an operator
// answered, or did not, says little about the phone.
func (s *Set) Push(ctx context.Context, id string, p adapter.Push) (string, error) {
	c, ok := s.find(id)
	if !ok || c.adapter.Ready() != nil {
		return "", fmt.Errorf("operators: the connection is not ready: %w", push.ErrNotSent)
	}
	return c.adapter.Push(ctx, p) //nolint:wrapcheck // the adapter's codes decide what becomes of the push
}

// SIMSwap asks the operator behind a connection when a SIM changed
// (USSD-024).
func (s *Set) SIMSwap(ctx context.Context, id, msisdn string) (adapter.SIMSwap, error) {
	c, ok := s.find(id)
	if !ok {
		return adapter.SIMSwap{}, adapter.Missing("SIM-swap queries") //nolint:wrapcheck // a new Plux error
	}
	return c.adapter.SIMSwap(ctx, msisdn) //nolint:wrapcheck // a domain error
}
