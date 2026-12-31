// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package ending lets the application of an institution end the running USSD
// sessions of a person: after a stolen phone, a new PIN or a closed account
// (USSD-020, CR-0007).
//
// The API writes a mark for the person into the cache, and the ussd role looks
// for it with every reply. A session that began before the mark ends there; one
// that is dialled later is not touched, and the application itself decides whom
// it lets in.
//
// Invariants:
//   - A mark is found by the keyed hash of the number in its app. No number is
//     in the cache, a log, an audit entry or an error.
//   - A mark lives longer than any session it can end.
//   - A session whose mark cannot be read does not go on.
package ending

import (
	"context"
	"errors"
	"fmt"
	"strconv"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl/phone"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Cache is what the package needs of the cache that all processes share.
type Cache interface {
	Get(ctx context.Context, key string) ([]byte, bool, error)
	Set(ctx context.Context, key string, value []byte, ttl time.Duration) error
}

// Hash returns the pseudonym of a number in an app.
type Hash func(ctx context.Context, organization, app, number string) (string, error)

// Marks reads and writes the marks. It is safe for concurrent use.
type Marks struct {
	cache Cache
	hash  Hash
	keep  time.Duration
	now   func() time.Time
}

// NewMarks returns the marks. A session is forgotten when nothing happened in it
// for the lifetime, so a mark that lives twice as long meets every session.
func NewMarks(cache Cache, hash Hash, lifetime time.Duration, now func() time.Time) (*Marks, error) {
	if cache == nil || hash == nil || lifetime <= 0 {
		return nil, errors.New("ending: a cache, a hash and the lifetime of a session are required")
	}
	if now == nil {
		now = time.Now
	}
	return &Marks{cache: cache, hash: hash, keep: 2 * lifetime, now: now}, nil
}

// Person names a person in an environment of an app. A session keeps it, so that
// the hash is made once.
func (m *Marks) Person(ctx context.Context, organization, app, environment, number string) (string, error) {
	hash, err := m.hash(ctx, organization, app, number)
	if err != nil {
		return "", fmt.Errorf("ending: the pseudonym of the person: %w", err)
	}
	return environment + ":" + hash, nil
}

func key(person string) string { return "ussd-ended:" + person }

// Ended reports whether the sessions a person had at that time were ended.
func (m *Marks) Ended(ctx context.Context, person string, began time.Time) (bool, error) {
	raw, found, err := m.cache.Get(ctx, key(person))
	if err != nil || !found {
		return false, unavailable(err)
	}
	at, err := strconv.ParseInt(string(raw), 10, 64)
	if err != nil {
		return false, unavailable(errors.New("the mark is not a time"))
	}
	return began.UnixMilli() <= at, nil
}

func (m *Marks) mark(ctx context.Context, person string) error {
	return unavailable(m.cache.Set(ctx, key(person), strconv.AppendInt(nil, m.now().UnixMilli(), 10), m.keep))
}

func unavailable(err error) error {
	if err == nil {
		return nil
	}
	return plxerr.Wrap(plxerr.TextSessionStateUnavailable, err, "the ends of sessions cannot be read or written")
}

// Service is the operation of the API.
type Service struct {
	db    *storage.DB
	audit *audit.Log
	marks *Marks
}

// New returns the service.
func New(db *storage.DB, log *audit.Log, marks *Marks) (*Service, error) {
	if db == nil || log == nil || marks == nil {
		return nil, errors.New("ending: a database, an audit log and the marks are required")
	}
	return &Service{db: db, audit: log, marks: marks}, nil
}

// End ends the sessions that the person with a number has in an environment of an
// app. It says nothing about whether there was one. It needs ussd.sessions.end.
func (s *Service) End(ctx context.Context, p auth.Principal, app, environment, number string) error {
	if err := p.AuthorizeEnvironment(auth.USSDSessionsEnd, app, environment); err != nil {
		return fmt.Errorf("ending: %w", err)
	}
	canonical, ok := phone.E164(number, "")
	if !ok {
		return plxerr.New(plxerr.InvalidFormat, "the number is not in the form of E.164")
	}
	missing := plxerr.New(plxerr.ResourceNotFound, "no such app or environment")
	id, err := storage.UUID(app)
	if err != nil {
		return missing
	}
	var person string
	err = s.db.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if _, err := q.GetApp(ctx, id); err != nil {
			return found(err, missing)
		}
		env, err := q.GetEnvironmentByKey(ctx, dbgen.GetEnvironmentByKeyParams{AppID: id, Key: environment})
		if err != nil {
			return found(err, missing)
		}
		if person, err = s.marks.Person(ctx, p.OrganizationID, app, storage.ID(env.ID), canonical); err != nil {
			return err
		}
		if _, err := s.audit.Append(ctx, tx, audit.Entry{
			OrganizationID: p.OrganizationID, Actor: p.Actor(), Action: audit.USSDSessionsEnded, TargetKind: "app", TargetID: app,
			Detail: environment + ": the sessions of one person",
		}); err != nil {
			return fmt.Errorf("ending: %w", err)
		}
		return nil
	})
	if err != nil {
		return err //nolint:wrapcheck // named above, or by the storage
	}
	return s.marks.mark(ctx, person)
}

func found(err, missing error) error {
	if errors.Is(err, pgx.ErrNoRows) {
		return missing
	}
	return fmt.Errorf("ending: find the environment: %w", err)
}
