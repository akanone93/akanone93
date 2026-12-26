// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package userdata

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// day is the unit of the retention, and how late a record may be renewed.
const day = 24 * time.Hour

// KeySource gives the data keys of an app, 32 bytes each. Every operation of
// the store asks it, so a source that has to reach for its keys caches them.
type KeySource interface {
	// UserDataKey returns the current key of an app and its ID.
	UserDataKey(ctx context.Context, organization, app string) (key []byte, id string, err error)
	// OpenUserDataKey returns the key with the ID a record names, current or
	// not.
	OpenUserDataKey(ctx context.Context, organization, app, id string) ([]byte, error)
}

// LimitsFunc returns the limits in force for an app.
type LimitsFunc func(ctx context.Context, organization, app string) (limits.Set, error)

// Options configures a Hosted.
type Options struct {
	DB     *storage.DB
	Keys   KeySource
	Limits LimitsFunc
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

// Hosted is the user-data store in the database of Plux.
type Hosted struct{ o Options }

// New returns the store.
func New(o Options) (*Hosted, error) {
	if o.DB == nil || o.Keys == nil || o.Limits == nil {
		return nil, errors.New("userdata: a database, keys and limits are required")
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	return &Hosted{o: o}, nil
}

// Scope names whose records a store holds.
type Scope struct {
	Organization, App, Environment string
	// User is the identity the institution gave the person (CHN-018).
	User string
	// Number is the person's number in E.164. It names somebody the
	// institution does not know, and only to a store of the institution: what
	// Plux hosts belongs to an identified person.
	Number string
}

// For returns the store of one person in one environment of an app. The
// caller has the person identified first; there is no store for nobody.
func (h *Hosted) For(s Scope) (textrt.Store, error) {
	if s.User == "" {
		return nil, errors.New("userdata: a store belongs to an identified person")
	}
	out := &store{h: h, scope: s, people: map[pgtype.UUID]*person{}}
	for _, id := range []struct {
		to   *pgtype.UUID
		from string
	}{{&out.org, s.Organization}, {&out.app, s.App}, {&out.env, s.Environment}} {
		var err error
		if *id.to, err = storage.UUID(id.from); err != nil {
			return nil, fmt.Errorf("userdata: the scope of a store: %w", err)
		}
	}
	return out, nil
}

// store is the records of one person.
type store struct {
	h             *Hosted
	scope         Scope
	org, app, env pgtype.UUID

	mu sync.Mutex
	// people is the person under each data key seen so far.
	people map[pgtype.UUID]*person
}

// view is the person as one transaction finds them: under the current key,
// and under every key the environment has records of.
type view struct {
	q       *dbgen.Queries
	current *person
	all     []*person
	hashes  [][]byte
	now     time.Time
}

// keyHashes are the hashes a record's key can be stored under.
func (v view) keyHashes(collection, key string) [][]byte {
	out := make([][]byte, len(v.all))
	for i, p := range v.all {
		out[i] = p.keyHash(collection, key)
	}
	return out
}

// under returns the person under the key a row names.
func (v view) under(key pgtype.UUID) (*person, error) {
	for _, p := range v.all {
		if p.keyID == key {
			return p, nil
		}
	}
	return nil, errSealed
}

// read runs f while nobody writes the person's records.
func (s *store) read(ctx context.Context, f func(context.Context, view) error) error {
	return s.run(ctx, (*dbgen.Queries).LockUserDataShared, f)
}

// write runs f as the only one who uses the person's records.
func (s *store) write(ctx context.Context, f func(context.Context, view) error) error {
	return s.run(ctx, (*dbgen.Queries).LockUserData, f)
}

// lockFunc takes the lock of a person, shared or not.
type lockFunc func(q *dbgen.Queries, ctx context.Context, person int64) error

// run runs f in a transaction that holds the person's lock. A data key it
// has not seen yet is opened between two transactions: the source may need a
// connection of its own, and would wait for one that this call holds.
func (s *store) run(ctx context.Context, lock lockFunc, f func(context.Context, view) error) error {
	secret, id, err := s.h.o.Keys.UserDataKey(ctx, s.scope.Organization, s.scope.App)
	if err != nil {
		return fmt.Errorf("userdata: the data key of the app: %w", err)
	}
	current, err := s.meet(Key{ID: id, Secret: secret})
	if err != nil {
		return err
	}
	for {
		missing, err := s.try(ctx, lock, current, f)
		if err != nil || len(missing) == 0 {
			return err
		}
		for _, key := range missing {
			id := storage.ID(key)
			secret, err := s.h.o.Keys.OpenUserDataKey(ctx, s.scope.Organization, s.scope.App, id)
			if err != nil {
				return fmt.Errorf("userdata: an earlier data key of the app: %w", err)
			}
			if _, err := s.meet(Key{ID: id, Secret: secret}); err != nil {
				return err
			}
		}
	}
}

// try runs f in a transaction. It does not run it, and names the keys, when
// the environment has records under keys that are not open yet.
func (s *store) try(ctx context.Context, lock lockFunc, current *person, f func(context.Context, view) error) (missing []pgtype.UUID, err error) {
	tenant := storage.Tenant{OrganizationID: s.scope.Organization, Scope: storage.ScopeUSSD, AppID: s.scope.App, EnvironmentID: s.scope.Environment}
	err = s.h.o.DB.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if err := lock(q, ctx, lockOf(s.app, s.scope.User)); err != nil {
			return fmt.Errorf("userdata: lock: %w", err)
		}
		used, err := q.UserDataKeysInUse(ctx, dbgen.UserDataKeysInUseParams{AppID: s.app, EnvironmentID: s.env})
		if err != nil {
			return fmt.Errorf("userdata: keys in use: %w", err)
		}
		v := view{q: q, current: current, now: s.h.o.Now()}
		if v.all, missing = s.known(current, used); len(missing) > 0 {
			return nil
		}
		for _, p := range v.all {
			v.hashes = append(v.hashes, p.hash)
		}
		return f(ctx, v)
	})
	return missing, err //nolint:wrapcheck // wrapped inside, or a coded error
}

