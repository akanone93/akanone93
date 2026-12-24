// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"errors"
	"fmt"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// buildInstitutions builds the way of a data-subject request to what the
// institutions keep themselves (CHN-017, SEC-162).
func (k *serviceKit) buildInstitutions(svc *Services) (*userdata.Delegated, error) {
	var functions function.ServerInvoker
	if rt := svc.FunctionRuntime; rt != nil && rt.invoker != nil {
		functions = rt.invoker
	}
	set := appLimits(k.db, svc.Tenancy, k.set)
	d, err := userdata.NewDelegated(userdata.DelegatedOptions{
		Delegates: storageDelegates(svc.Identities, functions),
		Limits: func(ctx context.Context, organization, app string) (limits.Set, error) {
			return set(ctx, device.Identity{OrganizationID: organization, AppID: app})
		},
	})
	if err != nil {
		return nil, fmt.Errorf("server: %w", err)
	}
	return d, nil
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
				out[i].Transport = functionTransport(functions, function.ServerCall{
					OrganizationID: organization, AppID: app, EnvironmentID: d.EnvironmentID, Function: d.Function,
				})
			}
		}
		return out, nil
	}
}

// functionTransport calls the newest version of a Plux Function as a delegate.
// No device and no session is behind the call, so it runs as a trigger's does,
// with nobody's privileges (SEC-080). What a function says about a failure can
// name the person, and only the code of the failure is passed on.
func functionTransport(functions function.ServerInvoker, to function.ServerCall) delegate.Transport {
	return delegate.TransportFunc(func(ctx context.Context, _ string, request []byte) ([]byte, error) {
		if functions == nil {
			return nil, errors.New("this process has no runner to call the function with")
		}
		call := to
		call.Input = request
		result, err := functions.InvokeServer(ctx, call)
		switch {
		case ctx.Err() != nil:
			return nil, fmt.Errorf("the call ended: %w", ctx.Err())
		case err != nil:
			code, _ := plxerr.CodeOf(err)
			return nil, fmt.Errorf("the function could not be run (%s)", code)
		case result.Business != nil:
			return nil, errors.New("the function answered with an error of its own")
		}
		return result.Output, nil
	})
}
