// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway

import (
	"context"
	"errors"
	"fmt"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// Delegates says which delegates of an app are in service; registry.Reader is
// it.
type Delegates interface {
	AuthDelegate(ctx context.Context, app, environment string) (d registry.ServiceDelegate, ok bool, err error)
	StorageDelegate(ctx context.Context, app, environment string) (d registry.ServiceDelegate, ok bool, err error)
}

// CallDelegate calls the delegate of an app that is a Plux Function (USSD-020,
// CHN-017). The registry says which function that is, so a runtime can reach
// none but the one the app has put into service for the purpose. The operation
// is the member op of the request, as it is for an endpoint.
func (h *Handler) CallDelegate(ctx context.Context, req *connect.Request[runtimepb.CallDelegateRequest]) (*connect.Response[runtimepb.CallDelegateResponse], error) {
	m := req.Msg
	c, err := h.caller(ctx, req, m.GetSession())
	if err != nil {
		return nil, err
	}
	if h.o.Functions == nil || h.o.Delegates == nil {
		return nil, connect.NewError(connect.CodeUnimplemented, errors.New("this server runs no functions"))
	}
	purpose := registry.Purpose(m.GetPurpose())
	find, failed, bound := h.o.Delegates.AuthDelegate, plxerr.AuthDelegateFailed, limits.UssdDelegateResponseBytes
	switch purpose {
	case registry.PurposeAuth:
	case registry.PurposeStorage:
		find, failed, bound = h.o.Delegates.StorageDelegate, plxerr.UserDataDelegateFailed, limits.UserDataDelegateResponseBytes
	default:
		return nil, plxerr.New(plxerr.InvalidEnumValue, "the purpose of a delegate is %q or %q", registry.PurposeAuth, registry.PurposeStorage)
	}
	most := h.o.Limits.Get(bound)
	if int64(len(m.GetRequest())) > most {
		return nil, plxerr.New(plxerr.LimitExceeded, "a request to the delegate is at most %d bytes (%s)", most, bound)
	}
	of := c.Identity()
	d, ok, err := find(ctx, of.AppID, of.EnvironmentID)
	if err != nil {
		return nil, fmt.Errorf("runtimegateway: read the delegate: %w", err)
	}
	if !ok || d.Transport != registry.TransportFunction {
		return nil, plxerr.New(failed, "the app has no delegate in service that is a function")
	}
	reply, err := FunctionDelegate(h.o.Functions, function.ServerCall{
		OrganizationID: of.OrganizationID, AppID: of.AppID, EnvironmentID: of.EnvironmentID, Function: d.Function,
	}).Do(ctx, "", m.GetRequest())
	if err != nil {
		return nil, plxerr.Wrap(failed, err, "the delegate did not answer")
	}
	if int64(len(reply)) > most {
		return nil, plxerr.New(failed, "the delegate's reply is larger than %d bytes (%s)", most, bound)
	}
	return connect.NewResponse(&runtimepb.CallDelegateResponse{Reply: reply}), nil
}

// FunctionDelegate calls the newest version of a Plux Function as a delegate.
// No device is behind the call, so it runs as a trigger's does, with nobody's
// privileges (SEC-080). What a function says about a failure can name the
// person, and only the code of the failure is passed on. functions is nil in a
// process that has no runner; every call then fails.
//
// The function finds the operation in the member op of the request, so the
// transport adds nothing to the bytes it is given.
func FunctionDelegate(functions function.ServerInvoker, to function.ServerCall) delegate.Transport {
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
