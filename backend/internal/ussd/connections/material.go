// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package connections

import (
	"context"
	"fmt"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

// Material is what an instance needs to run a connection.
type Material struct {
	// Organization owns the connection.
	Organization string
	// Version changes with every update, so an instance knows when to start
	// the connection anew.
	Version int64
	// Config holds the opened secrets. Its client, logger and clock are left
	// for the instance to fill in.
	Config  adapter.Config
	Profile profile.Profile
}

// Material returns a connection with its secrets opened.
//
// It is the only place that opens a secret, and it checks no permission,
// because no person calls it: the api role hands its result to a server
// runtime that has proven its enrolment (USSD-031, ADR-0125). The caller
// makes that check and neither stores nor logs the result. A connection that
// is disabled gives nothing out.
func (s *Service) Material(ctx context.Context, adapterID string) (Material, error) {
	uid, err := storage.UUID(adapterID)
	if err != nil {
		return Material{}, invalidID("connection")
	}
	var row dbgen.UssdAdapter
	var sealed []dbgen.UssdAdapterSecret
	// A runtime belongs to the installation and names no organisation. The
	// connection tells it, and the secrets are read as that organisation.
	err = s.o.DB.InTx(ctx, storage.Tenant{Scope: storage.ScopeUSSD}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if row, err = q.GetUssdAdapter(ctx, uid); err != nil {
			return readFailure(err, noAdapter())
		}
		if err := storage.Rescope(ctx, tx, storage.Tenant{OrganizationID: storage.ID(row.OrganizationID)}); err != nil {
			return fmt.Errorf("connections: %w", err)
		}
		if sealed, err = q.ListUssdAdapterSecrets(ctx, uid); err != nil {
			return fmt.Errorf("connections: read the secrets: %w", err)
		}
		return nil
	})
	if err != nil {
		return Material{}, err //nolint:wrapcheck // wrapped above
	}
	if !row.Enabled {
		return Material{}, plxerr.New(plxerr.PreconditionFailed, "the connection is disabled")
	}
	prof, err := s.profileOf(row.Profile)
	if err != nil {
		return Material{}, err
	}
	if err := s.checkSimulator(prof); err != nil {
		return Material{}, err
	}
	values, err := valuesOf(row)
	if err != nil {
		return Material{}, err
	}
	out := adapter.Config{ID: storage.ID(row.ID), Values: values, Secrets: make(map[string]string, len(sealed)), Networks: row.AllowedNetworks}
	for _, x := range sealed {
		v, err := signing.Open(ctx, s.o.Crypter, signing.Sealed{Ciphertext: x.Ciphertext, WrappedKey: x.WrappedKey, KeyID: x.KeyID}, binding(out.ID, x.Name))
		if err != nil {
			return Material{}, fmt.Errorf("connections: open a secret of connection %s: %w", out.ID, err)
		}
		out.Secrets[x.Name] = string(v)
	}
	return Material{Organization: storage.ID(row.OrganizationID), Version: row.Version, Config: out, Profile: prof}, nil
}
