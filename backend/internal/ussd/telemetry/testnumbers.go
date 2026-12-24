// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package telemetry

import (
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"regexp"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"
	"google.golang.org/protobuf/proto"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textkeys"
)

// MaxTestNumberTTL is the longest a number stays allowlisted (USSD-038).
const MaxTestNumberTTL = 24 * time.Hour

var numberPattern = regexp.MustCompile(`^\+[1-9][0-9]{6,14}$`)

// TestNumber is an allowlisted number; the number itself is not kept.
type TestNumber struct {
	ID, Label string
	ExpiresAt time.Time
}

// Hasher makes the pseudonym of a number in an app, the same the server
// runtimes make.
type Hasher func(ctx context.Context, q *dbgen.Queries, app, number string) (string, error)

// NumberHasher returns the hasher of the api role, which opens the app's
// text-channel keys itself.
func NumberHasher(crypter signing.Crypter) Hasher {
	return func(ctx context.Context, q *dbgen.Queries, app, number string) (string, error) {
		var out string
		err := runtimes.OpenChannelKeys(ctx, q, crypter, app, func(_ string, key []byte) error {
			if out != "" {
				return nil
			}
			secret, err := textkeys.Derive(key, textkeys.NumberHash)
			if err != nil {
				return err //nolint:wrapcheck // wrapped below
			}
			defer clear(secret)
			m := hmac.New(sha256.New, secret)
			_, _ = m.Write([]byte(number))
			out = hex.EncodeToString(m.Sum(nil))
			return nil
		})
		if err != nil {
			return "", fmt.Errorf("telemetry: open the channel keys: %w", err)
		}
		if out == "" {
			return "", plxerr.New(plxerr.ResourceNotFound, "the app has no text-channel key yet; open it once over the channel")
		}
		return out, nil
	}
}

// Limits reads the limits of an organisation.
type Limits func(ctx context.Context, tx pgx.Tx, organizationID string) (limits.Set, error)

// Numbers manages the allowlist and reads the dev events (USSD-038).
type Numbers struct {
	DB     *storage.DB
	Hash   Hasher
	Limits Limits
	IDs    IDs
	Now    func() time.Time
}

// in authorises ussd.debug in an environment and runs f in a transaction of
// the organisation.
func (n *Numbers) in(ctx context.Context, p auth.Principal, app, environment string, f func(context.Context, *dbgen.Queries, pgx.Tx, pgtype.UUID, pgtype.UUID) error) error {
	if err := p.AuthorizeEnvironment(auth.USSDDebug, app, environment); err != nil {
		return fmt.Errorf("telemetry: %w", err)
	}
	notFound := plxerr.New(plxerr.ResourceNotFound, "no such app or environment")
	appID, err := storage.UUID(app)
	if err != nil {
		return notFound
	}
	return n.DB.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error { //nolint:wrapcheck // InTx wraps its own failures
		q := dbgen.New(tx)
		if _, err := q.GetApp(ctx, appID); err != nil {
			return missing(err, notFound)
		}
		row, err := q.GetEnvironmentByKey(ctx, dbgen.GetEnvironmentByKeyParams{AppID: appID, Key: environment})
		if err != nil {
			return missing(err, notFound)
		}
		return f(ctx, q, tx, appID, row.ID)
	})
}

func missing(err, notFound error) error {
	if errors.Is(err, pgx.ErrNoRows) {
		return notFound
	}
	return fmt.Errorf("telemetry: %w", err)
}

