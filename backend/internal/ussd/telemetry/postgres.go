// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package telemetry

import (
	"context"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// debugKept is how long dev events wait to be read.
const debugKept = time.Hour

// Postgres keeps test numbers and dev events.
type Postgres struct {
	db  *storage.DB
	now func() time.Time
}

// NewPostgres returns the store.
func NewPostgres(db *storage.DB, now func() time.Time) *Postgres { return &Postgres{db: db, now: now} }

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

// IsTestNumber implements Dev.
func (p *Postgres) IsTestNumber(ctx context.Context, organization, app, environment, userHash string) (bool, error) {
	org, a, env, err := ids(organization, app, environment)
	if err != nil {
		return false, err
	}
	var out bool
	err = p.db.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		out, err = dbgen.New(tx).IsTestNumber(ctx, dbgen.IsTestNumberParams{
			OrganizationID: org, AppID: a, EnvironmentID: env, NumberHash: userHash, Now: storage.Timestamp(p.now()),
		})
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return false, fmt.Errorf("telemetry: %w", err)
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
