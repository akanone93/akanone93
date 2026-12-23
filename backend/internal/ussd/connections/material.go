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

// Material returns what an instance needs to run a connection, with its
// secrets opened. The client, the logger and the clock are left for the
// instance to fill in.
//
// It is the only place that opens a secret, and it checks no permission,
// because no person calls it: the api role hands its result to a server
// runtime that has proven its enrolment (USSD-031, ADR-0125). The caller
// makes that check and neither stores nor logs the result. A connection that
// is disabled gives nothing out.
func (s *Service) Material(ctx context.Context, adapterID string) (adapter.Config, profile.Profile, error) {
	uid, err := storage.UUID(adapterID)
	if err != nil {
		return adapter.Config{}, profile.Profile{}, invalidID("connection")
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
		return adapter.Config{}, profile.Profile{}, err //nolint:wrapcheck // wrapped above
	}
	if !row.Enabled {
		return adapter.Config{}, profile.Profile{}, plxerr.New(plxerr.PreconditionFailed, "the connection is disabled")
	}
	prof, err := s.profileOf(row.Profile)
	if err != nil {
		return adapter.Config{}, profile.Profile{}, err
	}
	values, err := valuesOf(row)
	if err != nil {
		return adapter.Config{}, profile.Profile{}, err
	}
	out := adapter.Config{ID: storage.ID(row.ID), Values: values, Secrets: make(map[string]string, len(sealed)), Networks: row.AllowedNetworks}
	for _, x := range sealed {
		v, err := signing.Open(ctx, s.o.Crypter, signing.Sealed{Ciphertext: x.Ciphertext, WrappedKey: x.WrappedKey, KeyID: x.KeyID}, binding(out.ID, x.Name))
		if err != nil {
			return adapter.Config{}, profile.Profile{}, fmt.Errorf("connections: open a secret of connection %s: %w", out.ID, err)
		}
		out.Secrets[x.Name] = string(v)
	}
	return out, prof, nil
}
