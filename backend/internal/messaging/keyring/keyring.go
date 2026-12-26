// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package keyring gives the api role the keys of waiting messages and pushes.
// They come from the text-channel keys of the app, from which the server
// runtimes derive the same ones. It is a package of its own because the ussd
// role uses internal/messaging and internal/ussd/push and may not depend on
// what opens a stored key (L-8).
package keyring

import (
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textkeys"
	"github.com/nightCode42/plux3/backend/internal/ussd/push"
)

// Keys opens the stored text-channel keys. It keeps none in memory.
type Keys struct {
	DB      *storage.DB
	Crypter signing.Crypter
}

var (
	_ messaging.Keys = Keys{}
	_ push.Keys      = Keys{}
)

// MessageKey returns the key messages are sealed under now, and its ID.
// PLX-8033 when the app has no key: the first server runtime that serves the
// app has it made.
func (k Keys) MessageKey(ctx context.Context, organization, app string) (key []byte, id string, err error) {
	return k.newest(ctx, organization, app, textkeys.Messages)
}

// OpenMessageKey returns the key of messages with an ID.
func (k Keys) OpenMessageKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	return k.byID(ctx, organization, app, id, textkeys.Messages)
}

// PushKey returns the key pushes are sealed under now, and its ID, as
// MessageKey does.
func (k Keys) PushKey(ctx context.Context, organization, app string) (key []byte, id string, err error) {
	return k.newest(ctx, organization, app, textkeys.Pushes)
}

// OpenPushKey returns the key of pushes with an ID.
func (k Keys) OpenPushKey(ctx context.Context, organization, app, id string) ([]byte, error) {
	return k.byID(ctx, organization, app, id, textkeys.Pushes)
}

func (k Keys) newest(ctx context.Context, organization, app string, purpose textkeys.Purpose) (key []byte, id string, err error) {
	// The current key is the last one.
	err = k.each(ctx, organization, app, func(keyID string, channel []byte) error {
		clear(key)
		id = keyID
		key, err = textkeys.Derive(channel, purpose)
		return err //nolint:wrapcheck // wrapped below
	})
	if err == nil && key == nil {
		err = noKey()
	}
	return key, id, err
}

func (k Keys) byID(ctx context.Context, organization, app, id string, purpose textkeys.Purpose) ([]byte, error) {
	var key []byte
	err := k.each(ctx, organization, app, func(keyID string, channel []byte) error {
		if keyID != id {
			return nil
		}
		var err error
		key, err = textkeys.Derive(channel, purpose)
		return err //nolint:wrapcheck // wrapped below
	})
	if err == nil && key == nil {
		err = errors.New("keyring: the app has no text-channel key with this identifier")
	}
	return key, err
}

// NumberHash returns the pseudonym of a number, made with the app's first key
// as the server runtimes make it (USSD-038).
func (k Keys) NumberHash(ctx context.Context, organization, app, number string) (string, error) {
	var out []byte
	err := k.DB.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		out, err = NumberHash(ctx, dbgen.New(tx), k.Crypter, app, number)
		return err
	})
	if err == nil && out == nil {
		err = noKey()
	}
	return hex.EncodeToString(out), err //nolint:wrapcheck // wrapped by NumberHash
}

// NumberHash returns the pseudonym of a number in a transaction of the app's
// organisation. It is nil when the app has no key, and so has sent nothing to
// anybody.
func NumberHash(ctx context.Context, q *dbgen.Queries, crypter signing.Crypter, app, number string) ([]byte, error) {
	var out []byte
	if err := runtimes.OpenChannelKeys(ctx, q, crypter, app, func(_ string, channel []byte) error {
		if out != nil {
			return nil
		}
		key, err := textkeys.Derive(channel, textkeys.NumberHash)
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		defer clear(key)
		m := hmac.New(sha256.New, key)
		_, _ = m.Write([]byte(number))
		out = m.Sum(nil)
		return nil
	}); err != nil {
		return nil, fmt.Errorf("keyring: %w", err)
	}
	return out, nil
}

func (k Keys) each(ctx context.Context, organization, app string, use func(id string, key []byte) error) error {
	err := k.DB.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error {
		return runtimes.OpenChannelKeys(ctx, dbgen.New(tx), k.Crypter, app, use) //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return fmt.Errorf("keyring: %w", err)
	}
	return nil
}

func noKey() error {
	return plxerr.New(plxerr.PreconditionFailed, "no server runtime serves the text channels of the app yet, so nothing can be sent") //nolint:wrapcheck // a new Plux error
}
