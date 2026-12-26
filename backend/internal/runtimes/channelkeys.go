// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"slices"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// auditDeliveryEvery is how often the delivery of one key to one runtime is
// recorded. A runtime asks each time it starts and at intervals.
const auditDeliveryEvery = 24 * time.Hour

// ChannelKey is a text-channel key of an app, wrapped for a runtime.
type ChannelKey struct {
	ID string
	// Wrapped opens with the runtime's agreement key and
	// bundle.ChannelKeyInfo of the runtime, the app and ID.
	Wrapped   bundle.WrappedKey
	CreatedAt time.Time
}

// channelKeyBinding ties a sealed key to its app and row, so that a row copied
// to another app does not open.
func channelKeyBinding(organizationID, appID, keyID string) []byte {
	return []byte("text-channel-key:" + organizationID + ":" + appID + ":" + keyID)
}

// ChannelKeys returns the text-channel keys of an app the runtime serves, the
// current one first, and makes the first one when there is none (USSD-033).
//
// The environments of an app share the keys, so a runtime gets them only when
// each environment accepts where its own keys are (USSD-032).
func (s *Service) ChannelKeys(ctx context.Context, rt Runtime, appID string) ([]ChannelKey, error) {
	if rt.Agreement == nil {
		return nil, errors.New("runtimes: the runtime was not authenticated")
	}
	organization, err := s.Organization(ctx, rt, appID)
	if err != nil {
		return nil, err
	}
	rows, err := s.storedChannelKeys(ctx, rt, organization, appID)
	if err != nil {
		return nil, err
	}
	out := make([]ChannelKey, len(rows))
	for i, row := range rows {
		if out[i], err = s.wrapChannelKey(ctx, rt, row); err != nil {
			return nil, err
		}
	}
	if err := s.auditDelivery(ctx, rt, organization, appID, rows); err != nil {
		return nil, err
	}
	return out, nil
}

// storedChannelKeys reads the keys of an app and makes the first one.
func (s *Service) storedChannelKeys(ctx context.Context, rt Runtime, organizationID, appID string) ([]dbgen.TextChannelKey, error) {
	app, tenant := storage.MustUUID(appID), storage.Tenant{OrganizationID: organizationID}
	var rows []dbgen.TextChannelKey
	err := s.o.DB.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		err := s.checkEnvironments(ctx, q, app, []string{rt.Backend})
		if code, ok := plxerr.CodeOf(err); ok && code == plxerr.ServerRuntimeRefused {
			return s.refuse(ctx, rt.ID, "an environment does not accept the backend of its keys")
		}
		if err != nil {
			return err
		}
		if rows, err = q.ListTextChannelKeys(ctx, app); err != nil {
			return fmt.Errorf("runtimes: list the text-channel keys: %w", err)
		}
		return nil
	})
	if err != nil || len(rows) > 0 {
		return rows, err //nolint:wrapcheck // wrapped above
	}
	// The key is sealed before the lock is taken, because the backend that
	// seals may be another machine. The key of the call that comes second is
	// thrown away.
	fresh, err := s.newChannelKey(ctx, organizationID, appID)
	if err != nil {
		return nil, err
	}
	err = s.o.DB.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		if rows, err = lockChannelKeys(ctx, tx, appID); err != nil || len(rows) > 0 {
			return err
		}
		row, err := dbgen.New(tx).InsertTextChannelKey(ctx, fresh)
		if err != nil {
			return fmt.Errorf("runtimes: store a text-channel key: %w", err)
		}
		rows = append(rows, row)
		return nil
	})
	return rows, err //nolint:wrapcheck // wrapped above
}

// lockChannelKeys reads the keys of an app and keeps others from adding one
// until the transaction ends.
func lockChannelKeys(ctx context.Context, tx pgx.Tx, appID string) ([]dbgen.TextChannelKey, error) {
	q := dbgen.New(tx)
	if err := q.LockTextChannelKeys(ctx, appID); err != nil {
		return nil, fmt.Errorf("runtimes: lock the text-channel keys: %w", err)
	}
	rows, err := q.ListTextChannelKeys(ctx, storage.MustUUID(appID))
	if err != nil {
		return nil, fmt.Errorf("runtimes: list the text-channel keys: %w", err)
	}
	return rows, nil
}

// newChannelKey draws a key and seals it.
func (s *Service) newChannelKey(ctx context.Context, organizationID, appID string) (dbgen.InsertTextChannelKeyParams, error) {
	id, err := s.o.IDs.New()
	if err != nil {
		return dbgen.InsertTextChannelKeyParams{}, fmt.Errorf("runtimes: %w", err)
	}
	key := make([]byte, bundle.ContentKeySize)
	defer clear(key)
	if _, err := rand.Read(key); err != nil {
		return dbgen.InsertTextChannelKeyParams{}, fmt.Errorf("runtimes: draw a text-channel key: %w", err)
	}
	sealed, err := signing.Seal(ctx, s.o.Crypter, key, channelKeyBinding(organizationID, appID, id))
	if err != nil {
		return dbgen.InsertTextChannelKeyParams{}, fmt.Errorf("runtimes: seal a text-channel key: %w", err)
	}
	return dbgen.InsertTextChannelKeyParams{
		ID: storage.MustUUID(id), OrganizationID: storage.MustUUID(organizationID), AppID: storage.MustUUID(appID),
		Sealed: sealed.Encode(), CreatedAt: storage.Timestamp(s.now()),
	}, nil
}

