// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package inapp

import (
	"context"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Sweeper deletes what the approvals no longer need. It is apart from Service
// because the worker role runs it, which serves no devices and so has nothing a
// Service verifies them with.
type Sweeper struct {
	DB *storage.DB
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

// Sweep deletes the requests of an organisation that ended, and who was signed in
// where after linkLife. It returns how many rows it deleted.
func (s Sweeper) Sweep(ctx context.Context, organization string) (int64, error) {
	clock := s.Now
	if clock == nil {
		clock = time.Now
	}
	now, total := clock(), int64(0)
	err := s.DB.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		n, err := q.PurgeInAppApprovals(ctx, dbgen.PurgeInAppApprovalsParams{OrganizationID: storage.MustUUID(organization), Now: storage.Timestamp(now)})
		if err != nil {
			return fmt.Errorf("delete the requests that ended: %w", err)
		}
		total += n
		apps, err := q.ListInAppApps(ctx, storage.MustUUID(organization))
		if err != nil {
			return fmt.Errorf("list the apps that ask: %w", err)
		}
		before := storage.Timestamp(now.Add(-linkLife))
		for _, app := range apps {
			if n, err = q.PurgeDeviceEndUsers(ctx, dbgen.PurgeDeviceEndUsersParams{AppID: app, Before: before}); err != nil {
				return fmt.Errorf("forget who was signed in: %w", err)
			}
			total += n
			if err := q.PurgeInAppApps(ctx, dbgen.PurgeInAppAppsParams{AppID: app, Before: before}); err != nil {
				return fmt.Errorf("forget the apps that ask no more: %w", err)
			}
		}
		return nil
	})
	if err != nil {
		return 0, fmt.Errorf("inapp: %w", err)
	}
	return total, nil
}
