// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"context"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/elliptic"
	"errors"
	"fmt"
	"slices"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
)

const (
	// readFor is how long what was read is served: an exception that is
	// revoked, or a key that is retired at once, still counts for this long.
	readFor = 15 * time.Second
	// readApps bounds the memory of a reader. An app that was dropped is read
	// again.
	readApps = 4096
)

// Reader answers what a session asks about identity: the delegates in
// service, the institution's keys and the exceptions in force. It works with
// the rights of the ussd role and sees no secret. It is safe for concurrent
// use.
type Reader struct {
	db  *storage.DB
	now func() time.Time

	mu   sync.Mutex
	apps map[appKey]*snapshot
}

// appKey names an app and an environment by their identifiers.
type appKey struct{ app, env string }

// NewReader returns a reader; a nil clock uses time.Now.
func NewReader(db *storage.DB, now func() time.Time) (*Reader, error) {
	if db == nil {
		return nil, errors.New("registry: a database is required")
	}
	if now == nil {
		now = time.Now
	}
	return &Reader{db: db, now: now, apps: map[appKey]*snapshot{}}, nil
}

// ServiceDelegate is a delegate in service as a session needs it. Its secrets
// come from DelegateMaterial.
type ServiceDelegate struct {
	ID           string
	Organization string
	Transport    Transport
	// Endpoint, ServerRoots and ClientCertificate are set for https, and
	// Function for a function.
	Endpoint, ServerRoots, ClientCertificate string
	Function                                 string
	Region                                   string
	// AllowPrivate lets the endpoint stand at a private address (PolicyFor).
	AllowPrivate bool
	// Version changes with every update of the delegate or its keys.
	Version int64
}

// SealingKey is the key of the institution a PIN is sealed to.
type SealingKey struct {
	// ID is the institution's own name for it.
	ID  string
	Key *ecdh.PublicKey
}

// ActiveException is an exception in force. Everything it names is needed:
// a session that has not verified each factor gains nothing from it.
type ActiveException struct {
	ID      string
	Channel Channel
	// Guards are what it opens; none means the whole app.
	Guards               []string
	Factors              []Factor
	AcceptUnknownSIMSwap bool
	ExpiresAt            time.Time
}

// Covers reports whether the exception opens a guard on a channel.
func (e ActiveException) Covers(channel Channel, guard string) bool {
	return e.Channel == channel && (len(e.Guards) == 0 || slices.Contains(e.Guards, guard))
}

// snapshot is everything about one app in one environment, read together so
// that a delegate always comes with its own keys. It is not changed once it
// is shared.
type snapshot struct {
	until      time.Time
	delegates  map[Purpose]ServiceDelegate
	keys       []storedKey
	exceptions []ActiveException
}

// storedKey is a key of the auth delegate, the newest first in a snapshot.
type storedKey struct {
	use        KeyUse
	id         string
	point      []byte
	from, till time.Time
}

// valid reports whether the key is in use at a time.
func (k storedKey) valid(at time.Time) bool {
	return !at.Before(k.from) && (k.till.IsZero() || at.Before(k.till))
}

// AuthDelegate returns the auth delegate in service for an app; ok is false
// when it has none.
func (r *Reader) AuthDelegate(ctx context.Context, app, environment string) (d ServiceDelegate, ok bool, err error) {
	return r.delegate(ctx, app, environment, PurposeAuth)
}

// StorageDelegate returns the storage delegate in service for an app; ok is
// false when it has none.
func (r *Reader) StorageDelegate(ctx context.Context, app, environment string) (d ServiceDelegate, ok bool, err error) {
	return r.delegate(ctx, app, environment, PurposeStorage)
}

func (r *Reader) delegate(ctx context.Context, app, environment string, purpose Purpose) (ServiceDelegate, bool, error) {
	s, err := r.read(ctx, app, environment)
	if err != nil {
		return ServiceDelegate{}, false, err
	}
	d, ok := s.delegates[purpose]
	return d, ok, nil
}

// SealingKey returns the newest key of the institution that is in use now.
// Without one no PIN can be verified, which is PLX-6311 for the session.
func (r *Reader) SealingKey(ctx context.Context, app, environment string) (SealingKey, error) {
	s, err := r.read(ctx, app, environment)
	if err != nil {
		return SealingKey{}, err
	}
	now := r.now()
	for _, k := range s.keys {
		if k.use != UsePIN || !k.valid(now) {
			continue
		}
		key, err := pinenv.ParseRecipient(k.point)
		if err != nil {
			return SealingKey{}, fmt.Errorf("registry: read key %s: %w", k.id, err)
		}
		return SealingKey{ID: k.id, Key: key}, nil
	}
	return SealingKey{}, plxerr.New(plxerr.AuthDelegateFailed, "the app has no auth delegate in service with a key to seal a PIN to")
}