// meet returns the person under a key, and remembers them.
func (s *store) meet(k Key) (*person, error) {
	id, err := storage.UUID(k.ID)
	if err != nil {
		return nil, fmt.Errorf("userdata: the ID of a data key: %w", err)
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if p, ok := s.people[id]; ok {
		return p, nil
	}
	p, err := newPerson(k, s.app, s.scope.User)
	if err != nil {
		return nil, err
	}
	s.people[id] = p
	return p, nil
}

// known returns the person under the current key and the keys in use, and
// the keys that have to be opened first.
func (s *store) known(current *person, used []pgtype.UUID) (all []*person, missing []pgtype.UUID) {
	s.mu.Lock()
	defer s.mu.Unlock()
	all = append(all, current)
	for _, id := range used {
		if id == current.keyID {
			continue
		}
		if p, ok := s.people[id]; ok {
			all = append(all, p)
		} else {
			missing = append(missing, id)
		}
	}
	return all, missing
}

// Get returns a record; its Version is zero when there is none.
func (s *store) Get(ctx context.Context, collection, key string) (textrt.Record, error) {
	var out textrt.Record
	err := s.read(ctx, func(ctx context.Context, v view) error {
		row, err := v.q.GetUserData(ctx, dbgen.GetUserDataParams{
			OrganizationID: s.org, AppID: s.app, EnvironmentID: s.env, UserHashes: v.hashes,
			Collection: collection, KeyHashes: v.keyHashes(collection, key), Now: storage.Timestamp(v.now),
		})
		if errors.Is(err, pgx.ErrNoRows) {
			return nil
		}
		if err != nil {
			return fmt.Errorf("userdata: get: %w", err)
		}
		out, err = s.open(v, collection, dbgen.ListUserDataRow(row))
		return err
	})
	return out, err
}

// List returns the records of a collection in the order of their keys, after
// the given key, at most limit of them. The database cannot order what it
// cannot read, so this opens the whole collection, whose size the quotas
// bound.
func (s *store) List(ctx context.Context, collection, after string, limit int) ([]textrt.Record, error) {
	var out []textrt.Record
	err := s.read(ctx, func(ctx context.Context, v view) error {
		rows, err := v.q.ListUserData(ctx, dbgen.ListUserDataParams{
			OrganizationID: s.org, AppID: s.app, EnvironmentID: s.env, UserHashes: v.hashes,
			Collection: collection, Now: storage.Timestamp(v.now),
		})
		if err != nil {
			return fmt.Errorf("userdata: list: %w", err)
		}
		for _, row := range rows {
			r, err := s.open(v, collection, row)
			if err != nil {
				return err
			}
			if after == "" || r.Key > after {
				out = append(out, r)
			}
		}
		return nil
	})
	if err != nil {
		return nil, err
	}
	slices.SortFunc(out, func(a, b textrt.Record) int { return strings.Compare(a.Key, b.Key) })
	return out[:min(len(out), max(limit, 0))], nil
}

// open opens a row of a collection.
func (s *store) open(v view, collection string, row dbgen.ListUserDataRow) (textrt.Record, error) {
	p, err := v.under(row.KeyID)
	if err != nil {
		return textrt.Record{}, err
	}
	key, value, err := p.openRecord(place{environment: s.env, collection: collection, keyHash: row.KeyHash, version: row.Version}, row.Record)
	if err != nil {
		return textrt.Record{}, err
	}
	return textrt.Record{Key: key, Value: value, Version: row.Version}, nil
}

// Put writes a record if its stored version is still r.Version, zero for a
// new one, and returns the new version.
func (s *store) Put(ctx context.Context, collection string, r textrt.Record) (int64, error) {
	set, err := s.limits(ctx)
	if err != nil {
		return 0, err
	}
	size, err := checkRecord(set, r)
	if err != nil {
		return 0, err
	}
	var version int64
	err = s.write(ctx, func(ctx context.Context, v view) error {
		hashes := v.keyHashes(collection, r.Key)
		stored, err := s.stored(ctx, v, collection, hashes)
		if err != nil {
			return err
		}
		if stored.Version != r.Version {
			return conflict()
		}
		if err := s.checkQuota(ctx, v, set, collection, hashes, stored, size); err != nil {
			return err
		}
		version = stored.Version + 1
		if stored.Version == 0 {
			version = v.now.UnixMicro()
		}
		if len(v.all) > 1 {
			// The record may be stored under an earlier key; it moves.
			if err := s.remove(ctx, v, collection, hashes[1:]); err != nil {
				return err
			}
		}
		at := place{environment: s.env, collection: collection, keyHash: hashes[0], version: version}
		if err := v.q.PutUserData(ctx, dbgen.PutUserDataParams{
			OrganizationID: s.org, AppID: s.app, EnvironmentID: s.env, UserHash: v.current.hash, Collection: collection, KeyHash: at.keyHash,
			KeyID: v.current.keyID, Record: v.current.sealRecord(at, r.Key, r.Value), Version: version, Size: int32(size), //nolint:gosec // bounded by userData.recordBytes
			UpdatedAt: storage.Timestamp(v.now), ExpiresAt: storage.Timestamp(expiry(set, v.now)),
		}); err != nil {
			return fmt.Errorf("userdata: put: %w", err)
		}
		return s.renew(ctx, v, set)
	})
	if err != nil {
		return 0, err
	}
	return version, nil
}

// Delete removes a record if its stored version is still version; deleting
// one that is not there succeeds.
func (s *store) Delete(ctx context.Context, collection, key string, version int64) error {
	set, err := s.limits(ctx)
	if err != nil {
		return err
	}
	return s.write(ctx, func(ctx context.Context, v view) error {
		hashes := v.keyHashes(collection, key)
		stored, err := s.stored(ctx, v, collection, hashes)
		if err != nil {
			return err
		}
		if stored.Version == 0 {
			return nil
		}
		if stored.Version != version {
			return conflict()
		}
		if err := s.remove(ctx, v, collection, hashes); err != nil {
			return err
		}
		return s.renew(ctx, v, set)
	})
}

// checkRecord returns the size of a record, or why no store takes it.
func checkRecord(set limits.Set, r textrt.Record) (int64, error) {
	if !json.Valid(r.Value) {
		return 0, plxerr.New(plxerr.InvalidFormat, "the value of a user-data record is not JSON")
	}
	size := int64(len(r.Key)) + int64(len(r.Value))
	if most := set.Get(limits.UserDataRecordBytes); size > most {
		return 0, plxerr.New(plxerr.UserDataQuotaExceeded, "a record of %d bytes is larger than the limit of %d bytes (userData.recordBytes)", size, most)
	}
	return size, nil
}

// limits returns the limits of the app.
func (s *store) limits(ctx context.Context) (limits.Set, error) {
	set, err := s.h.o.Limits(ctx, s.scope.Organization, s.scope.App)
	if err != nil {
		return limits.Set{}, fmt.Errorf("userdata: limits: %w", err)
	}
	return set, nil
}

// stored returns the version and size of a record, zero when there is none.
func (s *store) stored(ctx context.Context, v view, collection string, hashes [][]byte) (dbgen.GetUserDataVersionRow, error) {
	row, err := v.q.GetUserDataVersion(ctx, dbgen.GetUserDataVersionParams{
		OrganizationID: s.org, AppID: s.app, EnvironmentID: s.env, UserHashes: v.hashes,
		Collection: collection, KeyHashes: hashes, Now: storage.Timestamp(v.now),
	})
	if err != nil && !errors.Is(err, pgx.ErrNoRows) {
		return row, fmt.Errorf("userdata: read the version: %w", err)
	}
	return row, nil
}

// checkQuota refuses a write that takes the person over a quota. One that
// makes a record smaller always passes, so that a person who is over a quota
// that was lowered can get below it.
func (s *store) checkQuota(ctx context.Context, v view, set limits.Set, collection string, hashes [][]byte, stored dbgen.GetUserDataVersionRow, size int64) error {
	exists := stored.Version != 0
	if exists && size <= int64(stored.Size) {
		return nil
	}
	used, err := v.q.UserDataUsage(ctx, dbgen.UserDataUsageParams{
		OrganizationID: s.org, AppID: s.app, EnvironmentID: s.env, UserHashes: v.hashes,
		Collection: collection, KeyHashes: hashes, Now: storage.Timestamp(v.now),
	})
	if err != nil {
		return fmt.Errorf("userdata: usage: %w", err)
	}
	if most := set.Get(limits.UserDataBytesPerUser); used.Bytes+size > most {
		return plxerr.New(plxerr.UserDataQuotaExceeded, "the person's records would exceed the limit of %d bytes (userData.bytesPerUser)", most)
	}
	if most := set.Get(limits.UserDataRecordsPerCollection); !exists && used.Records+1 > most {
		return plxerr.New(plxerr.UserDataQuotaExceeded, "the collection would exceed the limit of %d records (userData.recordsPerCollection)", most)
	}
	return nil
}

// remove deletes a record under the given hashes of its key.
func (s *store) remove(ctx context.Context, v view, collection string, hashes [][]byte) error {
	if err := v.q.DeleteUserData(ctx, dbgen.DeleteUserDataParams{
		OrganizationID: s.org, AppID: s.app, EnvironmentID: s.env, UserHashes: v.hashes, Collection: collection, KeyHashes: hashes,
	}); err != nil {
		return fmt.Errorf("userdata: delete: %w", err)
	}
	return nil
}

// renew keeps the person's other records as long as the one just written, to
// within a day.
func (s *store) renew(ctx context.Context, v view, set limits.Set) error {
	expires := expiry(set, v.now)
	if err := v.q.RenewUserData(ctx, dbgen.RenewUserDataParams{
		OrganizationID: s.org, AppID: s.app, EnvironmentID: s.env, UserHashes: v.hashes, Now: storage.Timestamp(v.now),
		ExpiresAt: storage.Timestamp(expires), RenewedBefore: storage.Timestamp(expires.Add(-day)),
	}); err != nil {
		return fmt.Errorf("userdata: renew: %w", err)
	}
	return nil
}

// expiry is when a record written now is deleted if the person stays away.
func expiry(set limits.Set, now time.Time) time.Time {
	return now.Add(time.Duration(set.Get(limits.UserDataRetentionDays)) * day)
}

// conflict is the answer to a write that names another version than the
// stored one.
func conflict() error {
	return plxerr.New(plxerr.UserDataConflict, "the record was changed after it was read")
}