// Allow allowlists a number for ttl, at most MaxTestNumberTTL, which zero
// means. It needs a step-up.
func (n *Numbers) Allow(ctx context.Context, p auth.Principal, app, environment, number, label string, ttl time.Duration) (TestNumber, error) {
	if ttl == 0 {
		ttl = MaxTestNumberTTL
	}
	var out TestNumber
	err := n.in(ctx, p, app, environment, func(ctx context.Context, q *dbgen.Queries, tx pgx.Tx, appID, envID pgtype.UUID) error {
		if err := p.StepUpError(auth.StepUpWindow); err != nil {
			return err //nolint:wrapcheck // a domain error
		}
		if !numberPattern.MatchString(number) {
			return plxerr.New(plxerr.InvalidFormat, "the number is not in the form of E.164")
		}
		if ttl < 0 || ttl > MaxTestNumberTTL {
			return plxerr.New(plxerr.InvalidFormat, "a test number is allowlisted for at most 24 hours")
		}
		hash, err := n.Hash(ctx, q, app, number)
		if err != nil {
			return err
		}
		set, err := n.Limits(ctx, tx, p.OrganizationID)
		if err != nil {
			return fmt.Errorf("telemetry: read the limits: %w", err)
		}
		now := n.Now()
		count, err := q.CountTestNumbers(ctx, dbgen.CountTestNumbersParams{AppID: appID, Now: storage.Timestamp(now), NumberHash: hash})
		if err != nil {
			return fmt.Errorf("telemetry: %w", err)
		}
		if most := set.Get(limits.UssdTestNumbersPerApp); count >= most {
			return plxerr.New(plxerr.LimitExceeded, "the app has %d test numbers (ussd.testNumbersPerApp)", most)
		}
		id, err := n.IDs.New()
		if err != nil {
			return fmt.Errorf("telemetry: %w", err)
		}
		until := now.Add(ttl).UTC()
		row, err := q.UpsertTestNumber(ctx, dbgen.UpsertTestNumberParams{
			ID: storage.MustUUID(id), OrganizationID: storage.MustUUID(p.OrganizationID), AppID: appID, EnvironmentID: envID,
			NumberHash: hash, Label: label, ExpiresAt: storage.Timestamp(until), CreatedBy: p.UserID,
		})
		if err != nil {
			return fmt.Errorf("telemetry: %w", err)
		}
		out = TestNumber{ID: storage.ID(row), Label: label, ExpiresAt: until}
		return nil
	})
	return out, err
}

// List returns the numbers that are allowlisted now.
func (n *Numbers) List(ctx context.Context, p auth.Principal, app, environment string) ([]TestNumber, error) {
	var out []TestNumber
	err := n.in(ctx, p, app, environment, func(ctx context.Context, q *dbgen.Queries, _ pgx.Tx, appID, envID pgtype.UUID) error {
		rows, err := q.ListTestNumbers(ctx, dbgen.ListTestNumbersParams{AppID: appID, EnvironmentID: envID, Now: storage.Timestamp(n.Now())})
		if err != nil {
			return fmt.Errorf("telemetry: %w", err)
		}
		for _, r := range rows {
			out = append(out, TestNumber{ID: storage.ID(r.ID), Label: r.Label, ExpiresAt: storage.Time(r.ExpiresAt)})
		}
		return nil
	})
	return out, err
}

// Remove takes a number off the allowlist.
func (n *Numbers) Remove(ctx context.Context, p auth.Principal, app, environment, id string) error {
	return n.in(ctx, p, app, environment, func(ctx context.Context, q *dbgen.Queries, _ pgx.Tx, appID, envID pgtype.UUID) error {
		row, err := storage.UUID(id)
		if err != nil {
			return plxerr.New(plxerr.ResourceNotFound, "no such test number")
		}
		found, err := q.DeleteTestNumber(ctx, dbgen.DeleteTestNumberParams{ID: row, AppID: appID, EnvironmentID: envID})
		if err != nil {
			return fmt.Errorf("telemetry: %w", err)
		}
		if found == 0 {
			return plxerr.New(plxerr.ResourceNotFound, "no such test number")
		}
		return nil
	})
}

// Read returns at most limit dev events after a sequence, each with its
// sequence set.
func (n *Numbers) Read(ctx context.Context, p auth.Principal, app, environment string, after uint64, limit int) ([]*pluxv1.DevEvent, error) {
	var out []*pluxv1.DevEvent
	err := n.in(ctx, p, app, environment, func(ctx context.Context, q *dbgen.Queries, _ pgx.Tx, appID, envID pgtype.UUID) error {
		rows, err := q.ReadDebugEvents(ctx, dbgen.ReadDebugEventsParams{AppID: appID, EnvironmentID: envID, After: int64(after), RowLimit: int32(limit)}) //nolint:gosec // a sequence and api.pageSize.
		if err != nil {
			return fmt.Errorf("telemetry: %w", err)
		}
		for _, r := range rows {
			e := &pluxv1.DevEvent{}
			if err := proto.Unmarshal(r.Event, e); err != nil {
				return fmt.Errorf("telemetry: decode a dev event: %w", err)
			}
			e.Sequence = uint64(r.Sequence) //nolint:gosec // an identity column.
			out = append(out, e)
		}
		return nil
	})
	return out, err
}
