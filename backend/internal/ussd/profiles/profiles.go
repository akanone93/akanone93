// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package profiles keeps what a person chose on a text channel, which is
// their language and their answer about the use of their data (USSD-018,
// CHN-021).
//
// A person is the keyed hash of their number, and beside it the hash of the
// identity the institution gave them, by which a data-subject request finds
// them. The database knows neither of the two.
package profiles

import (
	"context"
	"encoding/hex"
	"errors"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
)

const (
	day = 24 * time.Hour
	// purgeBatch is how many profiles one transaction removes, so that it
	// holds no lock for long.
	purgeBatch = 1000
)

// Keys are the data keys of the apps; release.ChannelKeys implements it.
type Keys interface {
	// UserDataKey returns the current data key of an app and its ID.
	UserDataKey(ctx context.Context, organization, app string) (key []byte, id string, err error)
}

// Scope names a person in one environment of an app.
type Scope struct {
	Organization, App, Environment string
	// Channel is the text channel, such as "ussd".
	Channel string
	// Person is the keyed hash of the number (USSD-038).
	Person string
	// User is the institution's identifier of the person, or empty. Only its
	// keyed hash is stored.
	User string
}

// String keeps the person out of every formatted value (SEC-092).
func (Scope) String() string { return "the profile of a person" }

// GoString keeps the same out of %#v.
func (s Scope) GoString() string { return s.String() }

// Store reads and writes profiles with the rights of the ussd role. It is
// safe for concurrent use.
type Store struct {
	db   *storage.DB
	keys Keys
	now  func() time.Time
}

// New returns a store; a nil clock uses time.Now.
func New(db *storage.DB, keys Keys, now func() time.Time) (*Store, error) {
	if db == nil || keys == nil {
		return nil, errors.New("profiles: a database and keys are required")
	}
	if now == nil {
		now = time.Now
	}
	return &Store{db: db, keys: keys, now: now}, nil
}

// place is a scope as the database has it.
type place struct{ org, app, env pgtype.UUID }

func placeOf(organization, app, environment string) (p place, err error) {
	for _, id := range []struct {
		to   *pgtype.UUID
		from string
	}{{&p.org, organization}, {&p.app, app}, {&p.env, environment}} {
		if *id.to, err = storage.UUID(id.from); err != nil {
			return place{}, fmt.Errorf("profiles: the scope of a profile: %w", err)
		}
	}
	return p, nil
}

func (s *Store) within(ctx context.Context, at Scope, f func(ctx context.Context, q *dbgen.Queries, p place) error) error {
	p, err := placeOf(at.Organization, at.App, at.Environment)
	if err != nil {
		return err
	}
	tenant := storage.Tenant{Scope: storage.ScopeUSSD, OrganizationID: at.Organization, AppID: at.App, EnvironmentID: at.Environment}
	return s.db.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error { //nolint:wrapcheck // InTx wraps its own failures
		return f(ctx, dbgen.New(tx), p)
	})
}

// Load returns what a person chose, the zero Profile for nobody. It keeps the
// profile of somebody who uses the app from being removed.
func (s *Store) Load(ctx context.Context, at Scope) (textrt.Profile, error) {
	var out textrt.Profile
	err := s.within(ctx, at, func(ctx context.Context, q *dbgen.Queries, p place) error {
		row, err := q.GetTextChannelProfile(ctx, dbgen.GetTextChannelProfileParams{
			OrganizationID: p.org, AppID: p.app, EnvironmentID: p.env, Channel: at.Channel, PersonHash: at.Person,
		})
		if errors.Is(err, pgx.ErrNoRows) {
			return nil
		}
		if err != nil {
			return fmt.Errorf("profiles: read: %w", err)
		}
		out = textrt.Profile{Locale: row.Locale, Consent: textrt.Consent(row.Consent)}
		now := s.now()
		if now.Sub(row.UpdatedAt.Time) < day {
			return nil
		}
		if err := q.RenewTextChannelProfile(ctx, dbgen.RenewTextChannelProfileParams{
			UpdatedAt: storage.Timestamp(now), OrganizationID: p.org, AppID: p.app, EnvironmentID: p.env, Channel: at.Channel, PersonHash: at.Person,
		}); err != nil {
			return fmt.Errorf("profiles: renew: %w", err)
		}
		return nil
	})
	if err != nil {
		return textrt.Profile{}, err
	}
	return out, nil
}

// Save keeps what a person chose.
func (s *Store) Save(ctx context.Context, at Scope, next textrt.Profile) error {
	var user []byte
	if at.User != "" {
		key, id, err := s.keys.UserDataKey(ctx, at.Organization, at.App)
		if err != nil {
			return fmt.Errorf("profiles: read the data key: %w", err)
		}
		if user, err = userdata.PersonHash(userdata.Key{ID: id, Secret: key}, at.App, at.User); err != nil {
			return fmt.Errorf("profiles: %w", err)
		}
	}
	return s.within(ctx, at, func(ctx context.Context, q *dbgen.Queries, p place) error {
		if err := q.PutTextChannelProfile(ctx, dbgen.PutTextChannelProfileParams{
			OrganizationID: p.org, AppID: p.app, EnvironmentID: p.env, Channel: at.Channel, PersonHash: at.Person,
			UserHash: user, Locale: next.Locale, Consent: string(next.Consent), UpdatedAt: storage.Timestamp(s.now()),
		}); err != nil {
			return fmt.Errorf("profiles: write: %w", err)
		}
		return nil
	})
}

