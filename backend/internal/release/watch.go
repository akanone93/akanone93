// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"encoding/json"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// watchPage is how many records one read returns, and watchRepeat how far
// back a read repeats them: longer than any signing transaction lives.
const (
	watchPage   = 200
	watchRepeat = 2 * time.Minute
)

// WatchRecord is a signed manifest as the application's own watch reads it
// (SEC-145).
type WatchRecord struct {
	ID              string
	ChannelKey      string
	ReleaseSequence int64
	IssuedAt        time.Time
	Signed          []byte
	Signatures      []ManifestSignature
}

// WatchControl is the newest signed control document of a channel.
type WatchControl struct {
	ChannelKey string
	Version    int64
	Signed     []byte
}

// WatchRecords lists the manifests signed for an environment after one,
// oldest first, those of the last minutes always, and the newest signed
// control document of each channel. more says that the page was full.
func (s *Service) WatchRecords(ctx context.Context, p auth.Principal, appID, envID, afterID string) (records []WatchRecord, controls []WatchControl, more bool, err error) {
	if err := authorizeSomeEnvironment(p, auth.WatchRead, appID); err != nil {
		return nil, nil, false, err
	}
	var after pgtype.UUID
	if afterID == "" {
		after = pgtype.UUID{Valid: true}
	} else if after, err = storage.UUID(afterID); err != nil {
		return nil, nil, false, plxerr.New(plxerr.InvalidFormat, "after_id is not an identifier")
	}
	err = s.inWatched(ctx, p, auth.WatchRead, appID, envID, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries, _ pgtype.UUID, env dbgen.Environment) error {
		rows, err := q.ListManifestsOfEnvironment(ctx, dbgen.ListManifestsOfEnvironmentParams{
			EnvironmentID: env.ID, AfterID: after, RepeatFrom: storage.Timestamp(s.now().Add(-watchRepeat)), PageSize: watchPage,
		})
		if err != nil {
			return failure(err, "manifest")
		}
		more = len(rows) == watchPage
		for _, r := range rows {
			rec := WatchRecord{ID: storage.ID(r.ID), ChannelKey: r.ChannelKey, ReleaseSequence: r.ReleaseSequence, IssuedAt: storage.Time(r.IssuedAt), Signed: r.Signed}
			if err := json.Unmarshal(r.Signatures, &rec.Signatures); err != nil {
				return fmt.Errorf("release: the signatures of manifest %s: %w", rec.ID, err)
			}
			records = append(records, rec)
		}
		docs, err := q.ListNewestSignedControls(ctx, env.ID)
		if err != nil {
			return failure(err, "control document")
		}
		for _, d := range docs {
			controls = append(controls, WatchControl(d))
		}
		return nil
	})
	return records, controls, more, err
}

// inWatched runs f in the organisation of a principal who holds a
// permission on the environment.
func (s *Service) inWatched(ctx context.Context, p auth.Principal, want auth.Permission, appID, envID string,
	f func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries, app pgtype.UUID, env dbgen.Environment) error,
) error {
	if err := authorizeSomeEnvironment(p, want, appID); err != nil {
		return err
	}
	return s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		app, env, err := s.environment(ctx, q, appID, envID)
		if err != nil {
			return err
		}
		if err := authorizeEnvironment(p, want, appID, env.Key); err != nil {
			return err
		}
		return f(ctx, tx, q, app, env)
	})
}
