// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"time"

	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// KeysFunc returns every data key of an app, the first one first, in the
// caller's transaction. It returns none for an app that has none.
type KeysFunc func(ctx context.Context, q *dbgen.Queries, organization, app string) ([]Key, error)

// Subjects exports and erases what the hosted store holds about one person
// of an app, over all its environments (SEC-162). Each method runs in the
// caller's transaction, which is bound to the organisation.
type Subjects struct{ keys KeysFunc }

// NewSubjects returns the access to the people of the apps.
func NewSubjects(keys KeysFunc) *Subjects { return &Subjects{keys: keys} }

// subject is a person under every data key of the app.
type subject struct {
	org, app pgtype.UUID
	people   []*person
	hashes   [][]byte
}

// find returns the person under every key of the app. It fails when the app
// has records under a key that is not among them: such records cannot be told
// apart, and an answer that leaves them out would be wrong.
func (s *Subjects) find(ctx context.Context, q *dbgen.Queries, organization, app, user string) (*subject, error) {
	if user == "" {
		return nil, errors.New("userdata: a subject needs an identity")
	}
	org, err := storage.UUID(organization)
	if err != nil {
		return nil, fmt.Errorf("userdata: %w", err)
	}
	appID, err := storage.UUID(app)
	if err != nil {
		return nil, fmt.Errorf("userdata: %w", err)
	}
	keys, err := s.keys(ctx, q, organization, app)
	if err != nil {
		return nil, fmt.Errorf("userdata: the data keys of the app: %w", err)
	}
	out := &subject{org: org, app: appID}
	for _, k := range keys {
		p, err := newPerson(k, appID, user)
		if err != nil {
			return nil, err
		}
		out.people = append(out.people, p)
		out.hashes = append(out.hashes, p.hash)
	}
	environments, err := q.UserDataEnvironments(ctx, dbgen.UserDataEnvironmentsParams{OrganizationID: org, AppID: appID})
	if err != nil {
		return nil, fmt.Errorf("userdata: environments: %w", err)
	}
	for _, environment := range environments {
		used, err := q.UserDataKeysInUse(ctx, dbgen.UserDataKeysInUseParams{AppID: appID, EnvironmentID: environment})
		if err != nil {
			return nil, fmt.Errorf("userdata: keys in use: %w", err)
		}
		for _, id := range used {
			if out.under(id) == nil {
				return nil, fmt.Errorf("userdata: the app has records under the data key %s, which this server does not hold", storage.ID(id))
			}
		}
	}
	return out, nil
}

// under returns the person under a key, or nil.
func (s *subject) under(key pgtype.UUID) *person {
	i := slices.IndexFunc(s.people, func(p *person) bool { return p.keyID == key })
	if i < 0 {
		return nil
	}
	return s.people[i]
}

// Hashes returns the PersonHash of a person under every data key of the app.
func (s *Subjects) Hashes(ctx context.Context, q *dbgen.Queries, organization, app, user string) ([][]byte, error) {
	sub, err := s.find(ctx, q, organization, app, user)
	if err != nil {
		return nil, err
	}
	return sub.hashes, nil
}

// Pseudonym returns the name of a person in the records of requests. It is a
// hash under the first key of the app, which stays the same through every
// rotation and is gone with the app. It is nil when the app never had a key,
// and so holds nothing about anybody.
func (s *Subjects) Pseudonym(ctx context.Context, q *dbgen.Queries, organization, app, user string) ([]byte, error) {
	sub, err := s.find(ctx, q, organization, app, user)
	if err != nil || len(sub.people) == 0 {
		return nil, err
	}
	return sub.people[0].pseudonym(), nil
}

// document is a record as an export shows it.
type document struct {
	EnvironmentID string          `json:"environmentId"`
	Collection    string          `json:"collection"`
	Key           string          `json:"key"`
	Value         json.RawMessage `json:"value"`
	Version       int64           `json:"version"`
	UpdatedAt     time.Time       `json:"updatedAt"`
	ExpiresAt     time.Time       `json:"expiresAt"`
}

// Export returns at most limit records of a person, opened, as JSON. It
// includes those that expired and are not swept yet, since they are held.
func (s *Subjects) Export(ctx context.Context, q *dbgen.Queries, organization, app, user string, limit int32) ([][]byte, error) {
	sub, err := s.find(ctx, q, organization, app, user)
	if err != nil {
		return nil, err
	}
	if err := q.LockUserDataShared(ctx, lockOf(sub.app, user)); err != nil {
		return nil, fmt.Errorf("userdata: lock: %w", err)
	}
	rows, err := q.ExportUserData(ctx, dbgen.ExportUserDataParams{OrganizationID: sub.org, AppID: sub.app, UserHashes: sub.hashes, RowLimit: limit})
	if err != nil {
		return nil, fmt.Errorf("userdata: export: %w", err)
	}
	out := make([][]byte, 0, len(rows))
	for _, row := range rows {
		p := sub.under(row.KeyID)
		if p == nil {
			return nil, errSealed
		}
		key, value, err := p.openRecord(place{environment: row.EnvironmentID, collection: row.Collection, keyHash: row.KeyHash, version: row.Version}, row.Record)
		if err != nil {
			return nil, err
		}
		doc, err := json.Marshal(document{
			EnvironmentID: storage.ID(row.EnvironmentID), Collection: row.Collection, Key: key, Value: value, Version: row.Version,
			UpdatedAt: storage.Time(row.UpdatedAt).UTC(), ExpiresAt: storage.Time(row.ExpiresAt).UTC(),
		})
		if err != nil {
			return nil, errors.New("userdata: a record holds no JSON")
		}
		out = append(out, doc)
	}
	return out, nil
}

// Erase deletes every record of a person and returns how many there were.
func (s *Subjects) Erase(ctx context.Context, q *dbgen.Queries, organization, app, user string) (int64, error) {
	sub, err := s.find(ctx, q, organization, app, user)
	if err != nil {
		return 0, err
	}
	if err := q.LockUserData(ctx, lockOf(sub.app, user)); err != nil {
		return 0, fmt.Errorf("userdata: lock: %w", err)
	}
	n, err := q.EraseUserData(ctx, dbgen.EraseUserDataParams{OrganizationID: sub.org, AppID: sub.app, UserHashes: sub.hashes})
	if err != nil {
		return 0, fmt.Errorf("userdata: erase: %w", err)
	}
	return n, nil
}