// LimitsFunc returns the limits in force for an app, in the transaction.
type LimitsFunc func(ctx context.Context, tx pgx.Tx, organization, app string) (limits.Set, error)

// Purge removes the profiles of an organisation whose person has not used the
// app for userData.retentionDays, and returns how many. It runs as a job of
// the worker role.
func Purge(ctx context.Context, db *storage.DB, set LimitsFunc, organization string, now time.Time) (int64, error) {
	org, err := storage.UUID(organization)
	if err != nil {
		return 0, fmt.Errorf("profiles: purge: %w", err)
	}
	tenant := storage.Tenant{OrganizationID: organization}
	var apps []pgtype.UUID
	if err := db.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		apps, err = dbgen.New(tx).ListTextChannelProfileApps(ctx, org)
		return err //nolint:wrapcheck // wrapped below
	}); err != nil {
		return 0, fmt.Errorf("profiles: list the apps: %w", err)
	}
	var total int64
	for _, app := range apps {
		for more := true; more; {
			var n int64
			if err := db.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
				in, err := set(ctx, tx, organization, storage.ID(app))
				if err != nil {
					return err
				}
				n, err = dbgen.New(tx).PurgeTextChannelProfiles(ctx, dbgen.PurgeTextChannelProfilesParams{
					OrganizationID: org, AppID: app, Before: storage.Timestamp(now.AddDate(0, 0, -int(in.Get(limits.UserDataRetentionDays)))), Batch: purgeBatch,
				})
				return err //nolint:wrapcheck // wrapped below
			}); err != nil {
				return total, fmt.Errorf("profiles: purge: %w", err)
			}
			total += n
			more = n == purgeBatch
		}
	}
	return total, nil
}

// Subject is a person of a data-subject request, by any of the hashes they
// are stored under: those of the institution's identity for them
// (userdata.Subjects.Hashes) and those of their number.
type Subject struct {
	UserHashes   [][]byte
	NumberHashes []string
}

// Record is a profile as an export shows it.
type Record struct {
	EnvironmentID string    `json:"environmentId"`
	Channel       string    `json:"channel"`
	Locale        string    `json:"locale"`
	Consent       string    `json:"consent"`
	UpdatedAt     time.Time `json:"updatedAt"`
}

// Numbers returns the hashes of the numbers a person was seen with on the text
// channels of an app, by the hashes of the institution's identity for them, in
// the caller's transaction. There are none before a session had both.
func Numbers(ctx context.Context, q *dbgen.Queries, organization, app string, userHashes [][]byte) ([][]byte, error) {
	p, err := placeOf(organization, app, app)
	if err != nil {
		return nil, err
	}
	rows, err := q.ListTextChannelProfileNumbers(ctx, dbgen.ListTextChannelProfileNumbersParams{OrganizationID: p.org, AppID: p.app, UserHashes: userHashes})
	if err != nil {
		return nil, fmt.Errorf("profiles: find the numbers: %w", err)
	}
	out := make([][]byte, len(rows))
	for i, r := range rows {
		if out[i], err = hex.DecodeString(r); err != nil {
			return nil, errors.New("profiles: the hash of a number is not hexadecimal")
		}
	}
	return out, nil
}

// Export returns at most limit profiles of a person, in the caller's
// transaction (SEC-162).
func Export(ctx context.Context, q *dbgen.Queries, organization, app string, who Subject, limit int32) ([]Record, error) {
	p, err := placeOf(organization, app, app)
	if err != nil {
		return nil, err
	}
	rows, err := q.ExportTextChannelProfiles(ctx, dbgen.ExportTextChannelProfilesParams{
		OrganizationID: p.org, AppID: p.app, UserHashes: who.UserHashes, PersonHashes: who.NumberHashes, RowLimit: limit,
	})
	if err != nil {
		return nil, fmt.Errorf("profiles: export: %w", err)
	}
	out := make([]Record, len(rows))
	for i, r := range rows {
		out[i] = Record{EnvironmentID: storage.ID(r.EnvironmentID), Channel: r.Channel, Locale: r.Locale, Consent: r.Consent, UpdatedAt: r.UpdatedAt.Time}
	}
	return out, nil
}

// Erase deletes the profiles of a person in the caller's transaction and
// returns how many there were (SEC-162).
func Erase(ctx context.Context, q *dbgen.Queries, organization, app string, who Subject) (int64, error) {
	p, err := placeOf(organization, app, app)
	if err != nil {
		return 0, err
	}
	n, err := q.EraseTextChannelProfiles(ctx, dbgen.EraseTextChannelProfilesParams{
		OrganizationID: p.org, AppID: p.app, UserHashes: who.UserHashes, PersonHashes: who.NumberHashes,
	})
	if err != nil {
		return 0, fmt.Errorf("profiles: erase: %w", err)
	}
	return n, nil
}
