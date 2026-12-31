// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"

	"connectrpc.com/connect"

	pluxv1 "github.com/nightCode42/plux3/backend/internal/pluxv1"
)

// EndUssdSessions ends the running sessions of a person (USSD-020).
func (s Ussd) EndUssdSessions(ctx context.Context, req *connect.Request[pluxv1.EndUssdSessionsRequest]) (*connect.Response[pluxv1.EndUssdSessionsResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.EndUssdSessionsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		if s.h.UssdEndings == nil {
			return nil, connect.NewError(connect.CodeUnimplemented, nil)
		}
		m := req.Msg
		if err := s.h.UssdEndings.End(ctx, p, m.GetAppId(), m.GetEnvironment(), m.GetNumber()); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.EndUssdSessionsResponse{}, nil
	})
}
