// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimes

import (
	"context"
	"fmt"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Environment is one a runtime may serve.
type Environment struct {
	OrganizationID, AppID, ID string
	// Key is the environment's key, which its manifests name.
	Key        string
	Production bool
}

// Environments returns what a runtime may serve. An app with an environment
// that does not accept where the runtime's keys are is left out as a whole:
// its environments share the text-channel keys, which the runtime does not
// get then (see ChannelKeys), and a runtime that asked for them all the same
// would be refused and drop the releases of every other app (USSD-032).
func (s *Service) Environments(ctx context.Context, rt Runtime) ([]Environment, error) {
	return s.environments(ctx, rt, "")
}

// environments is Environments, of one organisation when it is named.
func (s *Service) environments(ctx context.Context, rt Runtime, organizationID string) ([]Environment, error) {
	var out []Environment
	seen := map[string]bool{}
	for _, c := range rt.Scopes {
		if organizationID != "" && c.OrganizationID != organizationID {
			continue
		}
		served, err := s.scopeEnvironments(ctx, c, rt.Backend)
		if err != nil {
			return nil, err
		}
		for _, e := range served {
			if !seen[e.ID] {
				seen[e.ID] = true
				out = append(out, e)
			}
		}
	}
	return out, nil
}

// scopeEnvironments returns the environments in one scope of a runtime with
// its keys in a backend.
func (s *Service) scopeEnvironments(ctx context.Context, c Scope, backend string) ([]Environment, error) {
	app, err := storage.NullUUID(c.AppID)
	if err != nil {
		return nil, fmt.Errorf("runtimes: %w", err)
	}
	var out []Environment
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: c.OrganizationID}, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		rows, err := q.ListServedEnvironments(ctx, app)
		if err != nil {
			return fmt.Errorf("runtimes: list the environments: %w", err)
		}
		refused, err := s.refusedApps(ctx, q, rows, backend)
		if err != nil {
			return err
		}
		for _, e := range rows {
			if !refused[e.AppID] {
				out = append(out, Environment{
					OrganizationID: c.OrganizationID, AppID: storage.ID(e.AppID), ID: storage.ID(e.ID), Key: e.Key, Production: e.Production,
				})
			}
		}
		return nil
	})
	return out, err //nolint:wrapcheck // wrapped above
}

// refusedApps returns the apps of which one of the environments does not accept
// keys in a backend.
func (s *Service) refusedApps(ctx context.Context, q *dbgen.Queries, rows []dbgen.ListServedEnvironmentsRow, backend string) (map[pgtype.UUID]bool, error) {
	refused := map[pgtype.UUID]bool{}
	for _, e := range rows {
		setting, err := s.keyBackend(ctx, q, e.ID)
		if err != nil {
			return nil, err
		}
		refused[e.AppID] = refused[e.AppID] || !allows(setting, backend)
	}
	return refused, nil
}
