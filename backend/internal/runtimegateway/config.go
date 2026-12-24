// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway

import (
	"context"
	"encoding/json"
	"fmt"
	"slices"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
)

// ReadConfig returns a live value of the session's environment (DAT-090,
// DAT-094). It reads the snapshot a device of the environment is given, in
// which a sensitive or a server-bound value has no place (SEC-092).
func (h *Handler) ReadConfig(ctx context.Context, req *connect.Request[runtimepb.ReadConfigRequest]) (*connect.Response[runtimepb.ReadConfigResponse], error) {
	c, err := h.caller(ctx, req, req.Msg.GetSession())
	if err != nil {
		return nil, err
	}
	if h.o.Configs == nil {
		return nil, noValue()
	}
	of := c.Identity()
	snapshot, err := h.o.Configs.Snapshot(ctx, of.OrganizationID, of.AppID, of.EnvironmentID)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	live := snapshot.Live()
	i := slices.IndexFunc(live, func(v gateway.LiveValue) bool { return v.Key == req.Msg.GetKey() })
	if i < 0 {
		return nil, noValue()
	}
	out, err := valueOf(live[i])
	if err != nil {
		return nil, err
	}
	return connect.NewResponse(out), nil
}

// noValue is the answer for a key without a live value. That the key has a
// value of another kind is not said.
func noValue() error {
	return plxerr.New(plxerr.LiveConfigUnavailable, "the environment has no live value with this key")
}

// valueOf writes a stored value as an action reads it: a number or a boolean
// is its own JSON, and a decimal stays a string so that it stays exact.
func valueOf(v gateway.LiveValue) (*runtimepb.ReadConfigResponse, error) {
	name, own := "", false
	switch v.Type {
	case gateway.TypeString:
		name = "string"
	case gateway.TypeDecimal:
		name = "decimal"
	case gateway.TypeInteger:
		name, own = "int", true
	case gateway.TypeBoolean:
		name, own = "bool", true
	default:
		return nil, fmt.Errorf("runtimegateway: a live value has the unknown type %q", v.Type)
	}
	if own {
		return &runtimepb.ReadConfigResponse{Type: name, Value: []byte(v.Text)}, nil
	}
	text, err := json.Marshal(v.Text)
	if err != nil {
		return nil, fmt.Errorf("runtimegateway: write a live value: %w", err)
	}
	return &runtimepb.ReadConfigResponse{Type: name, Value: text}, nil
}
