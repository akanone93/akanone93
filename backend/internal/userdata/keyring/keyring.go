// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package keyring gives the api role the data keys of hosted user data, which
// it needs to export and erase what is held about a person (SEC-162). They
// come from the text-channel keys of the app, from which the server runtimes
// derive the same ones. It is a package of its own because the ussd role uses
// internal/userdata and may not depend on what opens a stored key (L-8).
package keyring

import (
	"context"
	"fmt"

	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textkeys"
	"github.com/nightCode42/plux3/backend/internal/userdata"
)

// Keys returns every data key of an app, the first one first, in a
// transaction of its organisation. It returns none for an app whose text
// channels were never used.
func Keys(ctx context.Context, q *dbgen.Queries, crypter signing.Crypter, app string) ([]userdata.Key, error) {
	var out []userdata.Key
	err := runtimes.OpenChannelKeys(ctx, q, crypter, app, func(id string, key []byte) error {
		secret, err := textkeys.Derive(key, textkeys.UserData)
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		out = append(out, userdata.Key{ID: id, Secret: secret})
		return nil
	})
	if err != nil {
		return nil, fmt.Errorf("keyring: %w", err)
	}
	return out, nil
}
