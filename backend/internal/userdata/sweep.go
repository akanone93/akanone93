// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import (
	"context"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// sweepBatch is how many records one transaction of the sweep removes, so
// that it holds no lock for long.
const sweepBatch = 1000

// Sweep deletes the records of an organisation that expired by now, and
// returns how many. It runs as a job of the worker role; the stores treat
// expired records as gone without it.
func Sweep(ctx context.Context, db *storage.DB, organization string, now time.Time) (int, error) {
	org, err := storage.UUID(organization)
	if err != nil {
		return 0, fmt.Errorf("userdata: sweep: %w", err)
	}
	total := 0
	for {
		var n int64
		err := db.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
			var err error
			n, err = dbgen.New(tx).SweepUserData(ctx, dbgen.SweepUserDataParams{OrganizationID: org, Now: storage.Timestamp(now), Batch: sweepBatch})
			return err //nolint:wrapcheck // wrapped below
		})
		if err != nil {
			return total, fmt.Errorf("userdata: sweep: %w", err)
		}
		total += int(n)
		if n < sweepBatch {
			return total, nil
		}
	}
}
