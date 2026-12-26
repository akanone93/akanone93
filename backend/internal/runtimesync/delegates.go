// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimesync

import (
	"context"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// Delegates opens the secrets of the auth and the storage delegates of apps
// (USSD-020, CHN-017).
type Delegates struct {
	// Registry is required.
	Registry *registry.Service
}

// purposeOf is what a kind of connection to an institution is for.
func purposeOf(kind runtimepb.ConnectionKind) (registry.Purpose, bool) {
	switch kind {
	case runtimepb.ConnectionKind_CONNECTION_KIND_AUTH_DELEGATE:
		return registry.PurposeAuth, true
	case runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE:
		return registry.PurposeStorage, true
	default:
		return "", false
	}
}

// ConnectionSecrets returns the secrets of a delegate in service. One of the
// other kind does not exist, so that the audit log never names a delegate for
// what it is not.
func (d Delegates) ConnectionSecrets(ctx context.Context, kind runtimepb.ConnectionKind, id string) (Connection, error) {
	m, err := d.Registry.DelegateMaterial(ctx, id)
	if err != nil {
		return Connection{}, err //nolint:wrapcheck // a domain error
	}
	if purpose, ok := purposeOf(kind); !ok || m.Purpose != purpose {
		return Connection{}, plxerr.New(plxerr.ResourceNotFound, "no such connection")
	}
	return Connection{Organization: m.Organization, App: m.App, Environment: m.Environment, Version: m.Version, Secrets: m.Secrets}, nil
}