// ApprovalKeys returns the keys that verify the institution's approvals now,
// by the institution's names for them. During a rotation there are several.
func (r *Reader) ApprovalKeys(ctx context.Context, app, environment string) (map[string]*ecdsa.PublicKey, error) {
	s, err := r.read(ctx, app, environment)
	if err != nil {
		return nil, err
	}
	out, now := map[string]*ecdsa.PublicKey{}, r.now()
	for _, k := range s.keys {
		if k.use != UseApproval || !k.valid(now) {
			continue
		}
		key, err := ecdsa.ParseUncompressedPublicKey(elliptic.P256(), k.point)
		if err != nil {
			return nil, fmt.Errorf("registry: read key %s: %w", k.id, err)
		}
		out[k.id] = key
	}
	return out, nil
}

// Exceptions returns the exceptions in force for an app (USSD-026).
func (r *Reader) Exceptions(ctx context.Context, app, environment string) ([]ActiveException, error) {
	s, err := r.read(ctx, app, environment)
	if err != nil {
		return nil, err
	}
	var out []ActiveException
	now := r.now()
	for _, e := range s.exceptions {
		if now.Before(e.ExpiresAt) {
			out = append(out, e)
		}
	}
	return out, nil
}

// read returns the snapshot of an app, from memory while it is fresh.
func (r *Reader) read(ctx context.Context, app, environment string) (*snapshot, error) {
	key, now := appKey{app: app, env: environment}, r.now()
	r.mu.Lock()
	s, ok := r.apps[key]
	r.mu.Unlock()
	if ok && now.Before(s.until) {
		return s, nil
	}
	appID, err := storage.UUID(app)
	if err != nil {
		return nil, invalidID("app")
	}
	envID, err := storage.UUID(environment)
	if err != nil {
		return nil, invalidID("environment")
	}
	s = &snapshot{until: now.Add(readFor), delegates: map[Purpose]ServiceDelegate{}}
	err = r.db.InTx(ctx, storage.Tenant{Scope: storage.ScopeUSSD}, func(ctx context.Context, tx pgx.Tx) error {
		return s.load(ctx, dbgen.New(tx), appID, envID, now)
	})
	if err != nil {
		return nil, fmt.Errorf("registry: read what an app has registered: %w", err)
	}
	r.keep(key, s, now)
	return s, nil
}

// keep stores a snapshot. A full memory drops what has expired and, if
// nothing has, any one app.
func (r *Reader) keep(key appKey, s *snapshot, now time.Time) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if _, known := r.apps[key]; !known && len(r.apps) >= readApps {
		var some appKey
		for k, x := range r.apps {
			some = k
			if !now.Before(x.until) {
				delete(r.apps, k)
			}
		}
		if len(r.apps) >= readApps {
			delete(r.apps, some)
		}
	}
	r.apps[key] = s
}

// load reads everything about an app in one transaction.
func (s *snapshot) load(ctx context.Context, q *dbgen.Queries, app, env pgtype.UUID, now time.Time) error {
	rows, err := q.ReadUssdDelegates(ctx, dbgen.ReadUssdDelegatesParams{AppID: app, EnvironmentID: env})
	if err != nil {
		return err //nolint:wrapcheck // the caller wraps it
	}
	var auth []pgtype.UUID
	for _, d := range rows {
		s.delegates[Purpose(d.Purpose)] = ServiceDelegate{
			ID: storage.ID(d.ID), Organization: storage.ID(d.OrganizationID), Transport: Transport(d.Transport), Endpoint: d.Endpoint,
			ServerRoots: d.ServerRoots, ClientCertificate: d.ClientCertificate, Function: d.FunctionName, Region: d.Region, Version: d.Version,
			AllowPrivate: d.AllowPrivateAddresses,
		}
		if Purpose(d.Purpose) == PurposeAuth {
			auth = append(auth, d.ID)
		}
	}
	keys, err := q.ReadInstitutionKeys(ctx, dbgen.ReadInstitutionKeysParams{DelegateIds: auth, Now: storage.Timestamp(now)})
	if err != nil {
		return err //nolint:wrapcheck // the caller wraps it
	}
	for _, k := range keys {
		s.keys = append(s.keys, storedKey{
			use: KeyUse(k.KeyUse), id: k.KeyID, point: k.PublicKey, from: storage.Time(k.NotBefore), till: storage.Time(k.RetiredAt),
		})
	}
	exceptions, err := q.ReadUssdExceptions(ctx, dbgen.ReadUssdExceptionsParams{AppID: app, EnvironmentID: env, Now: storage.Timestamp(now)})
	if err != nil {
		return err //nolint:wrapcheck // the caller wraps it
	}
	for _, e := range exceptions {
		s.exceptions = append(s.exceptions, ActiveException{
			ID: storage.ID(e.ID), Channel: Channel(e.Channel), Guards: e.Guards, Factors: factorsOf(e.Factors),
			AcceptUnknownSIMSwap: e.AcceptUnknownSimSwap, ExpiresAt: storage.Time(e.ExpiresAt),
		})
	}
	return nil
}