// OpenChannelKeys opens every text-channel key of an app for use in the api
// role itself, the first one first, and calls use with each; the key is
// cleared afterwards. It makes none. The transaction is bound to the app's
// organisation.
func OpenChannelKeys(ctx context.Context, q *dbgen.Queries, crypter signing.Crypter, appID string, use func(id string, key []byte) error) error {
	app, err := storage.UUID(appID)
	if err != nil {
		return fmt.Errorf("runtimes: the app: %w", err)
	}
	rows, err := q.ListTextChannelKeys(ctx, app)
	if err != nil {
		return fmt.Errorf("runtimes: list the text-channel keys: %w", err)
	}
	for _, row := range slices.Backward(rows) {
		if err := func() error {
			key, err := openChannelKey(ctx, crypter, row)
			if err != nil {
				return err
			}
			defer clear(key)
			return use(storage.ID(row.ID), key)
		}(); err != nil {
			return err
		}
	}
	return nil
}

// openChannelKey opens a stored key. The caller clears it.
func openChannelKey(ctx context.Context, crypter signing.Crypter, row dbgen.TextChannelKey) ([]byte, error) {
	sealed, err := signing.DecodeSealed(row.Sealed)
	if err != nil {
		return nil, fmt.Errorf("runtimes: a text-channel key: %w", err)
	}
	key, err := signing.Open(ctx, crypter, sealed, channelKeyBinding(storage.ID(row.OrganizationID), storage.ID(row.AppID), storage.ID(row.ID)))
	if err != nil {
		return nil, fmt.Errorf("runtimes: open the text-channel key %s: %w", storage.ID(row.ID), err)
	}
	return key, nil
}

// wrapChannelKey opens a stored key and wraps it for the runtime.
func (s *Service) wrapChannelKey(ctx context.Context, rt Runtime, row dbgen.TextChannelKey) (ChannelKey, error) {
	id, app := storage.ID(row.ID), storage.ID(row.AppID)
	key, err := openChannelKey(ctx, s.o.Crypter, row)
	if err != nil {
		return ChannelKey{}, err
	}
	defer clear(key)
	wrapped, err := bundle.WrapContentKey(key, rt.Agreement, bundle.ChannelKeyInfo(rt.ID, app, id), nil)
	if err != nil {
		return ChannelKey{}, fmt.Errorf("runtimes: wrap a text-channel key: %w", err)
	}
	return ChannelKey{ID: id, Wrapped: wrapped, CreatedAt: storage.Time(row.CreatedAt)}, nil
}

// auditDelivery records which keys the runtime is given. It runs before they
// leave, so no key is delivered without its entry.
func (s *Service) auditDelivery(ctx context.Context, rt Runtime, organizationID, appID string, rows []dbgen.TextChannelKey) error {
	runtime, err := storage.UUID(rt.ID)
	if err != nil {
		return fmt.Errorf("runtimes: %w", err)
	}
	now := s.now()
	return s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organizationID}, func(ctx context.Context, tx pgx.Tx) error { //nolint:wrapcheck // wrapped inside
		for _, row := range rows {
			due, err := dbgen.New(tx).RecordTextChannelKeyDelivery(ctx, dbgen.RecordTextChannelKeyDeliveryParams{
				KeyID: row.ID, RuntimeID: runtime, OrganizationID: row.OrganizationID,
				AuditedAt: storage.Timestamp(now), UnlessSince: storage.Timestamp(now.Add(-auditDeliveryEvery)),
			})
			if err != nil {
				return fmt.Errorf("runtimes: record a delivery: %w", err)
			}
			if due == 0 {
				continue
			}
			if err := s.audit(ctx, tx, audit.Entry{
				OrganizationID: organizationID, Actor: audit.Actor{Kind: actorRuntime, ID: rt.ID, Display: rt.Name},
				Action: audit.ChannelKeysDelivered, TargetKind: targetChannelKey, TargetID: storage.ID(row.ID), Detail: "app " + appID,
			}); err != nil {
				return err
			}
		}
		return nil
	})
}

// RotateChannelKey gives an app's text channels a new current key and returns
// its identifier. The older keys stay, because they open what was sealed
// before. It needs ussd.manage on the app.
func (s *Service) RotateChannelKey(ctx context.Context, p auth.Principal, appID string) (string, error) {
	if err := p.AuthorizeApp(auth.USSDManage, appID); err != nil {
		return "", fmt.Errorf("runtimes: %w", err)
	}
	app, err := storage.UUID(appID)
	if err != nil {
		return "", plxerr.New(plxerr.InvalidFormat, "the app identifier is not valid")
	}
	fresh, err := s.newChannelKey(ctx, p.OrganizationID, appID)
	if err != nil {
		return "", err
	}
	id := storage.ID(fresh.ID)
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if _, err := q.GetApp(ctx, app); errors.Is(err, pgx.ErrNoRows) {
			return plxerr.New(plxerr.ResourceNotFound, "no such app")
		} else if err != nil {
			return fmt.Errorf("runtimes: read the app: %w", err)
		}
		rows, err := lockChannelKeys(ctx, tx, appID)
		if err != nil {
			return err
		}
		// The newest key is the current one, so a replica whose clock is behind
		// must not date the new key before the one it replaces.
		if len(rows) > 0 && !fresh.CreatedAt.Time.After(rows[0].CreatedAt.Time) {
			fresh.CreatedAt = storage.Timestamp(rows[0].CreatedAt.Time.Add(time.Microsecond))
		}
		if _, err := q.InsertTextChannelKey(ctx, fresh); err != nil {
			return fmt.Errorf("runtimes: store a text-channel key: %w", err)
		}
		return s.audit(ctx, tx, audit.Entry{
			OrganizationID: p.OrganizationID, Actor: p.Actor(), Action: audit.ChannelKeyRotated,
			TargetKind: targetChannelKey, TargetID: id, Detail: "app " + appID,
		})
	})
	if err != nil {
		return "", err //nolint:wrapcheck // wrapped above
	}
	return id, nil
}
