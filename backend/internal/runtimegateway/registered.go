// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway

import (
	"cmp"
	"context"
	"slices"

	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// Registered is what the apps have registered for their text channels, in the
// words of the gateway: the exceptions in force and the keys of their
// institutions. The gateway looks here itself, so that a runtime can name an
// exception or a key and never bring one.
type Registered struct {
	// Reader is required. A change counts once its short memory has ended.
	Reader *registry.Reader
}

var (
	_ gateway.Exceptions   = Registered{}
	_ gateway.ApprovalKeys = Registered{}
)

// Exceptions returns the exceptions in force for an app in an environment
// (USSD-026). The organisation is not asked for: it is the app's.
func (r Registered) Exceptions(ctx context.Context, _, appID, environmentID string) ([]gateway.Exception, error) {
	found, err := r.Reader.Exceptions(ctx, appID, environmentID)
	if err != nil {
		return nil, err //nolint:wrapcheck // the gateway says what it read
	}
	out := make([]gateway.Exception, len(found))
	for i, e := range found {
		out[i] = gateway.Exception{
			ID: e.ID, AppID: appID, EnvironmentID: environmentID, Channel: string(e.Channel), Guards: e.Guards,
			AcceptUnknownSIM: e.AcceptUnknownSIMSwap, Active: true, ExpiresAt: e.ExpiresAt,
		}
		for _, f := range e.Factors {
			out[i].Factors = append(out[i].Factors, string(f))
		}
	}
	return out, nil
}

// ApprovalKeys returns the keys that verify the institution's approvals of an
// app's transactions now (USSD-027).
func (r Registered) ApprovalKeys(ctx context.Context, _, appID, environmentID string) ([]gateway.ApprovalKey, error) {
	found, err := r.Reader.ApprovalKeys(ctx, appID, environmentID)
	if err != nil {
		return nil, err //nolint:wrapcheck // the gateway says what it read
	}
	out := make([]gateway.ApprovalKey, 0, len(found))
	for id, key := range found {
		out = append(out, gateway.ApprovalKey{ID: id, Public: key})
	}
	slices.SortFunc(out, func(a, b gateway.ApprovalKey) int { return cmp.Compare(a.ID, b.ID) })
	return out, nil
}
