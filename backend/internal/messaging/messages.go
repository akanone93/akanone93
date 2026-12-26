// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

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

// The states of a message.
const (
	StateQueued = "queued"
	// StateSending is a message a sender has taken.
	StateSending = "sending"
	// StateSent is a message the operator has accepted.
	StateSent      = "sent"
	StateDelivered = "delivered"
	StateFailed    = "failed"
	StateExpired   = "expired"
)

// sweepBatch is how many messages one transaction of the sweep removes, so
// that it holds no lock for long.
const sweepBatch = 1000

// Record is what became of a message. It holds neither text nor number.
type Record struct {
	ID, Plugin, Template, Channel, State string
	// Reason is the operator's code of a failure, or one of Plux's own.
	Reason               string
	Segments             int32
	CreatedAt, UpdatedAt time.Time
}

// List returns a page of the messages of an environment, the newest first. It
// needs ussd.view.
func (s *Service) List(ctx context.Context, p auth.Principal, app, environment string, before storage.Cursor, size int32) ([]Record, error) {
	var out []Record
	err := s.inEnvironment(ctx, p, auth.USSDView, app, environment, func(ctx context.Context, tx pgx.Tx, e place) error {
		rows, err := dbgen.New(tx).ListSmsMessages(ctx, dbgen.ListSmsMessagesParams{
			AppID: e.app, EnvironmentID: e.environment, BeforeID: before.BeforeID(), PageSize: size,
		})
		if err != nil {
			return fmt.Errorf("messaging: list the messages: %w", err)
		}
		for _, r := range rows {
			out = append(out, Record{
				ID: storage.ID(r.ID), Plugin: r.Plugin, Template: r.Template, Channel: r.Channel, State: r.State, Reason: r.Reason,
				Segments: r.Segments, CreatedAt: storage.Time(r.CreatedAt), UpdatedAt: storage.Time(r.UpdatedAt),
			})
		}
		return nil
	})
	return out, err
}

// Sweep ends the wait of an organisation's messages that expired and deletes
// the records older than userData.retentionDays. The sender expires messages
// as well; this is for an installation where none runs. It returns how many
// records it deleted.
func (s *Service) Sweep(ctx context.Context, organization string) (int64, error) {
	tenant, now := storage.Tenant{OrganizationID: organization}, s.now()
	var apps []string
	err := s.inOrg(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if _, err := q.ExpireSms(ctx, storage.Timestamp(now)); err != nil {
			return fmt.Errorf("messaging: expire messages: %w", err)
		}
		rows, err := q.ListSmsApps(ctx)
		if err != nil {
			return fmt.Errorf("messaging: list the apps with messages: %w", err)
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
		for {
			n, err := s.purge(ctx, tenant, app, now)
			total += n
			if err != nil {
				return total, err
			}
			if n < sweepBatch {
				break
			}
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
			return fmt.Errorf("messaging: read the limits: %w", err)
		}
		days := set.Get(limits.UserDataRetentionDays)
		n, err = dbgen.New(tx).PurgeSms(ctx, dbgen.PurgeSmsParams{
			AppID: storage.MustUUID(app), Cutoff: storage.Timestamp(now.AddDate(0, 0, -int(days))), BatchSize: sweepBatch,
		})
		if err != nil {
			return fmt.Errorf("messaging: delete old records: %w", err)
		}
		return nil
	})
	return n, err
}
