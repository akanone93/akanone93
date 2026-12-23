// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package keyring makes, rotates and opens the data keys of the user-data
// store (SEC-106, ADR-0128). It is apart from package userdata because it
// needs the key backend, which the ussd role must not have (L-8): only the
// api role uses it, and hands the opened keys to whoever seals with them.
//
// An app gets its first key when it is first asked for, so an app without a
// text channel has none. A rotation adds a key and retires the one before,
// which stays to open what it sealed. Whoever asks for a rotation audits it.
package keyring

import (
	"context"
	"crypto/rand"
	"errors"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/userdata"
)

// keySize is the size of a data key.
const keySize = 32

// Provision gives an app its first data key, in the caller's transaction. It
// changes nothing when the app has a current one.
func Provision(ctx context.Context, tx pgx.Tx, crypter signing.Crypter, organization, app string) error {
	org, appID, err := identify(organization, app)
	if err != nil {
		return err
	}
	q := dbgen.New(tx)
	_, err = q.GetCurrentUserDataKey(ctx, dbgen.GetCurrentUserDataKeyParams{OrganizationID: org, AppID: appID})
	switch {
	case err == nil:
		return nil
	case !errors.Is(err, pgx.ErrNoRows):
		return fmt.Errorf("keyring: %w", err)
	}
	return add(ctx, q, crypter, org, appID)
}

// Rotate gives an app a new data key and retires the current one, in the
// caller's transaction. Records move to the new key when they are written.
func Rotate(ctx context.Context, tx pgx.Tx, crypter signing.Crypter, organization, app string) error {
	org, appID, err := identify(organization, app)
	if err != nil {
		return err
	}
	q := dbgen.New(tx)
	if _, err := q.RetireUserDataKey(ctx, dbgen.RetireUserDataKeyParams{OrganizationID: org, AppID: appID}); err != nil {
		return fmt.Errorf("keyring: retire: %w", err)
	}
	return add(ctx, q, crypter, org, appID)
}

// add seals 32 random bytes and stores them as the current key. When another
// transaction was faster, its key is the current one.
func add(ctx context.Context, q *dbgen.Queries, crypter signing.Crypter, org, app pgtype.UUID) error {
	id, err := uuid7.NewGenerator(time.Now, rand.Reader).New()
	if err != nil {
		return fmt.Errorf("keyring: %w", err)
	}
	secret := make([]byte, keySize)
	if _, err := rand.Read(secret); err != nil {
		return fmt.Errorf("keyring: %w", err)
	}
	sealed, err := signing.Seal(ctx, crypter, secret, binding(org, app, id.String()))
	if err != nil {
		return fmt.Errorf("keyring: seal: %w", err)
	}
	if _, err := q.InsertUserDataKey(ctx, dbgen.InsertUserDataKeyParams{
		ID: storage.MustUUID(id.String()), OrganizationID: org, AppID: app,
		Ciphertext: sealed.Ciphertext, WrappedKey: sealed.WrappedKey, WrappingKeyID: sealed.KeyID,
	}); err != nil {
		return fmt.Errorf("keyring: store: %w", err)
	}
	return nil
}

// Keys returns every data key of an app, the first one first. It makes none.
func Keys(ctx context.Context, q *dbgen.Queries, crypter signing.Crypter, organization, app string) ([]userdata.Key, error) {
	org, appID, err := identify(organization, app)
	if err != nil {
		return nil, err
	}
	rows, err := q.ListUserDataKeys(ctx, dbgen.ListUserDataKeysParams{OrganizationID: org, AppID: appID})
	if err != nil {
		return nil, fmt.Errorf("keyring: list: %w", err)
	}
	out := make([]userdata.Key, len(rows))
	for i, row := range rows {
		if out[i], err = open(ctx, crypter, row); err != nil {
			return nil, err
		}
	}
	return out, nil
}

// Ring is the source of data keys in a process that has the key backend.
type Ring struct {
	db      *storage.DB
	crypter signing.Crypter
}

var _ userdata.KeySource = (*Ring)(nil)

// New returns the source.
func New(db *storage.DB, crypter signing.Crypter) (*Ring, error) {
	if db == nil || crypter == nil {
		return nil, errors.New("keyring: a database and a key backend are required")
	}
	return &Ring{db: db, crypter: crypter}, nil
}

// UserDataKey returns the current key of an app, which it makes first when
// the app has none.
func (r *Ring) UserDataKey(ctx context.Context, organization, app string) (key []byte, id string, err error) {
	k, err := r.read(ctx, organization, func(ctx context.Context, tx pgx.Tx) (dbgen.UserDataKey, error) {
		if err := Provision(ctx, tx, r.crypter, organization, app); err != nil {
			return dbgen.UserDataKey{}, err
		}
		org, appID, err := identify(organization, app)
		if err != nil {
			return dbgen.UserDataKey{}, err
		}
		return dbgen.New(tx).GetCurrentUserDataKey(ctx, dbgen.GetCurrentUserDataKeyParams{OrganizationID: org, AppID: appID}) //nolint:wrapcheck // wrapped by read
	})
	return k.Secret, k.ID, err
}

// OpenUserDataKey returns the key of an app with an ID, current or not.
func (r *Ring) OpenUserDataKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	k, err := r.read(ctx, organization, func(ctx context.Context, tx pgx.Tx) (dbgen.UserDataKey, error) {
		org, appID, err := identify(organization, app)
		if err != nil {
			return dbgen.UserDataKey{}, err
		}
		keyID, err := storage.UUID(id)
		if err != nil {
			return dbgen.UserDataKey{}, err //nolint:wrapcheck // wrapped by read
		}
		return dbgen.New(tx).GetUserDataKey(ctx, dbgen.GetUserDataKeyParams{OrganizationID: org, AppID: appID, ID: keyID}) //nolint:wrapcheck // wrapped by read
	})
	return k.Secret, err
}

// read opens the key a transaction of the organisation finds.
func (r *Ring) read(ctx context.Context, organization string, find func(context.Context, pgx.Tx) (dbgen.UserDataKey, error)) (userdata.Key, error) {
	var row dbgen.UserDataKey
	if err := r.db.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		row, err = find(ctx, tx)
		return err
	}); err != nil {
		return userdata.Key{}, fmt.Errorf("keyring: read a data key: %w", err)
	}
	return open(ctx, r.crypter, row)
}

// open opens a stored key.
func open(ctx context.Context, crypter signing.Crypter, row dbgen.UserDataKey) (userdata.Key, error) {
	id := storage.ID(row.ID)
	secret, err := signing.Open(ctx, crypter, signing.Sealed{
		Ciphertext: row.Ciphertext, WrappedKey: row.WrappedKey, KeyID: row.WrappingKeyID,
	}, binding(row.OrganizationID, row.AppID, id))
	if err != nil {
		return userdata.Key{}, fmt.Errorf("keyring: open the data key %s: %w", id, err)
	}
	return userdata.Key{ID: id, Secret: secret}, nil
}

// binding ties a sealed key to its app, so that a row copied to another app
// does not open there.
func binding(org, app pgtype.UUID, id string) []byte {
	return []byte("user-data-key:" + storage.ID(org) + ":" + storage.ID(app) + ":" + id)
}

// identify parses the identifiers of an organisation and its app.
func identify(organization, app string) (org, appID pgtype.UUID, err error) {
	if org, err = storage.UUID(organization); err != nil {
		return org, appID, fmt.Errorf("keyring: the organisation: %w", err)
	}
	if appID, err = storage.UUID(app); err != nil {
		return org, appID, fmt.Errorf("keyring: the app: %w", err)
	}
	return org, appID, nil
}
