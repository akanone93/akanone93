// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package upstream

import (
	"context"
	"errors"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// The purposes of a delegate, as CallDelegate names them.
const (
	purposeAuth    = "auth"
	purposeStorage = "storage"
)

// functionDelegate is a delegate.Transport to a delegate that is a Plux
// Function. The api role finds the function and runs it.
type functionDelegate struct {
	h       *Host
	purpose string
	// budget and most are the time of a call and the size of a reply, the same
	// an endpoint has.
	budget time.Duration
	most   int64
}

// AuthDelegate returns the way to the auth delegate of the session's app where
// that is a Plux Function (USSD-020).
func (h *Host) AuthDelegate() delegate.Transport {
	return h.delegate(purposeAuth, limits.UssdAPIBudget, limits.UssdDelegateResponseBytes)
}

// StorageDelegate is AuthDelegate for the delegate that keeps the user data
// (CHN-017).
func (h *Host) StorageDelegate() delegate.Transport {
	return h.delegate(purposeStorage, limits.UserDataDelegateTimeout, limits.UserDataDelegateResponseBytes)
}

func (h *Host) delegate(purpose string, budget, most limits.Key) delegate.Transport {
	return functionDelegate{
		h: h, purpose: purpose, budget: time.Duration(h.c.limits.Get(budget)) * time.Millisecond, most: h.c.limits.Get(most),
	}
}

// Do makes one call and never repeats it: a PIN may have been counted. The
// operation is the member op of the request, where a function finds it.
//
// What was verified of the person stays out of the message. The delegate is
// what verifies them, so asking the session for its evidence here could end in
// this same call.
func (d functionDelegate) Do(ctx context.Context, _ string, request []byte) ([]byte, error) {
	ctx, cancel := context.WithTimeout(ctx, d.budget)
	defer cancel()
	s := d.h.s
	res, err := d.h.c.functions.CallDelegate(d.h.proving(ctx, runtimepbconnect.RuntimeGatewayServiceCallDelegateProcedure),
		connect.NewRequest(&runtimepb.CallDelegateRequest{
			Session: &runtimepb.Session{AppId: s.AppID, EnvironmentId: s.EnvironmentID, Channel: s.Channel},
			Purpose: d.purpose, Request: request,
		}))
	if err != nil {
		return nil, failure(ctx, err)
	}
	if int64(len(res.Msg.GetReply())) > d.most {
		return nil, errors.New("upstream: the reply of the delegate is too large")
	}
	return res.Msg.GetReply(), nil
}
