// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"fmt"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// buildShortCodes builds the control plane of short codes and the channel's
// settings (USSD-012 to USSD-014, CHN-024). The documents show it which
// plugins and pages an app offers on the channel.
func buildShortCodes(db *storage.DB, log *audit.Log, ids routing.IDs, ten *tenancy.Service, docs *document.Service) (*routing.Service, error) {
	s, err := routing.New(routing.Options{
		DB: db, Audit: log, IDs: ids, Drafts: docs,
		Limits: func(ctx context.Context, tx pgx.Tx, org string) (limits.Set, error) {
			return ten.Effective(ctx, tx, org, "", "") //nolint:wrapcheck // a domain error
		},
	})
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	return s, nil
}
