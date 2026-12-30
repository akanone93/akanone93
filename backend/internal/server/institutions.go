// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"fmt"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/runtimegateway"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// buildInstitutions builds the way of a data-subject request to what the
// institutions keep themselves (CHN-017, SEC-162).
func (k *serviceKit) buildInstitutions(svc *Services) (*userdata.Delegated, error) {
	set := appLimits(k.db, svc.Tenancy, k.set)
	d, err := userdata.NewDelegated(userdata.DelegatedOptions{
		Delegates: storageDelegates(svc.Identities, svc.serverInvoker()),
		Limits: func(ctx context.Context, organization, app string) (limits.Set, error) {
			return set(ctx, device.Identity{OrganizationID: organization, AppID: app})
		},
	})
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	return d, nil
}

// serverInvoker runs functions with nobody's privileges. It is nil where the
// process has no runner.
func (svc *Services) serverInvoker() function.ServerInvoker {
	if rt := svc.FunctionRuntime; rt != nil && rt.invoker != nil {
		return rt.invoker
	}
	return nil
}

// storageDelegates returns the source of the storage delegates of an app. The
// institution gets the names of the app and the environment that its auth
// delegate gets. functions is nil where the process has no runner; a delegate
// that is a function then fails, so that an erasure never passes over it.
func storageDelegates(identities *registry.Service, functions function.ServerInvoker) userdata.DelegatesFunc {
	return func(ctx context.Context, organization, app string) ([]userdata.Delegate, error) {
		found, err := identities.StorageDelegates(ctx, organization, app)
		if err != nil {
			return nil, err //nolint:wrapcheck // the store adds its context
		}
		out := make([]userdata.Delegate, len(found))
		for i, d := range found {
			out[i] = userdata.Delegate{EnvironmentID: d.EnvironmentID, App: app, Environment: d.Environment, Transport: d.Transport}
			if d.Function != "" {
				out[i].Transport = runtimegateway.FunctionDelegate(functions, function.ServerCall{
					OrganizationID: organization, AppID: app, EnvironmentID: d.EnvironmentID, Function: d.Function,
				})
			}
		}
		return out, nil
	}
}
