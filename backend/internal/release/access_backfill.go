// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// accessPage is how many rows RecordObjectAccess reads at a time.
const accessPage = 100

// RecordedAccess says what one RecordObjectAccess wrote.
type RecordedAccess struct {
	// Versions is how many versions' files were recorded, and Releases how
	// many releases' environments.
	Versions, Releases int
	// Unreadable lists the versions whose stored bundle is gone or damaged.
	// They are recorded as naming nothing, so their files are not public.
	Unreadable []string
}

// RecordObjectAccess records what an organisation's stored versions name and
// where its releases go, for those published and released without it: before
// the tables existed, or by a server of the version before during a rolling
// upgrade. It then settles which objects are public. Each version is a
// transaction of its own, so a run that is interrupted goes on where it
// stopped, and one that has nothing to do changes nothing. A failure of the
// store or the database is returned: the organisation is not complete.
func (s *Service) RecordObjectAccess(ctx context.Context, organizationID string) (RecordedAccess, error) {
	var out RecordedAccess
	org, err := parseID(organizationID, "organisation")
	if err != nil {
		return out, err
	}
	if err := s.recordVersions(ctx, organizationID, org, &out); err != nil {
		return out, err
	}
	if err := s.recordPlaces(ctx, organizationID, org, &out); err != nil {
		return out, err
	}
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organizationID}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if err := q.LockObjectAccess(ctx, org); err != nil {
			return failure(err, "object access")
		}
		return settle(ctx, q, org, nil)
	})
	return out, err //nolint:wrapcheck // settle wraps its own failures
}

// recordVersions reads the bundle of every version whose files were not
// recorded.
func (s *Service) recordVersions(ctx context.Context, organizationID string, org pgtype.UUID, out *RecordedAccess) error {
	after := pgtype.UUID{Valid: true}
	for {
		var page []dbgen.PluginVersion
		err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organizationID}, func(ctx context.Context, tx pgx.Tx) error {
			var err error
			page, err = dbgen.New(tx).ListUnrecordedVersions(ctx, dbgen.ListUnrecordedVersionsParams{OrganizationID: org, After: after, PageSize: accessPage})
			return err //nolint:wrapcheck // one statement
		})
		if err != nil {
			return fmt.Errorf("release: %w", err)
		}
		if len(page) == 0 {
			return nil
		}
		for _, v := range page {
			files, err := s.storedAssets(ctx, v)
			if errors.Is(err, errUnreadable) {
				out.Unreadable = append(out.Unreadable, storage.ID(v.ID))
			} else if err != nil {
				return err
			}
			err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organizationID}, func(ctx context.Context, tx pgx.Tx) error {
				return recordFiles(ctx, dbgen.New(tx), v.ID, files)
			})
			if err != nil {
				return err //nolint:wrapcheck // recordFiles wraps its own failures
			}
			out.Versions++
		}
		after = page[len(page)-1].ID
	}
}

// recordPlaces notes where every release goes for which nothing was noted.
func (s *Service) recordPlaces(ctx context.Context, organizationID string, org pgtype.UUID, out *RecordedAccess) error {
	after := pgtype.UUID{Valid: true}
	for {
		var page []dbgen.Release
		err := s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organizationID}, func(ctx context.Context, tx pgx.Tx) error {
			q := dbgen.New(tx)
			var err error
			page, err = q.ListUnplacedReleases(ctx, dbgen.ListUnplacedReleasesParams{OrganizationID: org, After: after, PageSize: accessPage})
			if err != nil {
				return failure(err, "release")
			}
			var places []placement
			for _, rel := range page {
				rows, err := q.ListReleasePlaces(ctx, rel.ID)
				if err != nil {
					return failure(err, "release")
				}
				for _, row := range rows {
					places = append(places, placement{release: rel, env: row.Environment, delivered: row.Delivered})
				}
			}
			return s.place(ctx, q, org, places...)
		})
		if err != nil {
			return err //nolint:wrapcheck // place wraps its own failures
		}
		if len(page) == 0 {
			return nil
		}
		out.Releases += len(page)
		after = page[len(page)-1].ID
	}
}

// EnforceObjectAccess records that every organisation is complete: from now
// on, on every replica and after every restart, an object is served only to
// who may have it. It reports whether this call was the one to say so.
func (s *Service) EnforceObjectAccess(ctx context.Context) (bool, error) {
	n, err := dbgen.New(s.o.DB.Pool()).EnforceObjectAccess(ctx)
	if err != nil {
		return false, fmt.Errorf("release: object access: %w", err)
	}
	return n > 0, nil
}
