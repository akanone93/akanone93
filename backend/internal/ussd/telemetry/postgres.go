// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package telemetry

import (
	"context"
	"fmt"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// debugKept is how long dev events wait to be read.
const debugKept = time.Hour

// numbersKept is how long the test numbers of an app are used without asking
// again: every session of the app is looked up, and hardly any app has one.
const numbersKept = 5 * time.Second

// Postgres keeps test numbers and dev events.
type Postgres struct {
	db  *storage.DB
	now func() time.Time

	mu      sync.Mutex
	numbers map[app]testNumbers
}

// testNumbers are when the test numbers of an app end, by their hashes, as they
// were at a time.
type testNumbers struct {
	at   time.Time
	ends map[string]time.Time
}

// NewPostgres returns the store.
func NewPostgres(db *storage.DB, now func() time.Time) *Postgres {
	return &Postgres{db: db, now: now, numbers: map[app]testNumbers{}}
}

func ids(organization, app, environment string) (org, a, env pgtype.UUID, err error) {
	for _, p := range []struct {
		s  string
		to *pgtype.UUID
	}{{organization, &org}, {app, &a}, {environment, &env}} {
		if *p.to, err = storage.UUID(p.s); err != nil {
			return org, a, env, plxerr.New(plxerr.InvalidFormat, "an identifier of the session is not valid")
		}
	}
	return org, a, env, nil
}

// IsTestNumber implements Dev. A number that was added or removed a moment ago
// may not be known yet; one that has expired is.
func (p *Postgres) IsTestNumber(ctx context.Context, organization, appID, environment, userHash string) (bool, error) {
	at, now := app{organization, appID, environment}, p.now()
	p.mu.Lock()
	known, ok := p.numbers[at]
	p.mu.Unlock()
	if !ok || now.Sub(known.at) >= numbersKept {
		ends, err := p.testNumbers(ctx, at, now)
		if err != nil {
			return false, err
		}
		known = testNumbers{at: now, ends: ends}
		p.mu.Lock()
		p.numbers[at] = known
		p.mu.Unlock()
	}
	return now.Before(known.ends[userHash]), nil
}

func (p *Postgres) testNumbers(ctx context.Context, at app, now time.Time) (map[string]time.Time, error) {
	org, a, env, err := ids(at.organization, at.app, at.environment)
	if err != nil {
		return nil, err
	}
	out := map[string]time.Time{}
	err = p.db.InTx(ctx, storage.Tenant{OrganizationID: at.organization}, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := dbgen.New(tx).ListTestNumberHashes(ctx, dbgen.ListTestNumberHashesParams{
			OrganizationID: org, AppID: a, EnvironmentID: env, Now: storage.Timestamp(now),
		})
		for _, r := range rows {
			out[r.NumberHash] = storage.Time(r.ExpiresAt)
		}
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return nil, fmt.Errorf("telemetry: %w", err)
	}
	return out, nil
}

// WriteDebug implements Dev. It also removes events nobody read in time.
func (p *Postgres) WriteDebug(ctx context.Context, organization, app, environment string, events []DebugEvent) error {
	org, a, env, err := ids(organization, app, environment)
	if err != nil {
		return err
	}
	err = p.db.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if err := q.PurgeDebugEvents(ctx, dbgen.PurgeDebugEventsParams{OrganizationID: org, Before: storage.Timestamp(p.now().Add(-debugKept))}); err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		for _, e := range events {
			if err := q.InsertDebugEvent(ctx, dbgen.InsertDebugEventParams{
				OrganizationID: org, AppID: a, EnvironmentID: env, At: storage.Timestamp(e.Time), Event: e.Event,
			}); err != nil {
				return err //nolint:wrapcheck // wrapped below
			}
		}
		return nil
	})
	if err != nil {
		return fmt.Errorf("telemetry: %w", err)
	}
	return nil
}
