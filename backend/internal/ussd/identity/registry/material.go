// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"context"
	"fmt"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Material is what a runtime needs beside the plain fields to call a
// delegate.
type Material struct {
	// Organization and App own the delegate, which serves the app in one
	// Environment.
	Organization, App, Environment string
	// Purpose is what the delegate is for. A caller that asked for one of the
	// other purpose got the wrong one.
	Purpose Purpose
	// Version changes with every update, so a runtime knows when to build its
	// client anew.
	Version int64
	// Secrets are the opened secret fields by name, such as SecretClientKey.
	Secrets map[string]string
}

// String hides the material.
func (Material) String() string { return "delegate material:redacted" }

// GoString hides the material from %#v.
func (Material) GoString() string { return "delegate material:redacted" }

// DelegateMaterial returns the secrets of a delegate, opened.
//
// It checks no permission, because no person calls it: the api role hands
// its result to a server runtime that has proven its enrolment for the app
// (USSD-031, ADR-0125). The caller makes that check and neither stores nor
// logs the result. A delegate that is switched off gives nothing out.
func (s *Service) DelegateMaterial(ctx context.Context, delegateID string) (Material, error) {
	uid, err := storage.UUID(delegateID)
	if err != nil {
		return Material{}, invalidID("delegate")
	}
	var row dbgen.GetUssdDelegateByIDRow
	var sealed []dbgen.UssdDelegateSecret
	// A runtime belongs to the installation and names no organisation. The
	// delegate tells it, and the secrets are read as that organisation.
	err = s.o.DB.InTx(ctx, storage.Tenant{Scope: storage.ScopeUSSD}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if row, err = q.GetUssdDelegateByID(ctx, uid); err != nil {
			return readFailure(err, noDelegate())
		}
		if !row.Enabled {
			return plxerr.New(plxerr.PreconditionFailed, "the delegate is switched off")
		}
		if err := storage.Rescope(ctx, tx, storage.Tenant{OrganizationID: storage.ID(row.OrganizationID)}); err != nil {
			return fmt.Errorf("registry: %w", err)
		}
		if sealed, err = q.ListUssdDelegateSecrets(ctx, uid); err != nil {
			return fmt.Errorf("registry: read the secrets: %w", err)
		}
		return nil
	})
	if err != nil {
		return Material{}, err //nolint:wrapcheck // wrapped above
	}
	secrets, err := s.open(ctx, sealed)
	if err != nil {
		return Material{}, err
	}
	return Material{
		Organization: storage.ID(row.OrganizationID), App: storage.ID(row.AppID), Environment: storage.ID(row.EnvironmentID),
		Purpose: Purpose(row.Purpose), Version: row.Version, Secrets: secrets,
	}, nil
}

// open opens the secrets of a delegate.
func (s *Service) open(ctx context.Context, sealed []dbgen.UssdDelegateSecret) (map[string]string, error) {
	out := make(map[string]string, len(sealed))
	for _, x := range sealed {
		id := storage.ID(x.DelegateID)
		v, err := signing.Open(ctx, s.o.Crypter, signing.Sealed{Ciphertext: x.Ciphertext, WrappedKey: x.WrappedKey, KeyID: x.KeyID}, binding(id, x.Name))
		if err != nil {
			return nil, fmt.Errorf("registry: open a secret of delegate %s: %w", id, err)
		}
		out[x.Name] = string(v)
	}
	return out, nil
}
