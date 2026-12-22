// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession

import (
	"context"
	"fmt"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// DeviceAsset reports whether a device may download a file because the
// current draft of a dev session names it (ADR-0117, DEV-010): the session
// is live and of the device's app and environment, and the device is paired
// with it under the key it proved to hold. A draft's files are in no
// release, so nobody else may have them but the people who may read the
// app.
func (s *Service) DeviceAsset(ctx context.Context, d Caller, sum []byte) (bool, error) {
	if d.Thumbprint == "" || d.OrganizationID == "" {
		return false, nil
	}
	app, err := parseID(d.AppID, "app")
	if err != nil {
		return false, err
	}
	env, err := parseID(d.EnvironmentID, "environment")
	if err != nil {
		return false, err
	}
	allowed := false
	err = s.inTenant(ctx, storage.Tenant{OrganizationID: d.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		rows, err := dbgen.New(tx).ListDevSessionsNamingAsset(ctx, dbgen.ListDevSessionsNamingAssetParams{
			DeviceID: d.DeviceID, DpopThumbprint: d.Thumbprint, AppID: app, EnvironmentID: env, Sha256: sum,
		})
		if err != nil || len(rows) == 0 {
			return err //nolint:wrapcheck // wrapped below
		}
		set, err := s.o.Limits(ctx, tx, d.OrganizationID, d.AppID)
		if err != nil {
			return fmt.Errorf("read the limits: %w", err)
		}
		for _, row := range rows {
			if sessionOf(row).Live(s.now(), minutes(set, limits.DevSessionIdleMinutes)) {
				allowed = true
			}
		}
		return nil
	})
	if err != nil {
		return false, fmt.Errorf("devsession: object access: %w", err)
	}
	return allowed, nil
}

// filesOf lists the hashes of the files the bundles of a push name.
func filesOf(bundles map[string]*compiler.Bundle, set limits.Set) ([][]byte, error) {
	files := [][]byte{}
	for ref, b := range bundles {
		read, err := bundle.ReadStructure(b.Data)
		if err != nil {
			return nil, fmt.Errorf("devsession: read bundle %s: %w", ref, err)
		}
		sums, err := read.AssetHashes(set)
		if err != nil {
			return nil, fmt.Errorf("devsession: read bundle %s: %w", ref, err)
		}
		for _, sum := range sums {
			files = append(files, sum[:])
		}
	}
	return files, nil
}

// recordFiles makes files the ones the session's current draft names, for
// every replica.
func recordFiles(ctx context.Context, q *dbgen.Queries, sessionID string, files [][]byte) error {
	id := storage.MustUUID(sessionID)
	if err := q.DropDevSessionAssets(ctx, dbgen.DropDevSessionAssetsParams{SessionID: id, Files: files}); err != nil {
		return fmt.Errorf("devsession: record the draft's files: %w", err)
	}
	if err := q.AddDevSessionAssets(ctx, dbgen.AddDevSessionAssetsParams{SessionID: id, Files: files}); err != nil {
		return fmt.Errorf("devsession: record the draft's files: %w", err)
	}
	return nil
}
