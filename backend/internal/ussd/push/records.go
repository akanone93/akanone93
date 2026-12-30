// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"context"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// The states of a push.
const (
	StateQueued = "queued"
	// StateSending is a push a sender has taken.
	StateSending = "sending"
	// StateSent is a push the operator has accepted.
	StateSent    = "sent"
	StateFailed  = "failed"
	StateExpired = "expired"
)

const (
	// sweepBatch is how many pushes one transaction of the sweep removes, so
	// that it holds no lock for long.
	sweepBatch = 1000
	// actionLife is how long the last action of a person is remembered. It is
	// far beyond the longest window ussdPushPinWindowSeconds allows and the
	// expiry a confirmation looks back, whatever the setting is.
	actionLife = 24 * time.Hour
)

// Record is what became of a push. It holds neither number nor parameters.
type Record struct {
	ID           string
	Use          Use
	Plugin, Page string
	PIN          bool
	State        string
	// Reason is a stable code or one of Plux's own words, for a push that did
	// not arrive.
	Reason               string
	CreatedAt, UpdatedAt time.Time
}

// List returns a page of the pushes of an environment, the newest first. It
// needs ussd.view.
func (s *Service) List(ctx context.Context, p auth.Principal, app, environment string, before storage.Cursor, size int32) ([]Record, error) {
	if err := p.AuthorizeEnvironment(auth.USSDView, app, environment); err != nil {
		return nil, fmt.Errorf("push: %w", err)
	}
	var out []Record
	err := s.inOrg(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error {
		env, err := find(ctx, tx, app, environment)
		if err != nil {
			return err
		}
		rows, err := dbgen.New(tx).ListUssdPushes(ctx, dbgen.ListUssdPushesParams{
			AppID: env.AppID, EnvironmentID: env.ID, BeforeID: before.BeforeID(), PageSize: size,
		})
		if err != nil {
			return fmt.Errorf("push: list the pushes: %w", err)
		}
		for _, r := range rows {
			out = append(out, Record{
				ID: storage.ID(r.ID), Use: Use(r.PushUse), Plugin: r.Plugin, Page: r.Page, PIN: r.WithPin, State: r.State, Reason: r.Reason,
				CreatedAt: storage.Time(r.CreatedAt), UpdatedAt: storage.Time(r.UpdatedAt),
			})
		}
		return nil
	})
	return out, err
}

// Sweep ends the wait of an organisation's pushes that expired, forgets the
// actions no window reaches any more, and deletes the records older than
// userData.retentionDays. The sender expires pushes as well; this is for an
// installation where none runs. It returns how many records it deleted.
func (s *Service) Sweep(ctx context.Context, organization string) (int64, error) {
	tenant, now := storage.Tenant{OrganizationID: organization}, s.now()
	var apps []string
	err := s.inOrg(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if _, err := q.SettleUssdPushes(ctx, storage.Timestamp(now)); err != nil {
			return fmt.Errorf("push: expire pushes: %w", err)
		}
		if err := q.PurgeUssdPushActions(ctx, storage.Timestamp(now.Add(-actionLife))); err != nil {
			return fmt.Errorf("push: forget old actions: %w", err)
		}
		rows, err := q.ListUssdPushApps(ctx)
		if err != nil {
			return fmt.Errorf("push: list the apps with pushes: %w", err)
		}
		for _, id := range rows {
			apps = append(apps, storage.ID(id))
		}
		return nil
	})
	if err != nil {
		return 0, err
	}
	var total int64
	for _, app := range apps {
		for n := int64(sweepBatch); n == sweepBatch; {
			if n, err = s.purge(ctx, tenant, app, now); err != nil {
				return total, err
			}
			total += n
		}
	}
	return total, nil
}

// purge deletes one batch of the old records of an app.
func (s *Service) purge(ctx context.Context, tenant storage.Tenant, app string, now time.Time) (int64, error) {
	var n int64
	err := s.inOrg(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		set, err := s.o.Limits(ctx, tx, Scope{Organization: tenant.OrganizationID, App: app})
		if err != nil {
			return fmt.Errorf("push: read the limits: %w", err)
		}
		days := set.Get(limits.UserDataRetentionDays)
		n, err = dbgen.New(tx).PurgeUssdPushes(ctx, dbgen.PurgeUssdPushesParams{
			AppID: storage.MustUUID(app), Cutoff: storage.Timestamp(now.AddDate(0, 0, -int(days))), BatchSize: sweepBatch,
		})
		if err != nil {
			return fmt.Errorf("push: delete old records: %w", err)
		}
		return nil
	})
	return n, err
}
