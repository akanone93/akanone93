// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes

import (
	"context"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// allows reports whether a value of the runtimeKeyBackend setting accepts a
// signing backend (USSD-032). A value it does not know accepts none.
func allows(setting, backend string) bool {
	switch setting {
	case "any":
		return true
	case "noFile":
		return backend == runtimeproof.BackendVault || backend == runtimeproof.BackendPKCS11
	case "pkcs11":
		return backend == runtimeproof.BackendPKCS11
	default:
		return false
	}
}

// checkScopes refuses scopes that name nothing, and those with an environment
// that does not accept one of the backends a runtime's keys are in. The
// transaction sees the runtimes again afterwards.
func (s *Service) checkScopes(ctx context.Context, tx pgx.Tx, scopes []Scope, backends []string) error {
	for _, c := range scopes {
		if err := storage.Rescope(ctx, tx, storage.Tenant{OrganizationID: c.OrganizationID}); err != nil {
			return fmt.Errorf("runtimes: %w", err)
		}
		if err := s.checkScope(ctx, dbgen.New(tx), c, backends); err != nil {
			return err
		}
	}
	if err := storage.Rescope(ctx, tx, installation); err != nil {
		return fmt.Errorf("runtimes: %w", err)
	}
	return nil
}

// checkScope checks one scope in a transaction of its organisation.
func (s *Service) checkScope(ctx context.Context, q *dbgen.Queries, c Scope, backends []string) error {
	app, err := storage.NullUUID(c.AppID)
	if err != nil {
		return fmt.Errorf("runtimes: %w", err)
	}
	if app.Valid {
		_, err = q.GetApp(ctx, app)
	} else {
		_, err = q.GetOrganization(ctx, storage.MustUUID(c.OrganizationID))
	}
	if errors.Is(err, pgx.ErrNoRows) {
		return plxerr.New(plxerr.ResourceNotFound, "a scope names an organisation or an app that does not exist")
	}
	if err != nil {
		return fmt.Errorf("runtimes: read a scope: %w", err)
	}
	return s.checkEnvironments(ctx, q, app, backends)
}

// checkEnvironments refuses a backend that an environment of an app, or with
// no app of any app of the transaction's organisation, does not accept.
func (s *Service) checkEnvironments(ctx context.Context, q *dbgen.Queries, app pgtype.UUID, backends []string) error {
	environments, err := q.ListServedEnvironments(ctx, app)
	if err != nil {
		return fmt.Errorf("runtimes: list the environments: %w", err)
	}
	for _, e := range environments {
		setting, err := s.keyBackend(ctx, q, e.ID)
		if err != nil {
			return err
		}
		for _, backend := range backends {
			if !allows(setting, backend) {
				return plxerr.New(plxerr.ServerRuntimeRefused,
					"the environment %s of the app %s does not accept a runtime with keys in %s (runtimeKeyBackend is %s)", e.Key, e.AppKey, backend, setting)
			}
		}
	}
	return nil
}

// keyBackend reads an environment's runtimeKeyBackend setting.
func (s *Service) keyBackend(ctx context.Context, q *dbgen.Queries, environment pgtype.UUID) (string, error) {
	values, err := s.o.Settings.ValuesIn(ctx, q, environment)
	if err != nil {
		return "", fmt.Errorf("runtimes: read the security settings: %w", err)
	}
	return values.Get(settings.RuntimeKeyBackend).Text(), nil
}

// CheckBackend refuses a runtime whose keys lie where an environment does not
// allow by now. A runtime is checked when it is enrolled, but the setting may
// have been tightened since, so the sync service asks before it hands out
// anything of the environment (USSD-032).
func (s *Service) CheckBackend(ctx context.Context, rt Runtime, organizationID, appID, environmentID string) error {
	if !rt.Serves(organizationID, appID) {
		return s.refuse(ctx, rt.ID, "the app is not in its scopes")
	}
	env, err := storage.UUID(environmentID)
	if err != nil {
		return s.refuse(ctx, rt.ID, "the environment is unknown")
	}
	var setting string
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organizationID}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		row, err := q.GetEnvironment(ctx, env)
		if errors.Is(err, pgx.ErrNoRows) || (err == nil && storage.ID(row.AppID) != appID) {
			return s.refuse(ctx, rt.ID, "the environment is unknown")
		}
		if err != nil {
			return fmt.Errorf("runtimes: read the environment: %w", err)
		}
		setting, err = s.keyBackend(ctx, q, env)
		return err
	})
	if err != nil {
		return err //nolint:wrapcheck // wrapped above
	}
	if !allows(setting, rt.Backend) {
		return s.refuse(ctx, rt.ID, "the environment does not accept the backend of its keys")
	}
	return nil
}

// Organization returns the organisation of an app the runtime may serve, and
// refuses every other app, whether it exists or not.
func (s *Service) Organization(ctx context.Context, rt Runtime, appID string) (string, error) {
	app, err := storage.UUID(appID)
	if err != nil {
		return "", s.refuse(ctx, rt.ID, "the app is unknown")
	}
	var organization string
	err = s.o.DB.InTx(ctx, storage.Tenant{Scope: storage.ScopeUSSD}, func(ctx context.Context, tx pgx.Tx) error {
		found, err := dbgen.New(tx).FindAppOrganization(ctx, app)
		if err != nil && !errors.Is(err, pgx.ErrNoRows) {
			return fmt.Errorf("runtimes: find the app: %w", err)
		}
		organization = storage.ID(found)
		return nil
	})
	if err != nil {
		return "", err //nolint:wrapcheck // wrapped above
	}
	if !rt.Serves(organization, appID) {
		return "", s.refuse(ctx, rt.ID, "the app is not in its scopes")
	}
	return organization, nil
}
