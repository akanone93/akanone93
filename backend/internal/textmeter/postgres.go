// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textmeter

import (
	"context"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// batchesKept is how long the identifier of a batch is remembered, far longer
// than a batch is retried in a healthy installation.
const batchesKept = 7 * 24 * time.Hour

// Postgres keeps the counts.
type Postgres struct {
	db  *storage.DB
	now func() time.Time
}

// NewPostgres returns the store.
func NewPostgres(db *storage.DB, now func() time.Time) *Postgres { return &Postgres{db: db, now: now} }

// Add implements Store.
func (p *Postgres) Add(ctx context.Context, organization, batch string, rows []Row) error {
	org, err := storage.UUID(organization)
	if err != nil {
		return plxerr.New(plxerr.InvalidFormat, "the organisation identifier is not valid")
	}
	id, err := storage.UUID(batch)
	if err != nil {
		return plxerr.New(plxerr.InvalidFormat, "the batch identifier is not valid")
	}
	err = p.db.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		n, err := q.ClaimUsageBatch(ctx, dbgen.ClaimUsageBatchParams{OrganizationID: org, ID: id})
		if err != nil || n == 0 {
			return err //nolint:wrapcheck // wrapped below
		}
		for _, r := range rows {
			app, err := storage.UUID(r.App)
			if err != nil {
				return plxerr.New(plxerr.InvalidFormat, "the app identifier is not valid")
			}
			env, err := storage.UUID(r.Environment)
			if err != nil {
				return plxerr.New(plxerr.InvalidFormat, "the environment identifier is not valid")
			}
			if err := q.AddUsage(ctx, dbgen.AddUsageParams{
				OrganizationID: org, AppID: app, EnvironmentID: env, Channel: r.Channel,
				Day: pgtype.Date{Time: r.Day, Valid: true}, Sessions: r.Sessions, Screens: r.Screens,
				Pushes: r.Pushes, SmsSegments: r.Segments,
			}); err != nil {
				return err //nolint:wrapcheck // wrapped below
			}
		}
		return q.PurgeUsageBatches(ctx, dbgen.PurgeUsageBatchesParams{OrganizationID: org, Before: storage.Timestamp(p.now().Add(-batchesKept))}) //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return fmt.Errorf("textmeter: add the counts: %w", err)
	}
	return nil
}

// Usage returns the counts of an organisation, or of one of its apps, from the
// day of from to the day of to, both included, at most limit rows. Environment
// is the environment's name (CHN-030).
func (p *Postgres) Usage(ctx context.Context, who auth.Principal, appID string, from, to time.Time, limit int) ([]Row, error) {
	if err := who.Authorize(auth.USSDView); appID == "" && err != nil {
		return nil, fmt.Errorf("textmeter: %w", err)
	}
	var app pgtype.UUID
	if appID != "" {
		if err := who.AuthorizeApp(auth.USSDView, appID); err != nil {
			return nil, fmt.Errorf("textmeter: %w", err)
		}
		var err error
		if app, err = storage.UUID(appID); err != nil {
			return nil, plxerr.New(plxerr.InvalidFormat, "the app identifier is not valid")
		}
	}
	org, err := storage.UUID(who.OrganizationID)
	if err != nil {
		return nil, plxerr.New(plxerr.InvalidFormat, "the organisation identifier is not valid")
	}
	if to.Before(from) {
		return nil, plxerr.New(plxerr.InvalidFormat, "the range ends before it starts")
	}
	var out []Row
	err = p.db.InTx(ctx, storage.Tenant{OrganizationID: who.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := dbgen.New(tx).ListUsage(ctx, dbgen.ListUsageParams{
			OrganizationID: org, AppID: app, FromDay: pgtype.Date{Time: from, Valid: true},
			ToDay: pgtype.Date{Time: to, Valid: true}, RowLimit: int32(limit + 1), //nolint:gosec // bounded by api.pageSize
		})
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		if len(rows) > limit {
			return plxerr.New(plxerr.LimitExceeded, "the range holds more than %d rows; choose fewer days or one app", limit)
		}
		for _, r := range rows {
			out = append(out, Row{
				Key: Key{Organization: who.OrganizationID, App: storage.ID(r.AppID), Environment: r.Environment, Channel: r.Channel},
				Day: r.Day.Time, Counts: Counts{r.Sessions, r.Screens, r.Pushes, r.SmsSegments},
			})
		}
		return nil
	})
	if err != nil {
		return nil, fmt.Errorf("textmeter: read the counts: %w", err)
	}
	return out, nil
}
